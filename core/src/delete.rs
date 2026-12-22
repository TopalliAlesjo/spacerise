//! Permanent deletion that looks at every name right before removing it.
//!
//! The guard checks a folder before it is deleted, but deleting a large folder takes time and
//! programs may write into it meanwhile. So this walk stops at the first DLL, driver, library
//! or keychain it meets, leaving that file and the folders above it. Names are tested when a
//! folder is listed, before anything in it goes; a folder that is not empty at the end was
//! written to, and is listed again.
//!
//! Links are removed as links. An entry swapped for a link during the walk is not followed
//! either: on Unix everything is done relative to open folders, and on Windows each folder is
//! kept open in a way that forbids renaming or replacing it.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::inspect::{needs_verification, protected_name};
use crate::safety::Refusal;

/// How often a folder that keeps filling up is listed again before giving up.
const MAX_PASSES: u32 = 16;

/// Why a deletion ended early.
#[derive(Debug)]
pub(crate) enum Cause {
    /// Something that must never be deleted appeared.
    Refused(Refusal),
    /// The system refused, or something else went wrong.
    Failed(String),
}

impl std::fmt::Display for Cause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Cause::Refused(refusal @ Refusal::NeedsVerification { examples, .. }) => {
                write!(f, "{refusal}")?;
                match examples.first() {
                    Some(path) => write!(f, ": {path}"),
                    None => Ok(()),
                }
            }
            Cause::Refused(refusal) => write!(f, "{refusal}"),
            Cause::Failed(error) => f.write_str(error),
        }
    }
}

/// A deletion that ended early.
#[derive(Debug)]
pub(crate) struct Failure {
    pub cause: Cause,
    /// Files, links and folders already removed.
    pub removed: u64,
}

impl From<crate::Error> for Failure {
    fn from(error: crate::Error) -> Failure {
        Failure {
            cause: Cause::Failed(error.to_string()),
            removed: 0,
        }
    }
}

/// What stops the walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StopAt {
    /// DLLs and drivers, personal libraries and keychains.
    Protected,
    /// Only DLLs and drivers: the libraries in the trash were put there by the user. Unused on
    /// Windows, where the shell empties the recycle bin.
    #[cfg_attr(windows, allow(dead_code))]
    VerifyOnly,
}

/// Deletes a file, a link (never its target) or a folder with everything in it.
pub(crate) fn remove(path: &Path, stop: StopAt) -> Result<(), Failure> {
    let mut removed = 0;
    sys::remove(path, stop, &mut removed).map_err(|cause| Failure { cause, removed })
}

/// Whether an entry with this name must stay.
fn refuse(
    name: &OsStr,
    is_dir: bool,
    stop: StopAt,
    path: impl FnOnce() -> PathBuf,
) -> Result<(), Cause> {
    if !is_dir && needs_verification(name) {
        return Err(Cause::Refused(Refusal::NeedsVerification {
            count: 1,
            examples: vec![path().display().to_string()],
        }));
    }
    if stop == StopAt::Protected
        && let Some(what) = protected_name(name)
    {
        return Err(Cause::Refused(Refusal::Protected {
            what: format!("contains {what} ({})", path().display()),
        }));
    }
    Ok(())
}

fn failed(path: &Path, error: impl Into<std::io::Error>) -> Cause {
    Cause::Failed(crate::Error::io(path, error.into()).to_string())
}

fn keeps_filling(path: &Path) -> Cause {
    Cause::Failed(format!("{} keeps changing", path.display()))
}

#[cfg(unix)]
mod sys {
    use std::ffi::{CStr, CString, OsStr};
    use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, fstat, open, openat, statat, unlinkat};
    use rustix::io::Errno;

    use super::{Cause, MAX_PASSES, StopAt, failed, keeps_filling, refuse};
    use crate::safety::Refusal;

    /// Folders kept open at once. Deeper trees close the outer ones and find them again
    /// through `..`, checking that it is still the same folder.
    const MAX_OPEN: usize = 64;

    const FOLDER: OFlags = OFlags::RDONLY
        .union(OFlags::DIRECTORY)
        .union(OFlags::CLOEXEC);

    /// Device and inode: which folder this is, whatever its name.
    type Id = (u64, u64);

    struct Frame {
        name: CString,
        fd: Option<OwnedFd>,
        id: Id,
        entries: Vec<(CString, FileType)>,
        passes: u32,
    }

    fn os(name: &CStr) -> &OsStr {
        OsStr::from_bytes(name.to_bytes())
    }

    #[allow(clippy::unnecessary_cast)] // The field types differ between systems.
    fn id_of(fd: BorrowedFd<'_>) -> Result<Id, Errno> {
        fstat(fd).map(|s| (s.st_dev as u64, s.st_ino as u64))
    }

    /// Path of the entry `last` below the open folders, for messages.
    fn path_of(root: &Path, stack: &[Frame], last: Option<&CStr>) -> PathBuf {
        let mut path = root.to_path_buf();
        path.extend(stack.iter().skip(1).map(|f| os(&f.name)));
        path.extend(last.map(os));
        path
    }

    fn type_of(fd: BorrowedFd<'_>, name: &CStr) -> Result<FileType, Errno> {
        statat(fd, name, AtFlags::SYMLINK_NOFOLLOW).map(|s| FileType::from_raw_mode(s.st_mode))
    }

    /// The entries of a folder.
    fn list(fd: BorrowedFd<'_>) -> Result<Vec<(CString, FileType)>, Errno> {
        let mut entries = Vec::new();
        for entry in Dir::read_from(fd)? {
            let entry = entry?;
            let name = entry.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            let kind = match entry.file_type() {
                FileType::Unknown => match type_of(fd, name) {
                    Ok(kind) => kind,
                    Err(Errno::NOENT) => continue,
                    Err(e) => return Err(e),
                },
                kind => kind,
            };
            entries.push((name.to_owned(), kind));
        }
        Ok(entries)
    }

    /// Lists a folder and refuses at once when something in it must stay, so that nothing
    /// next to it goes either. A link is only a link, whatever its name.
    fn fill(root: &Path, stack: &mut [Frame], stop: StopAt) -> Result<(), Cause> {
        let Some(fd) = stack.last().and_then(|f| f.fd.as_ref()) else {
            return Ok(());
        };
        let entries = list(fd.as_fd()).map_err(|e| failed(&path_of(root, stack, None), e))?;
        for (name, kind) in &entries {
            if *kind != FileType::Symlink {
                refuse(os(name), kind.is_dir(), stop, || {
                    path_of(root, stack, Some(name))
                })?;
            }
        }
        if let Some(frame) = stack.last_mut() {
            frame.entries = entries;
            frame.passes += 1;
        }
        Ok(())
    }

    /// Removes one file or link from an open folder.
    fn unlink(
        fd: BorrowedFd<'_>,
        name: &CStr,
        kind: FileType,
        stop: StopAt,
        path: impl Fn() -> PathBuf,
    ) -> Result<bool, Cause> {
        // A link with such a name may have become the real thing since it was listed.
        if kind == FileType::Symlink && refuse(os(name), false, stop, PathBuf::new).is_err() {
            match type_of(fd, name) {
                Ok(FileType::Symlink) => {}
                Ok(now) => refuse(os(name), now.is_dir(), stop, &path)?,
                Err(Errno::NOENT) => return Ok(false),
                Err(e) => return Err(failed(&path(), e)),
            }
        }
        match unlinkat(fd, name, AtFlags::empty()) {
            Ok(()) => Ok(true),
            Err(Errno::NOENT) => Ok(false),
            Err(e) => Err(failed(&path(), e)),
        }
    }

    pub(super) fn remove(root: &Path, stop: StopAt, removed: &mut u64) -> Result<(), Cause> {
        let error = |e: Errno| failed(root, e);
        let (Some(parent), Some(name)) = (root.parent(), root.file_name()) else {
            return Err(error(Errno::INVAL));
        };
        let name = CString::new(name.as_bytes()).map_err(|_| error(Errno::INVAL))?;
        let base = open(parent, FOLDER, Mode::empty()).map_err(error)?;
        let kind = type_of(base.as_fd(), &name).map_err(error)?;
        if kind != FileType::Symlink {
            refuse(os(&name), kind.is_dir(), stop, || root.to_path_buf())?;
        }
        if !kind.is_dir() {
            *removed += u64::from(unlink(base.as_fd(), &name, kind, stop, || {
                root.to_path_buf()
            })?);
            return Ok(());
        }

        let fd = openat(&base, &name, FOLDER | OFlags::NOFOLLOW, Mode::empty()).map_err(error)?;
        let id = id_of(fd.as_fd()).map_err(error)?;
        let disk = id.0;
        let mut stack = vec![Frame {
            name,
            fd: Some(fd),
            id,
            entries: Vec::new(),
            passes: 0,
        }];
        fill(root, &mut stack, stop)?;

        while let Some(frame) = stack.last_mut() {
            if let Some((name, kind)) = frame.entries.pop() {
                #[cfg(test)]
                super::hook::run(&path_of(root, &stack, Some(&name)));
                let here = || path_of(root, &stack, Some(&name));
                let Some(fd) = stack.last().and_then(|f| f.fd.as_ref()) else {
                    return Err(failed(&here(), Errno::BADF));
                };
                if kind.is_dir() {
                    match openat(fd, &name, FOLDER | OFlags::NOFOLLOW, Mode::empty()) {
                        Ok(child) => {
                            let id = id_of(child.as_fd()).map_err(|e| failed(&here(), e))?;
                            if id.0 != disk {
                                return Err(Cause::Refused(Refusal::ContainsMount {
                                    folder: here().display().to_string(),
                                }));
                            }
                            stack.push(Frame {
                                name,
                                fd: Some(child),
                                id,
                                entries: Vec::new(),
                                passes: 0,
                            });
                            if let Some(outer) = stack.len().checked_sub(MAX_OPEN + 1) {
                                stack[outer].fd = None;
                            }
                            fill(root, &mut stack, stop)?;
                            continue;
                        }
                        Err(Errno::NOENT) => continue,
                        // Replaced by a link or a file since it was listed.
                        Err(Errno::NOTDIR | Errno::LOOP | Errno::MLINK) => {}
                        // An empty folder can go even when it cannot be read.
                        Err(e) => match unlinkat(fd, &name, AtFlags::REMOVEDIR) {
                            Ok(()) => {
                                *removed += 1;
                                continue;
                            }
                            Err(_) => return Err(failed(&here(), e)),
                        },
                    }
                    let now = type_of(fd.as_fd(), &name).map_err(|e| failed(&here(), e))?;
                    if now != FileType::Symlink {
                        refuse(os(&name), now.is_dir(), stop, here)?;
                    }
                    *removed += u64::from(unlink(fd.as_fd(), &name, now, stop, here)?);
                } else {
                    *removed += u64::from(unlink(fd.as_fd(), &name, kind, stop, here)?);
                }
                continue;
            }

            // Everything listed is gone: remove the folder itself.
            let path = path_of(root, &stack, None);
            let Some(mut done) = stack.pop() else { break };
            if let Some(outer) = stack.last_mut()
                && outer.fd.is_none()
                && let Some(child) = &done.fd
            {
                let fd =
                    openat(child, "..", FOLDER, Mode::empty()).map_err(|e| failed(&path, e))?;
                if id_of(fd.as_fd()).map_err(|e| failed(&path, e))? != outer.id {
                    return Err(Cause::Failed(format!("{} was moved", path.display())));
                }
                outer.fd = Some(fd);
            }
            let outer = stack.last().and_then(|f| f.fd.as_ref()).unwrap_or(&base);
            match unlinkat(outer, &done.name, AtFlags::REMOVEDIR) {
                Ok(()) => *removed += 1,
                Err(Errno::NOENT) => {}
                Err(Errno::NOTEMPTY | Errno::EXIST) => {
                    // Something was written into it meanwhile: look at that too.
                    if done.passes >= MAX_PASSES {
                        return Err(keeps_filling(&path));
                    }
                    done.entries = Vec::new();
                    stack.push(done);
                    fill(root, &mut stack, stop)?;
                }
                Err(e) => return Err(failed(&path, e)),
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::OsString;
    use std::fs::{File, FileType, OpenOptions};
    use std::io::ErrorKind;
    use std::os::windows::fs::{FileTypeExt, OpenOptionsExt};
    use std::path::{Path, PathBuf};

    use super::{Cause, MAX_PASSES, StopAt, failed, keeps_filling, refuse};

    const FILE_SHARE_READ: u32 = 0x1;
    const FILE_SHARE_WRITE: u32 = 0x2;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

    struct Frame {
        path: PathBuf,
        /// Open without sharing deletion: nobody can rename, delete or replace the folder,
        /// so paths below it keep meaning the same thing.
        hold: File,
        entries: Vec<(OsString, FileType)>,
        passes: u32,
    }

    /// Opens a folder itself, never what a link or junction points to. `None` when it is not
    /// (or no longer) a plain folder.
    fn hold(path: &Path) -> std::io::Result<Option<File>> {
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let kind = file.metadata()?.file_type();
        Ok((kind.is_dir() && !kind.is_symlink()).then_some(file))
    }

    fn fill(frame: &mut Frame, stop: StopAt) -> Result<(), Cause> {
        let error = |e| failed(&frame.path, e);
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(&frame.path).map_err(error)? {
            let entry = entry.map_err(error)?;
            let kind = entry.file_type().map_err(error)?;
            if !kind.is_symlink() {
                refuse(&entry.file_name(), kind.is_dir(), stop, || entry.path())?;
            }
            entries.push((entry.file_name(), kind));
        }
        frame.entries = entries;
        frame.passes += 1;
        Ok(())
    }

    /// Removes a file, or a link or junction as such.
    fn unlink(path: &Path, stop: StopAt) -> Result<bool, Cause> {
        let md = match std::fs::symlink_metadata(path) {
            Ok(md) => md,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(failed(path, e)),
        };
        let kind = md.file_type();
        if !kind.is_symlink() {
            let name = path.file_name().unwrap_or_default();
            refuse(name, kind.is_dir(), stop, || path.to_path_buf())?;
        }
        let result = if kind.is_symlink_dir() {
            std::fs::remove_dir(path)
        } else {
            std::fs::remove_file(path).or_else(|e| {
                if e.kind() != ErrorKind::PermissionDenied || !md.permissions().readonly() {
                    return Err(e);
                }
                let mut writable = md.permissions();
                #[allow(clippy::permissions_set_readonly_false)] // Windows only.
                writable.set_readonly(false);
                std::fs::set_permissions(path, writable)?;
                std::fs::remove_file(path)
            })
        };
        match result {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(failed(path, e)),
        }
    }

    pub(super) fn remove(root: &Path, stop: StopAt, removed: &mut u64) -> Result<(), Cause> {
        let md = std::fs::symlink_metadata(root).map_err(|e| failed(root, e))?;
        if !md.is_dir() || md.file_type().is_symlink() {
            *removed += u64::from(unlink(root, stop)?);
            return Ok(());
        }
        refuse(root.file_name().unwrap_or_default(), true, stop, || {
            root.to_path_buf()
        })?;
        let mut stack = Vec::new();
        enter(root.to_path_buf(), &mut stack, stop, removed)?;
        while let Some(frame) = stack.last_mut() {
            if let Some((name, kind)) = frame.entries.pop() {
                let path = frame.path.join(name);
                #[cfg(test)]
                super::hook::run(&path);
                if kind.is_dir() && !kind.is_symlink() {
                    enter(path, &mut stack, stop, removed)?;
                } else {
                    *removed += u64::from(unlink(&path, stop)?);
                }
                continue;
            }
            let Some(Frame {
                path, hold, passes, ..
            }) = stack.pop()
            else {
                break;
            };
            drop(hold);
            // On a folder replaced by a link this removes the link only.
            match std::fs::remove_dir(&path) {
                Ok(()) => *removed += 1,
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) if e.kind() == ErrorKind::DirectoryNotEmpty => {
                    if passes >= MAX_PASSES {
                        return Err(keeps_filling(&path));
                    }
                    // Files another program still has open go a moment later.
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    enter(path, &mut stack, stop, removed)?;
                    if let Some(frame) = stack.last_mut() {
                        frame.passes += passes;
                    }
                }
                Err(e) => return Err(failed(&path, e)),
            }
        }
        Ok(())
    }

    /// Opens and lists a folder, or removes what replaced it.
    fn enter(
        path: PathBuf,
        stack: &mut Vec<Frame>,
        stop: StopAt,
        removed: &mut u64,
    ) -> Result<(), Cause> {
        match hold(&path) {
            Ok(Some(hold)) => {
                let mut frame = Frame {
                    path,
                    hold,
                    entries: Vec::new(),
                    passes: 0,
                };
                fill(&mut frame, stop)?;
                stack.push(frame);
                Ok(())
            }
            Ok(None) => {
                *removed += u64::from(unlink(&path, stop)?);
                Ok(())
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(failed(&path, e)),
        }
    }
}

/// Lets tests change the disk at an exact moment of the walk.
#[cfg(test)]
pub(crate) mod hook {
    use std::cell::RefCell;
    use std::path::Path;

    type Hook = Box<dyn FnMut(&Path)>;

    thread_local! {
        static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
    }

    /// Removes the hook at the end of a test: another one may run on the same thread.
    #[must_use]
    pub(crate) struct Active;

    impl Drop for Active {
        fn drop(&mut self) {
            HOOK.with_borrow_mut(|h| *h = None);
        }
    }

    /// Calls `hook` before each entry is removed (or entered), on this thread.
    pub(crate) fn set(hook: impl FnMut(&Path) + 'static) -> Active {
        HOOK.with_borrow_mut(|h| *h = Some(Box::new(hook)));
        Active
    }

    pub(super) fn run(path: &Path) {
        HOOK.with_borrow_mut(|h| {
            if let Some(hook) = h {
                hook(path);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }

    #[test]
    fn removes_files_and_trees() {
        let dir = tempfile::tempdir().unwrap();
        let tree = dir.path().join("tree");
        for i in 0..50 {
            write(&tree.join(format!("a{}/b/f{i}", i % 5)));
        }
        fs::create_dir_all(tree.join("empty")).unwrap();
        let locked = tree.join("a1/read-only");
        write(&locked);
        let mut permissions = fs::metadata(&locked).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&locked, permissions).unwrap();
        remove(&tree, StopAt::Protected).unwrap();
        assert!(!tree.exists());

        let file = dir.path().join("file");
        write(&file);
        remove(&file, StopAt::Protected).unwrap();
        assert!(!file.exists());
        assert_eq!(remove(&file, StopAt::Protected).unwrap_err().removed, 0);
    }

    #[test]
    fn stops_before_touching_the_folder_that_holds_a_dll_or_library() {
        for (name, stop, kept) in [
            ("x.DLL", StopAt::Protected, true),
            ("x.dll", StopAt::VerifyOnly, true),
            ("login.keychain-db", StopAt::Protected, true),
            ("login.keychain-db", StopAt::VerifyOnly, false),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let tree = dir.path().join("tree");
            write(&tree.join("in/side"));
            write(&tree.join("in").join(name));
            let result = remove(&tree, stop);
            assert_eq!(result.is_err(), kept, "{name}");
            assert_eq!(tree.join("in").join(name).exists(), kept);
            assert_eq!(tree.join("in/side").exists(), kept);
        }
    }

    #[test]
    fn a_dll_written_into_the_folder_being_emptied_survives() {
        let dir = tempfile::tempdir().unwrap();
        let tree = dir.path().join("tree");
        write(&tree.join("only"));
        let late = tree.join("late.dll");
        let target = late.clone();
        let _hook = hook::set(move |_| fs::write(&target, b"x").unwrap());
        let failure = remove(&tree, StopAt::Protected).unwrap_err();
        assert_eq!(failure.removed, 1);
        assert!(failure.cause.to_string().ends_with("late.dll"));
        assert!(late.exists());
    }

    #[test]
    fn other_files_written_meanwhile_go_too() {
        let dir = tempfile::tempdir().unwrap();
        let tree = dir.path().join("tree");
        write(&tree.join("only"));
        let late = tree.join("late.txt");
        let mut times = 0;
        let _hook = hook::set(move |_| {
            times += 1;
            if times == 1 {
                fs::write(&late, b"x").unwrap();
            }
        });
        remove(&tree, StopAt::Protected).unwrap();
        assert!(!tree.exists());
    }

    #[cfg(unix)]
    mod unix {
        use super::*;
        use std::os::unix::fs::symlink;

        #[test]
        fn very_deep_trees() {
            // Deeper than the open-folder limit and than the longest path the system takes.
            let dir = tempfile::tempdir().unwrap();
            let tree = dir.path().join("tree");
            fs::create_dir(&tree).unwrap();
            let flags = rustix::fs::OFlags::RDONLY;
            let mut at = rustix::fs::open(&tree, flags, rustix::fs::Mode::empty()).unwrap();
            let name = "a-fairly-long-folder-name";
            for _ in 0..1_000 {
                rustix::fs::mkdirat(&at, name, rustix::fs::Mode::RWXU).unwrap();
                at = rustix::fs::openat(&at, name, flags, rustix::fs::Mode::empty()).unwrap();
            }
            drop(at);
            remove(&tree, StopAt::Protected).unwrap();
            assert!(!tree.exists());
        }

        #[test]
        fn links_go_and_targets_stay_even_when_swapped_in_during_the_walk() {
            let dir = tempfile::tempdir().unwrap();
            let precious = dir.path().join("precious");
            write(&precious.join("photo"));
            let tree = dir.path().join("tree");
            write(&tree.join("victim/a"));
            symlink(&precious, tree.join("link")).unwrap();
            symlink("/nowhere", tree.join("x.dll")).unwrap();
            let (victim, target) = (tree.join("victim"), precious.clone());
            let aside = dir.path().join("aside");
            let moved = aside.clone();
            let _hook = hook::set(move |path| {
                if path == victim {
                    fs::rename(&victim, &moved).unwrap();
                    symlink(&target, &victim).unwrap();
                }
            });
            remove(&tree, StopAt::Protected).unwrap();
            assert!(!tree.exists());
            assert!(aside.join("a").exists());
            assert!(precious.join("photo").exists());
        }

        #[test]
        fn a_link_that_becomes_a_dll_survives() {
            let dir = tempfile::tempdir().unwrap();
            let tree = dir.path().join("tree");
            fs::create_dir(&tree).unwrap();
            let dll = tree.join("x.dll");
            symlink("/nowhere", &dll).unwrap();
            let target = dll.clone();
            let _hook = hook::set(move |_| {
                fs::remove_file(&target).unwrap();
                fs::write(&target, b"x").unwrap();
            });
            assert!(remove(&tree, StopAt::Protected).is_err());
            assert!(dll.exists());
        }
    }

    /// `cargo test --release -p spacerise-core -- --ignored deletion_speed --nocapture`
    #[test]
    #[ignore = "a benchmark"]
    fn deletion_speed() {
        let dir = tempfile::tempdir().unwrap();
        let tree = dir.path().join("tree");
        for round in 1..=3 {
            for ours in [true, false] {
                for i in 0..100_000 {
                    let folder = tree.join(format!("{}/{}", i % 10, i % 1_000));
                    if i < 1_000 {
                        fs::create_dir_all(&folder).unwrap();
                    }
                    fs::write(folder.join(format!("file-{i}.js")), b"x").unwrap();
                }
                let started = std::time::Instant::now();
                if ours {
                    remove(&tree, StopAt::Protected).unwrap();
                } else {
                    fs::remove_dir_all(&tree).unwrap();
                }
                let name = if ours { "checked" } else { "remove_dir_all" };
                println!("round {round}, {name}: {:.2?}", started.elapsed());
            }
        }
    }
}
