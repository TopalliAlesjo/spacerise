//! Duplicate files: same size, then same partial hash, then same full BLAKE3 hash.
//!
//! Only candidates that survive each step are read further, so most files are never
//! opened at all. Cloud-only files are never opened (that would download them), and hard
//! links to the same file are not duplicates (deleting one frees nothing).

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use rayon::prelude::*;
use serde::Serialize;

use crate::Result;
use crate::scan::{CancelToken, NodeKind, ScanOptions, scan};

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

/// A file in a duplicate group.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateFile {
    /// Full path.
    pub path: PathBuf,
    /// Modification time, Unix seconds.
    pub mtime: Option<i64>,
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

/// Splits candidates into groups by key, keeping only groups with two or more files.
fn regroup<K: std::hash::Hash + Eq>(items: Vec<(K, Candidate)>) -> Vec<(K, Vec<Candidate>)> {
    let mut map: HashMap<K, Vec<Candidate>> = HashMap::new();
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
        files_considered += 1;
        by_size.entry(size).or_default().push(Candidate {
            path: tree.path(id),
            size,
            mtime: node.mtime(),
        });
    }
    drop(tree);
    let same_size: Vec<Candidate> = by_size
        .into_values()
        .filter(|g| g.len() > 1)
        .flatten()
        .collect();
    cancel.check()?;

    // 2. Partial hash.
    let total = same_size.len() as u64;
    let done = AtomicU64::new(0);
    let hashed: Vec<((u64, blake3::Hash), Candidate)> = same_size
        .into_par_iter()
        .filter_map(|c| {
            if cancel.is_cancelled() {
                return None;
            }
            let hash = partial_hash(&c.path, c.size).ok()?;
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(64) {
                on_progress(&DuplicateProgress {
                    phase: "partial",
                    done: n,
                    total,
                });
            }
            Some(((c.size, hash), c))
        })
        .collect();
    cancel.check()?;
    let files_hashed = hashed.len() as u64;
    let partial_groups = regroup(hashed);

    // 3. Full hash, only where the partial hash did not already cover the whole file.
    let total_bytes: u64 = partial_groups
        .iter()
        .flat_map(|(_, g)| g)
        .filter(|c| c.size > 2 * EDGE)
        .map(|c| c.size)
        .sum();
    let read = AtomicU64::new(0);
    let mut groups: Vec<DuplicateGroup> = Vec::new();
    for ((size, partial), group) in partial_groups {
        cancel.check()?;
        // Small files were read completely by the partial hash: it is already the full hash.
        let confirmed: Vec<(blake3::Hash, Vec<Candidate>)> = if size <= 2 * EDGE {
            vec![(partial, group)]
        } else {
            let hashed: Vec<(blake3::Hash, Candidate)> = group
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
                files: files
                    .into_iter()
                    .map(|c| DuplicateFile {
                        path: c.path,
                        mtime: c.mtime,
                    })
                    .collect(),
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
