//! The user's trash / recycle bin: how big it is, and emptying it (permanent).

#[cfg(not(windows))]
use std::path::PathBuf;

use crate::scan::CancelToken;
#[cfg(not(windows))]
use crate::scan::measure;
use crate::{Error, Result};

/// Size of the trash.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrashSize {
    /// Bytes on disk.
    pub bytes: u64,
    /// Number of items.
    pub items: u64,
}

/// Folders holding the trash on macOS and Linux.
#[cfg(not(windows))]
fn trash_dirs() -> Vec<PathBuf> {
    let Some(home) = crate::paths::home_dir() else {
        return Vec::new();
    };
    if cfg!(target_os = "macos") {
        vec![home.join(".Trash")]
    } else {
        let data = directories::BaseDirs::new()
            .map(|b| b.data_dir().to_path_buf())
            .unwrap_or_else(|| home.join(".local/share"));
        vec![data.join("Trash/files"), data.join("Trash/info")]
    }
}

/// Measures the trash. `Ok(None)` when there is no trash folder.
pub fn analyze(cancel: &CancelToken) -> Result<Option<TrashSize>> {
    #[cfg(windows)]
    {
        let _ = cancel;
        let items = trash::os_limited::list().map_err(|e| Error::Tool {
            tool: "recycle bin".into(),
            message: e.to_string(),
        })?;
        let mut size = TrashSize {
            bytes: 0,
            items: items.len() as u64,
        };
        for item in &items {
            if let Ok(meta) = trash::os_limited::metadata(item) {
                size.bytes += meta.size.size().unwrap_or(0);
            }
        }
        Ok(Some(size))
    }
    #[cfg(not(windows))]
    {
        let mut found = false;
        let mut size = TrashSize::default();
        for dir in trash_dirs() {
            match std::fs::read_dir(&dir) {
                Ok(entries) => {
                    found = true;
                    if dir.ends_with("files") || dir.ends_with(".Trash") {
                        size.items += entries
                            .filter(|e| e.as_ref().is_ok_and(|e| e.file_name() != ".DS_Store"))
                            .count() as u64;
                    }
                    size.bytes += measure(&dir, cancel)?.size;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e)
                    if e.kind() == std::io::ErrorKind::PermissionDenied
                        || e.raw_os_error() == Some(1) =>
                {
                    return Err(Error::Tool {
                        tool: "trash".into(),
                        message: "the Trash cannot be read without Full Disk Access".into(),
                    });
                }
                Err(e) => return Err(Error::io(&dir, e)),
            }
        }
        Ok(found.then_some(size))
    }
}

/// Empties the trash. This is permanent.
pub fn empty() -> Result<()> {
    #[cfg(windows)]
    {
        let items = trash::os_limited::list().map_err(|e| Error::Tool {
            tool: "recycle bin".into(),
            message: e.to_string(),
        })?;
        trash::os_limited::purge_all(items).map_err(|e| Error::Tool {
            tool: "recycle bin".into(),
            message: e.to_string(),
        })
    }
    #[cfg(not(windows))]
    {
        for dir in trash_dirs() {
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(Error::io(&dir, e)),
            };
            for entry in entries {
                let entry = entry.map_err(|e| Error::io(&dir, e))?;
                let path = entry.path();
                // `file_type` does not follow symlinks: a link is removed, never its target.
                let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
                let result = if is_dir {
                    std::fs::remove_dir_all(&path)
                } else {
                    std::fs::remove_file(&path)
                };
                result.map_err(|e| Error::io(&path, e))?;
            }
        }
        Ok(())
    }
}
