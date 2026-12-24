//! The user's trash / recycle bin: how big it is, whether it holds files to verify by hand,
//! and emptying it (permanent).
//!
//! Every function takes the trash locations (see [`locations`]), so tests never reach the
//! real trash. With no location there is no trash.

use std::path::PathBuf;

use crate::delete::{Cause, Failure};
#[cfg(not(windows))]
use crate::delete::{StopAt, remove};
use crate::inspect::{Contents, inspect};
use crate::safety::{Origin, Refusal, check_contents};
use crate::scan::CancelToken;
use crate::{Error, Result};

/// What is in the trash.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrashState {
    /// Bytes on disk.
    pub bytes: u64,
    /// Number of items.
    pub items: u64,
    /// Why the trash must not be emptied, if so.
    pub refusal: Option<Refusal>,
}

/// Where the trash is: its folders on macOS and Linux, one name for the whole recycle bin
/// on Windows, which is only reached through the shell.
pub fn locations() -> Vec<PathBuf> {
    if cfg!(windows) {
        return vec![PathBuf::from("Recycle Bin")];
    }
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

/// Adds the contents of one trashed item or trash folder to the total.
fn merge(all: &mut Contents, one: Contents) {
    all.verify.count += one.verify.count;
    all.verify.examples.extend(one.verify.examples);
    all.verify.examples.truncate(3);
    all.mount = all.mount.take().or(one.mount);
    all.unreadable = all.unreadable.take().or(one.unreadable);
}

/// The reason not to empty a trash with these contents. The user threw away the libraries,
/// repositories and cloud files in it on purpose, so only DLLs and what cannot be checked
/// stand in the way.
fn refusal(contents: Contents) -> Option<Refusal> {
    let relevant = Contents {
        verify: contents.verify,
        mount: contents.mount,
        unreadable: contents.unreadable,
        ..Contents::default()
    };
    check_contents(&relevant, Origin::Rule).err()
}

/// Whether the trash may be emptied.
pub(crate) fn check(locations: &[PathBuf]) -> std::result::Result<(), Refusal> {
    match analyze(locations, &CancelToken::new()) {
        Ok(state) => match state.and_then(|s| s.refusal) {
            Some(refusal) => Err(refusal),
            None => Ok(()),
        },
        Err(_) => Err(Refusal::Unreadable {
            folder: locations
                .first()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        }),
    }
}

#[cfg(windows)]
fn bin_error(e: trash::Error) -> Error {
    Error::Tool {
        tool: "recycle bin".into(),
        message: e.to_string(),
    }
}

/// What a recycled item holds. A deleted file or folder lives on as `$R...` in the hidden
/// recycle folder (the item's id is that path); when that cannot be reached, only the name
/// it had is known, which is enough for a file but not for a folder.
#[cfg(windows)]
fn recycled_contents(item: &trash::TrashItem, is_folder: Option<bool>) -> Contents {
    use crate::inspect::{Verify, needs_verification};
    let original = item.original_path().display().to_string();
    if needs_verification(&item.name) && is_folder != Some(true) {
        return Contents {
            verify: Verify {
                count: 1,
                examples: vec![original],
            },
            ..Contents::default()
        };
    }
    match inspect(std::path::Path::new(&item.id), &CancelToken::new()) {
        Ok(mut inspection) => {
            // Show where the files were, not their name in the recycle folder.
            let id = item.id.to_string_lossy();
            for example in &mut inspection.contents.verify.examples {
                if let Some(rest) = example.strip_prefix(&*id) {
                    *example = format!("{original}{rest}");
                }
            }
            inspection.contents
        }
        Err(_) if is_folder == Some(false) => Contents::default(),
        Err(_) => Contents {
            unreadable: Some(item.original_path()),
            ..Contents::default()
        },
    }
}

/// Measures the trash and checks what is in it. `Ok(None)` when there is no trash folder.
#[cfg(windows)]
pub fn analyze(locations: &[PathBuf], cancel: &CancelToken) -> Result<Option<TrashState>> {
    if locations.is_empty() {
        return Ok(None);
    }
    let items = trash::os_limited::list().map_err(bin_error)?;
    let mut bytes = 0;
    let mut contents = Contents::default();
    for item in &items {
        cancel.check()?;
        let size = trash::os_limited::metadata(item).ok().map(|m| m.size);
        bytes += size.and_then(|s| s.size()).unwrap_or(0);
        merge(
            &mut contents,
            recycled_contents(item, size.map(|s| s.entries().is_some())),
        );
    }
    Ok(Some(TrashState {
        bytes,
        items: items.len() as u64,
        refusal: refusal(contents),
    }))
}

/// Measures the trash and checks what is in it. `Ok(None)` when there is no trash folder.
#[cfg(not(windows))]
pub fn analyze(locations: &[PathBuf], cancel: &CancelToken) -> Result<Option<TrashState>> {
    let mut found = false;
    let mut state = TrashState::default();
    let mut contents = Contents::default();
    for dir in locations {
        match std::fs::read_dir(dir) {
            Ok(entries) => {
                found = true;
                if !dir.ends_with("info") {
                    state.items += entries
                        .filter(|e| e.as_ref().is_ok_and(|e| e.file_name() != ".DS_Store"))
                        .count() as u64;
                }
                // The trash folder itself may be a link: look at what emptying it would reach.
                let real = dir.canonicalize().map_err(|e| Error::io(dir, e))?;
                let inspection = inspect(&real, cancel)?;
                state.bytes += inspection.measure.size;
                merge(&mut contents, inspection.contents);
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
            Err(e) => return Err(Error::io(dir, e)),
        }
    }
    state.refusal = refusal(contents);
    Ok(found.then_some(state))
}

/// Deletes one item of the trash for good, unless it holds something that must stay. The caller
/// has checked that `location` is an item of the user's trash that came from `original`.
#[cfg(windows)]
pub(crate) fn remove_item(
    location: &std::path::Path,
    original: &std::path::Path,
    _look: crate::scan::Fingerprint,
) -> std::result::Result<(), String> {
    // The shell goes by the id alone. Listing the whole bin for every item would take minutes.
    let item = trash::TrashItem {
        id: location.as_os_str().to_owned(),
        name: original.file_name().unwrap_or_default().to_owned(),
        original_parent: original.parent().map(PathBuf::from).unwrap_or_default(),
        time_deleted: 0,
    };
    let size = trash::os_limited::metadata(&item).ok().map(|m| m.size);
    let contents = recycled_contents(&item, size.map(|s| s.entries().is_some()));
    if let Some(refusal) = refusal(contents) {
        return Err(refusal.to_string());
    }
    trash::os_limited::purge_all([item]).map_err(|e| bin_error(e).to_string())?;
    // The shell can give up without saying so.
    if std::fs::symlink_metadata(location).is_ok() {
        return Err("the system did not delete it".into());
    }
    Ok(())
}

/// Deletes one item of the trash for good, unless it holds something that must stay. The caller
/// has checked that `location` is an item of the user's trash, and that it looks like `look`.
#[cfg(not(windows))]
pub(crate) fn remove_item(
    location: &std::path::Path,
    _original: &std::path::Path,
    look: crate::scan::Fingerprint,
) -> std::result::Result<(), String> {
    // A link goes as a link: what it leads to does not matter.
    if look.kind != crate::scan::NodeKind::Symlink {
        let inspection = inspect(location, &CancelToken::new()).map_err(|e| e.to_string())?;
        if let Some(refusal) = refusal(inspection.contents) {
            return Err(refusal.to_string());
        }
    }
    remove(location, StopAt::VerifyOnly).map_err(|f| f.cause.to_string())?;
    forget_info(location);
    Ok(())
}

/// Linux keeps a note next to each item, which has no use once the item is gone.
#[cfg(not(windows))]
pub(crate) fn forget_info(location: &std::path::Path) {
    if cfg!(target_os = "macos") {
        return;
    }
    let (Some(files), Some(name)) = (location.parent(), location.file_name()) else {
        return;
    };
    if files.file_name() == Some(std::ffi::OsStr::new("files"))
        && let Some(trash) = files.parent()
    {
        let mut info = name.to_owned();
        info.push(".trashinfo");
        // Best effort: a leftover note is ignored by file managers.
        let _ = std::fs::remove_file(trash.join("info").join(info));
    }
}

/// Empties the trash. This is permanent. The shell deletes the items, so each one is checked
/// right before it goes; something trashed after the list was read stays.
#[cfg(windows)]
pub(crate) fn empty(locations: &[PathBuf]) -> std::result::Result<(), Failure> {
    if locations.is_empty() {
        return Ok(());
    }
    let items = trash::os_limited::list().map_err(bin_error)?;
    for (removed, item) in (0..).zip(items) {
        let size = trash::os_limited::metadata(&item).ok().map(|m| m.size);
        let contents = recycled_contents(&item, size.map(|s| s.entries().is_some()));
        if let Some(refusal) = refusal(contents) {
            return Err(Failure {
                cause: Cause::Refused(refusal),
                removed,
            });
        }
        trash::os_limited::purge_all([item]).map_err(|e| Failure {
            cause: Cause::Failed(bin_error(e).to_string()),
            removed,
        })?;
    }
    Ok(())
}

/// Empties the trash. This is permanent, and stops at a DLL trashed meanwhile.
#[cfg(not(windows))]
pub(crate) fn empty(locations: &[PathBuf]) -> std::result::Result<(), Failure> {
    let mut removed = 0;
    for dir in locations {
        let failed = |e, removed| Failure {
            cause: Cause::Failed(Error::io(dir, e).to_string()),
            removed,
        };
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(failed(e, removed)),
        };
        // Read the list first: removing entries while reading can skip some.
        let entries: Vec<_> = entries
            .collect::<std::io::Result<_>>()
            .map_err(|e| failed(e, removed))?;
        for entry in entries {
            remove(&entry.path(), StopAt::VerifyOnly).map_err(|f| Failure {
                removed: f.removed + removed,
                ..f
            })?;
            removed += 1;
        }
    }
    Ok(())
}
