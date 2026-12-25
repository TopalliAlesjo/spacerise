//! Duplicate files: same size, then same partial hash, then same full BLAKE3 hash.
//!
//! Only candidates that survive each step are read further, so most files are never
//! opened at all. Cloud-only files are never opened (that would download them), and hard
//! links to the same file are not duplicates (deleting one frees nothing).

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime};

use rayon::prelude::*;
use serde::Serialize;

use crate::Result;
use crate::clean::trashed::trash_around;
use crate::scan::{
    CancelToken, Fingerprint, NodeKind, ScanOptions, fingerprint_of, platform, scan,
};

/// Bytes read from each end of a file for the partial hash.
const EDGE: u64 = 16 * 1024;

/// Options for [`find_duplicates`].
#[derive(Debug, Clone)]
pub struct DuplicateOptions {
    /// Folder to search.
    pub root: PathBuf,
    /// Ignore files smaller than this (default 1 MB).
    pub min_size: u64,
}

/// What a file looked like right before its content was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub(crate) fingerprint: Fingerprint,
    /// As exact as the file system keeps it: a file can change twice in one second.
    modified: Option<SystemTime>,
}

impl Seen {
    /// `None` unless `path` is a file whose content is on this computer.
    pub(crate) fn of(path: &Path) -> Option<Seen> {
        let md = std::fs::symlink_metadata(path).ok()?;
        (md.is_file() && !platform::is_cloud_only(&md)).then(|| Seen {
            fingerprint: fingerprint_of(&md),
            modified: md.modified().ok(),
        })
    }
}

/// A file in a duplicate group.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateFile {
    /// Full path.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub path: PathBuf,
    /// Modification time, Unix seconds.
    pub mtime: Option<i64>,
    /// What the search saw, compared before a copy is cleaned.
    #[serde(skip)]
    pub seen: Seen,
}

/// Files with identical content.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    /// Size of each file.
    pub size: u64,
    /// First 16 hex digits of the BLAKE3 hash of the whole content.
    pub hash: String,
    /// The files, oldest first (the oldest is the suggested one to keep).
    pub files: Vec<DuplicateFile>,
    /// Bytes freed by keeping one copy.
    pub wasted: u64,
}

/// Result of [`find_duplicates`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateReport {
    /// Groups, most wasted space first.
    pub groups: Vec<DuplicateGroup>,
    /// Files considered (at least `min_size`).
    pub files_considered: u64,
    /// Files whose content was read (partially or fully).
    pub files_hashed: u64,
    /// Total bytes that could be freed.
    pub wasted: u64,
    /// Wall-clock duration in milliseconds.
    pub duration_ms: u64,
}

/// Progress of [`find_duplicates`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateProgress {
    /// `scan`, `partial` or `full`.
    pub phase: &'static str,
    /// Work done in this phase (files for `partial`, bytes for `full`).
    pub done: u64,
    /// Work in this phase.
    pub total: u64,
}

struct Candidate {
    path: PathBuf,
    size: u64,
    mtime: Option<i64>,
}

/// Hash of the first and last [`EDGE`] bytes (the whole file if it is small).
fn partial_hash(path: &Path, size: u64) -> std::io::Result<blake3::Hash> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; EDGE as usize];
    if size <= 2 * EDGE {
        let mut all = Vec::with_capacity(size as usize);
        file.read_to_end(&mut all)?;
        hasher.update(&all);
    } else {
        file.read_exact(&mut buf)?;
        hasher.update(&buf);
        file.seek(SeekFrom::End(-(EDGE as i64)))?;
        file.read_exact(&mut buf)?;
        hasher.update(&buf);
    }
    Ok(hasher.finalize())
}

/// Hash of the whole file, read in chunks (no memory mapping: a file truncated while being
/// read can only produce an error, never a crash).
fn full_hash(path: &Path, cancel: &CancelToken, read: &AtomicU64) -> std::io::Result<blake3::Hash> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        if cancel.is_cancelled() {
            return Err(std::io::Error::other("cancelled"));
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        read.fetch_add(n as u64, Ordering::Relaxed);
    }
    Ok(hasher.finalize())
}

/// Whether two files have the same content now. Reads until the first difference.
pub(crate) fn same_content(a: &Path, b: &Path, cancel: &CancelToken) -> std::io::Result<bool> {
    const CHUNK: u64 = 1024 * 1024;
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let (mut from_a, mut from_b) = (Vec::new(), Vec::new());
    loop {
        if cancel.is_cancelled() {
            return Err(std::io::Error::other("cancelled"));
        }
        from_a.clear();
        from_b.clear();
        a.by_ref().take(CHUNK).read_to_end(&mut from_a)?;
        b.by_ref().take(CHUNK).read_to_end(&mut from_b)?;
        if from_a != from_b {
            return Ok(false);
        }
        if from_a.is_empty() {
            return Ok(true);
        }
    }
}

/// Keeps one path of each file. A folder mounted in two places (Linux bind mounts) shows the same
/// file twice, with a single hard link: deleting either copy would delete both. Files whose number
/// is not known are all kept.
fn one_path_each<T>(mut items: Vec<T>, id: impl Fn(&T) -> Option<(u64, u64)>) -> Vec<T> {
    let mut seen = HashSet::new();
    items.retain(|item| id(item).is_none_or(|id| seen.insert(id)));
    items
}

/// Whether a file is in a trash: it is on its way out, so it is not a copy to keep. Not when that
/// trash is what the user chose to search.
fn is_trashed(path: &Path, root: &Path, trash: &[PathBuf]) -> bool {
    trash_around(path, trash).is_some_and(|folder| !root.starts_with(folder))
}

/// Device and file number, where the system has them.
fn file_id(path: &Path) -> Option<(u64, u64)> {
    let info = platform::meta_info(&std::fs::symlink_metadata(path).ok()?);
    (info.ino != 0).then_some((info.dev, info.ino))
}

/// Splits files into groups by key, keeping only groups with two or more files.
fn regroup<K: std::hash::Hash + Eq>(
    items: Vec<(K, DuplicateFile)>,
) -> Vec<(K, Vec<DuplicateFile>)> {
    let mut map: HashMap<K, Vec<DuplicateFile>> = HashMap::new();
    for (key, item) in items {
        map.entry(key).or_default().push(item);
    }
    map.into_iter().filter(|(_, g)| g.len() > 1).collect()
}

/// Finds files with identical content under `options.root`.
pub fn find_duplicates<F>(
    options: &DuplicateOptions,
    cancel: &CancelToken,
    on_progress: F,
) -> Result<DuplicateReport>
where
    F: Fn(&DuplicateProgress) + Sync,
{
    let started = Instant::now();
    // 1. Scan with the usual safe rules and group by size.
    on_progress(&DuplicateProgress {
        phase: "scan",
        done: 0,
        total: 0,
    });
    let tree = scan(&ScanOptions::new(&options.root), cancel, |p| {
        on_progress(&DuplicateProgress {
            phase: "scan",
            done: p.files,
            total: 0,
        });
    })?;
    let trash = crate::providers::trash_bin::locations();
    let mut by_size: HashMap<u64, Vec<Candidate>> = HashMap::new();
    let mut files_considered = 0;
    for id in tree.ids() {
        let Some(node) = tree.get(id) else { continue };
        let size = node.apparent_size();
        if node.kind() != NodeKind::File
            || node.is_cloud_only()
            || node.is_hardlink_duplicate()
            || size == 0
            || size < options.min_size
        {
            continue;
        }
        let path = tree.path(id);
        if is_trashed(&path, &options.root, &trash) {
            continue;
        }
        files_considered += 1;
        by_size.entry(size).or_default().push(Candidate {
            path,
            size,
            mtime: node.mtime(),
        });
    }
    drop(tree);
    let same_size: Vec<Candidate> = by_size
        .into_values()
        .filter(|g| g.len() > 1)
        .map(|mut group| {
            // The same path stays every time.
            group.sort_by(|a, b| a.path.cmp(&b.path));
            one_path_each(group, |c| file_id(&c.path))
        })
        .filter(|g| g.len() > 1)
        .flatten()
        .collect();
    cancel.check()?;

    // 2. Partial hash.
    let total = same_size.len() as u64;
    let done = AtomicU64::new(0);
    let hashed: Vec<((u64, blake3::Hash), DuplicateFile)> = same_size
        .into_par_iter()
        .filter_map(|c| {
            if cancel.is_cancelled() {
                return None;
            }
            // Before reading: whatever is written from here on will show.
            let seen = Seen::of(&c.path).filter(|s| s.fingerprint.len == Some(c.size))?;
            let hash = partial_hash(&c.path, c.size).ok()?;
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(64) {
                on_progress(&DuplicateProgress {
                    phase: "partial",
                    done: n,
                    total,
                });
            }
            let file = DuplicateFile {
                path: c.path,
                mtime: c.mtime,
                seen,
            };
            Some(((c.size, hash), file))
        })
        .collect();
    cancel.check()?;
    let files_hashed = hashed.len() as u64;
    let partial_groups = regroup(hashed);

    // 3. Full hash, only where the partial hash did not already cover the whole file.
    let total_bytes: u64 = partial_groups
        .iter()
        .filter(|((size, _), _)| *size > 2 * EDGE)
        .map(|((size, _), g)| size * g.len() as u64)
        .sum();
    let read = AtomicU64::new(0);
    let mut groups: Vec<DuplicateGroup> = Vec::new();
    for ((size, partial), group) in partial_groups {
        cancel.check()?;
        // Small files were read completely by the partial hash: it is already the full hash.
        let confirmed: Vec<(blake3::Hash, Vec<DuplicateFile>)> = if size <= 2 * EDGE {
            vec![(partial, group)]
        } else {
            let hashed: Vec<(blake3::Hash, DuplicateFile)> = group
                .into_par_iter()
                .filter_map(|c| full_hash(&c.path, cancel, &read).ok().map(|h| (h, c)))
                .collect();
            on_progress(&DuplicateProgress {
                phase: "full",
                done: read.load(Ordering::Relaxed),
                total: total_bytes,
            });
            regroup(hashed)
        };
        for (hash, mut files) in confirmed {
            files.sort_by(|a, b| a.mtime.cmp(&b.mtime).then_with(|| a.path.cmp(&b.path)));
            groups.push(DuplicateGroup {
                size,
                hash: hash.to_hex().chars().take(16).collect(),
                wasted: size * (files.len() as u64 - 1),
                files,
            });
        }
    }
    cancel.check()?;
    groups.sort_by(|a, b| {
        b.wasted
            .cmp(&a.wasted)
            .then_with(|| a.files[0].path.cmp(&b.files[0].path))
    });
    let wasted = groups.iter().map(|g| g.wasted).sum();
    Ok(DuplicateReport {
        groups,
        files_considered,
        files_hashed,
        wasted,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_seen_through_two_mounts_is_one_file() {
        let files = vec![
            ("/data/a", Some((1, 7))),
            ("/mnt/data/a", Some((1, 7))),
            // The same number on another disk, and another number on the same one.
            ("/usb/a", Some((2, 7))),
            ("/data/b", Some((1, 8))),
            // Nothing is known about these.
            ("/x", None),
            ("/y", None),
        ];
        let kept: Vec<&str> = one_path_each(files, |f| f.1).iter().map(|f| f.0).collect();
        assert_eq!(kept, ["/data/a", "/usb/a", "/data/b", "/x", "/y"]);
    }

    #[test]
    fn the_trash_is_left_out_unless_it_is_what_is_searched() {
        let trash = [PathBuf::from("/h/.Trash")];
        let left_out =
            |path: &str, root: &str| is_trashed(Path::new(path), Path::new(root), &trash);
        assert!(left_out("/h/.Trash/a", "/h"));
        assert!(left_out("/usb/.Trash-1000/files/a", "/usb"));
        assert!(!left_out("/h/.Trash/old/a", "/h/.Trash/old"));
        assert!(!left_out("/h/a", "/h"));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_is_recognised_by_its_number() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        std::fs::write(at("a"), "x").unwrap();
        std::fs::write(at("b"), "x").unwrap();
        std::fs::hard_link(at("a"), at("same")).unwrap();
        assert!(file_id(&at("a")).is_some());
        assert_eq!(file_id(&at("a")), file_id(&at("same")));
        assert_ne!(file_id(&at("a")), file_id(&at("b")));
        assert_eq!(file_id(&at("gone")), None);
    }
}
