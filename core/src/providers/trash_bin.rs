//! The user's trash / recycle bin: how big it is, whether it holds files to verify by hand,
//! and emptying it (permanent).
//!
//! Every function takes the trash locations (see [`locations`]), so tests never reach the
//! real trash. With no location there is no trash.

#[cfg(not(windows))]
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::delete::{Cause, Failure};
#[cfg(not(windows))]
use crate::delete::{StopAt, remove};
use crate::inspect::{Contents, Verify, inspect, needs_verification};
use crate::safety::{Origin, Refusal, check_contents};
use crate::scan::CancelToken;
use crate::{Error, Result};

/// Notes about trashed items are small text files.
#[cfg(not(windows))]
const MAX_NOTE: u64 = 1 << 20;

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

/// What a trashed file was called before, when it was a DLL or driver and its name in the trash no
/// longer says so: Linux makes a second `codec.dll` into `codec.dll.2`, and keeps the path it had
/// in a note. Without a readable note the number alone is left out.
#[cfg(not(windows))]
fn hidden_library(item: &Path) -> Option<PathBuf> {
    let (files, name) = (item.parent()?, item.file_name()?);
    let is_file = || std::fs::symlink_metadata(item).is_ok_and(|m| !m.is_dir() && !m.is_symlink());
    if files.file_name()? != "files" || needs_verification(name) || !is_file() {
        return None;
    }
    let original = original_path(&note_of(files, name)?).or_else(|| {
        let numbered = Path::new(name);
        let number = numbered.extension()?.as_encoded_bytes();
        let stem = numbered.file_stem()?;
        number
            .iter()
            .all(u8::is_ascii_digit)
            .then(|| item.with_file_name(stem))
    })?;
    needs_verification(original.file_name()?).then_some(original)
}

/// The note Linux keeps for an item of a `files` folder.
#[cfg(not(windows))]
fn note_of(files: &Path, name: &OsStr) -> Option<PathBuf> {
    let mut info = name.to_owned();
    info.push(".trashinfo");
    Some(files.parent()?.join("info").join(info))
}

/// The path in a note: the first `Path=` counts, percent-encoded.
#[cfg(not(windows))]
fn original_path(note: &Path) -> Option<PathBuf> {
    use std::io::Read;
    use std::os::unix::ffi::OsStringExt;
    if !std::fs::symlink_metadata(note).ok()?.is_file() {
        return None;
    }
    let mut text = Vec::new();
    let file = std::fs::File::open(note).ok()?;
    file.take(MAX_NOTE).read_to_end(&mut text).ok()?;
    let value = text.split(|b| *b == b'\n').find_map(|line| {
        let equals = line.iter().position(|b| *b == b'=')?;
        (line[..equals].trim_ascii() == b"Path").then(|| line[equals + 1..].trim_ascii())
    })?;
    let mut name = Vec::with_capacity(value.len());
    let mut at = 0;
    while let Some(&byte) = value.get(at) {
        let digit = |at: usize| char::from(*value.get(at)?).to_digit(16);
        let escaped = digit(at + 1).zip(digit(at + 2)).filter(|_| byte == b'%');
        name.push(escaped.map_or(byte, |(high, low)| (high * 16 + low) as u8));
        at += if escaped.is_some() { 3 } else { 1 };
    }
    let path = PathBuf::from(std::ffi::OsString::from_vec(name));
    path.file_name().is_some().then_some(path)
}

#[cfg(not(windows))]
fn library(path: &Path) -> Contents {
    Contents {
        verify: Verify {
            count: 1,
            examples: vec![path.to_path_buf()],
        },
        ..Contents::default()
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
    let original = item.original_path();
    if needs_verification(&item.name) && is_folder != Some(true) {
        return Contents {
            verify: Verify {
                count: 1,
                examples: vec![original],
            },
            ..Contents::default()
        };
    }
    match inspect(Path::new(&item.id), &CancelToken::new()) {
        Ok(mut inspection) => {
            // Show where the files were, not their name in the recycle folder.
            for example in &mut inspection.contents.verify.examples {
                *example = match example.strip_prefix(&item.id) {
                    // Joining nothing would add a separator.
                    Ok(rest) if rest.as_os_str().is_empty() => original.clone(),
                    Ok(rest) => original.join(rest),
                    Err(_) => continue,
                };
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
                if dir.ends_with("files") {
                    let items = std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))?;
                    for item in items {
                        let item = item.map_err(|e| Error::io(dir, e))?;
                        if let Some(original) = hidden_library(&item.path()) {
                            merge(&mut contents, library(&original));
                        }
                    }
                }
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
    location: &Path,
    original: &Path,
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
    forget_note(location);
    Ok(())
}

/// Windows keeps a note next to each item (`$I...` for `$R...`). The shell can leave it there when
/// it deletes the item by its path.
#[cfg(windows)]
fn forget_note(location: &Path) {
    let name = location.file_name().unwrap_or_default().to_string_lossy();
    if let Some(rest) = name.strip_prefix("$R")
        && std::fs::symlink_metadata(location).is_err()
    {
        // Best effort: a note without its item is not shown in the recycle bin.
        let _ = std::fs::remove_file(location.with_file_name(format!("$I{rest}")));
    }
}

/// Deletes one item of the trash for good, unless it holds something that must stay. The caller
/// has checked that `location` is an item of the user's trash, and that it looks like `look`.
#[cfg(not(windows))]
pub(crate) fn remove_item(
    location: &Path,
    original: &Path,
    look: crate::scan::Fingerprint,
) -> std::result::Result<(), String> {
    // A link goes as a link: what it leads to does not matter.
    if look.kind != crate::scan::NodeKind::Symlink {
        let inspection = inspect(location, &CancelToken::new()).map_err(|e| e.to_string())?;
        if let Some(refusal) = refusal(inspection.contents) {
            return Err(refusal.to_string());
        }
        // The name in the trash can hide what it was.
        let was_library = look.kind != crate::scan::NodeKind::Dir
            && original.file_name().is_some_and(needs_verification);
        let hidden = hidden_library(location).or_else(|| was_library.then(|| original.into()));
        if let Some(refusal) = hidden.and_then(|path| refusal(library(&path))) {
            return Err(refusal.to_string());
        }
    }
    remove(location, StopAt::VerifyOnly).map_err(|f| f.cause.to_string())?;
    forget_info(location);
    Ok(())
}

/// Linux keeps a note next to each item, which has no use once the item is gone.
#[cfg(not(windows))]
pub(crate) fn forget_info(location: &Path) {
    if cfg!(target_os = "macos") {
        return;
    }
    let (Some(files), Some(name)) = (location.parent(), location.file_name()) else {
        return;
    };
    if files.file_name() == Some(OsStr::new("files"))
        && let Some(note) = note_of(files, name)
    {
        // Best effort: a leftover note is ignored by file managers.
        let _ = std::fs::remove_file(note);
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
        let location = PathBuf::from(&item.id);
        trash::os_limited::purge_all([item]).map_err(|e| Failure {
            cause: Cause::Failed(bin_error(e).to_string()),
            removed,
        })?;
        forget_note(&location);
    }
    Ok(())
}

/// Whether the item a note of an `info` folder speaks of is still in the trash.
#[cfg(not(windows))]
fn is_in_use(note: &Path) -> bool {
    let item = || {
        Some(
            note.parent()?
                .parent()?
                .join("files")
                .join(note.file_stem()?),
        )
    };
    item().is_some_and(|item| std::fs::symlink_metadata(item).is_ok())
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
            let path = entry.path();
            if let Some(refusal) = hidden_library(&path).and_then(|p| refusal(library(&p))) {
                return Err(Failure {
                    cause: Cause::Refused(refusal),
                    removed,
                });
            }
            // Trashed after the list was read: its note still says what it is.
            if dir.ends_with("info") && is_in_use(&path) {
                continue;
            }
            remove(&path, StopAt::VerifyOnly).map_err(|f| Failure {
                removed: f.removed + removed,
                ..f
            })?;
            removed += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use crate::scan::fingerprint;
    use std::fs;

    /// A trash like the ones on Linux.
    struct Bin(tempfile::TempDir);

    impl Bin {
        fn new() -> Bin {
            let dir = tempfile::tempdir().unwrap();
            for folder in ["files", "info"] {
                fs::create_dir(dir.path().join(folder)).unwrap();
            }
            Bin(dir)
        }

        fn places(&self) -> Vec<PathBuf> {
            ["files", "info"].map(|f| self.0.path().join(f)).into()
        }

        fn add(&self, name: &str, original: &str) -> PathBuf {
            let note = format!("[Trash Info]\nPath={original}\nDeletionDate=2026-01-02T03:04:05\n");
            fs::write(self.note(name), note).unwrap();
            let item = self.0.path().join("files").join(name);
            fs::write(&item, name).unwrap();
            item
        }

        fn note(&self, name: &str) -> PathBuf {
            self.0.path().join(format!("info/{name}.trashinfo"))
        }
    }

    #[test]
    fn a_library_renamed_by_the_trash_is_recognised() {
        for (name, original) in [
            ("codec.dll.2", "/home/me/codec.dll"),
            ("codec.dll.3", "/home/me/%63odec%2EDL%4c"),
            ("other", "relative/x.sys"),
            ("x.ocx.2", ""),
        ] {
            let bin = Bin::new();
            let library = bin.add(name, original);
            let state = analyze(&bin.places(), &CancelToken::new())
                .unwrap()
                .unwrap();
            let Some(Refusal::NeedsVerification { count: 1, .. }) = state.refusal else {
                panic!("{name}: {state:?}");
            };
            assert_eq!(state.items, 1);
            // Even when the look before did not see it.
            let failure = empty(&bin.places()).unwrap_err();
            assert!(matches!(failure.cause, Cause::Refused(_)));
            let look = fingerprint(&library).unwrap();
            assert!(remove_item(&library, Path::new("/x"), look).is_err());
            assert!(library.exists() && bin.note(name).exists());
        }
        // The clean log knows the name too.
        let bin = Bin::new();
        let library = bin.add("a", "/a");
        let look = fingerprint(&library).unwrap();
        assert!(remove_item(&library, Path::new("/home/x.drv"), look).is_err());
        assert!(library.exists());
    }

    #[test]
    fn only_files_are_libraries_and_each_counts_once() {
        let bin = Bin::new();
        let folder = bin.add("bundle.dll.2", "/home/me/bundle.dll");
        fs::remove_file(&folder).unwrap();
        fs::create_dir(&folder).unwrap();
        let link = bin.add("link.dll.2", "/home/me/link.dll");
        fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink("/nowhere", &link).unwrap();
        bin.add("notes.txt.2", "/home/me/dll/notes.txt");
        let refusal = |bin: &Bin| {
            let state = analyze(&bin.places(), &CancelToken::new()).unwrap();
            state.unwrap().refusal
        };
        assert_eq!(refusal(&bin), None);
        empty(&bin.places()).unwrap();
        for place in bin.places() {
            assert_eq!(fs::read_dir(place).unwrap().count(), 0);
        }
        bin.add("codec.dll", "/home/me/codec.dll");
        let one = refusal(&bin);
        assert!(
            matches!(one, Some(Refusal::NeedsVerification { count: 1, .. })),
            "{one:?}"
        );
    }

    #[test]
    fn an_item_trashed_meanwhile_keeps_its_note() {
        let bin = Bin::new();
        bin.add("a", "/home/me/a");
        let (late, note) = (
            bin.0.path().join("files/codec.dll.2"),
            bin.note("codec.dll.2"),
        );
        let paths = (late.clone(), note.clone());
        // Written while an item listed before is being removed.
        let mut written = false;
        fs::create_dir(bin.0.path().join("files/folder")).unwrap();
        fs::write(bin.0.path().join("files/folder/x"), "x").unwrap();
        let _hook = crate::delete::hook::set(move |_| {
            if !std::mem::replace(&mut written, true) {
                fs::write(&paths.0, "x").unwrap();
                fs::write(&paths.1, "[Trash Info]\nPath=/home/me/codec.dll\n").unwrap();
            }
        });
        empty(&bin.places()).unwrap();
        assert!(late.exists() && note.exists());
        assert!(!bin.note("a").exists());
    }
}
