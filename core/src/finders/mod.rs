//! Finders for files worth a look: large files, old files, duplicates and empty folders.
//!
//! Finders only report. Cleaning what they find goes through the same safety guard and
//! preview as everything else, with [`crate::safety::Origin::User`].

pub mod duplicates;
pub mod empty;
pub mod leftovers;
pub mod screenshots;
pub mod types;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use ignore::{WalkBuilder, WalkState};
use serde::Serialize;

use crate::scan::{CancelToken, Fingerprint, NodeKind, ScanTree, fingerprint_of};
use crate::{Error, Result};

/// A file reported by a finder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundFile {
    /// Full path.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub path: PathBuf,
    /// Bytes on disk.
    pub size: u64,
    /// Modification time, Unix seconds.
    pub mtime: Option<i64>,
    /// Last time the file was opened or changed, Unix seconds (best effort, see [`find_old`]).
    pub last_used: Option<i64>,
    /// Kind of file, from its extension.
    pub file_type: types::FileType,
    /// What the search saw, compared before the file is cleaned.
    #[serde(skip)]
    pub seen: Fingerprint,
}

/// Files of at least `min_size` bytes in a scan, largest first, optionally of one type.
/// Cloud-only files and extra hard links are left out: removing them frees no space.
pub fn find_large(
    tree: &ScanTree,
    min_size: u64,
    limit: usize,
    only: Option<types::FileType>,
) -> Vec<FoundFile> {
    let mut found: Vec<FoundFile> = tree
        .ids()
        .filter_map(|id| {
            let node = tree.get(id)?;
            let wanted = node.kind() == NodeKind::File
                && node.size() >= min_size
                && !node.is_cloud_only()
                && !node.is_hardlink_duplicate();
            if !wanted {
                return None;
            }
            let file_type = types::file_type(&tree.name(id));
            only.is_none_or(|t| t == file_type).then(|| FoundFile {
                path: tree.path(id),
                size: node.size(),
                mtime: node.mtime(),
                last_used: node.mtime(),
                file_type,
                seen: Fingerprint {
                    kind: node.kind(),
                    mtime: node.mtime(),
                    len: Some(node.apparent_size()),
                },
            })
        })
        .collect();
    found.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    found.truncate(limit);
    found
}

fn secs(time: std::io::Result<std::time::SystemTime>) -> Option<i64> {
    let t = time.ok()?;
    t.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
}

/// Files under `roots` not used for `days` days, largest first.
///
/// "Used" is the later of the last access time and the last modification time. Many systems
/// update access times lazily (`relatime`) or not at all (`noatime`), so a file can look
/// older than it is, never newer: results are always shown for review, never auto-selected.
pub fn find_old(
    roots: &[PathBuf],
    days: u32,
    min_size: u64,
    now: i64,
    cancel: &CancelToken,
) -> Result<Vec<FoundFile>> {
    let cutoff = now - i64::from(days) * 86_400;
    let found: Mutex<Vec<FoundFile>> = Mutex::new(Vec::new());
    for root in roots.iter().filter(|r| r.is_dir()) {
        let mut builder = WalkBuilder::new(root);
        builder
            .standard_filters(false)
            .hidden(false)
            .follow_links(false)
            .same_file_system(true);
        builder.build_parallel().run(|| {
            Box::new(|entry| {
                if cancel.is_cancelled() {
                    return WalkState::Quit;
                }
                let Ok(entry) = entry else {
                    return WalkState::Continue;
                };
                if entry.file_name() == ".git" || entry.file_name() == "node_modules" {
                    return WalkState::Skip;
                }
                if !entry.file_type().is_some_and(|t| t.is_file()) {
                    return WalkState::Continue;
                }
                let Ok(md) = entry.metadata() else {
                    return WalkState::Continue;
                };
                if crate::scan::platform::is_cloud_only(&md) {
                    return WalkState::Continue;
                }
                let info = crate::scan::platform::meta_info(&md);
                let mtime = secs(md.modified());
                let last_used = mtime.max(secs(md.accessed()));
                if info.alloc >= min_size && last_used.is_some_and(|t| t < cutoff) {
                    found
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(FoundFile {
                            file_type: types::file_type(entry.file_name()),
                            path: entry.into_path(),
                            size: info.alloc,
                            mtime,
                            last_used,
                            seen: fingerprint_of(&md),
                        });
                }
                WalkState::Continue
            })
        });
        cancel.check()?;
    }
    let mut found = found.into_inner().unwrap_or_else(PoisonError::into_inner);
    found.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    Ok(found)
}

/// The default folders searched for old files: Downloads and Desktop.
pub fn default_old_roots() -> Vec<PathBuf> {
    [crate::paths::downloads_dir(), crate::paths::desktop_dir()]
        .into_iter()
        .flatten()
        .collect()
}

/// Checks that a root exists and is a folder.
pub fn check_root(path: &Path) -> Result<()> {
    if path.is_dir() {
        Ok(())
    } else {
        Err(Error::InvalidInput(format!(
            "{} is not a folder",
            path.display()
        )))
    }
}
