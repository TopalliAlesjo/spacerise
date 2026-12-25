//! Moving items to the system trash and remembering where each one landed, so that a clean
//! can be undone (see [`super::restore`]).
//!
//! macOS tells where it put an item, so nothing has to be searched and Full Disk Access is
//! not needed. Windows and Linux do not, but their trash records where every item came from:
//! it is read once, after the clean.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::safety::{SafetyGuard, canonical_deep};
use crate::scan::platform::meta_info;
use crate::scan::{Fingerprint, NodeKind, fingerprint};

/// An item in the trash: where it is, where it was, and how to recognise it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trashed {
    /// Where the item is in the trash.
    #[serde(with = "crate::path_serde")]
    pub location: PathBuf,
    /// The folder it was in, with links resolved.
    #[serde(with = "crate::path_serde")]
    pub folder: PathBuf,
    /// What it looks like.
    pub identity: Identity,
}

/// How to recognise an item: names in the trash are reused once it is emptied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    /// Kind, length and date.
    #[serde(flatten)]
    pub fingerprint: Fingerprint,
    /// File number on its disk, where the system has one.
    #[serde(default)]
    pub inode: Option<u64>,
}

impl Identity {
    /// What `path` looks like now. Links are not followed.
    pub(crate) fn of(path: &Path) -> std::io::Result<Identity> {
        let inode = meta_info(&std::fs::symlink_metadata(path)?).ino;
        Ok(Identity {
            fingerprint: fingerprint(path).map_err(std::io::Error::other)?,
            inode: (inode != 0).then_some(inode),
        })
    }

    /// Whether both describe the same item. The file number is enough on its own (opening a
    /// folder in Finder changes its date), and so are size and date (some disks renumber
    /// their files). A folder has no size, so its date alone would prove little.
    pub(crate) fn matches(&self, now: &Identity) -> bool {
        let (was, is) = (self.fingerprint, now.fingerprint);
        if was.kind != is.kind {
            return false;
        }
        let same_number = self.inode.is_some() && self.inode == now.inode;
        let no_numbers = self.inode.is_none() || now.inode.is_none();
        let same_look = was.mtime.is_some() && was.mtime == is.mtime && was.len == is.len;
        same_number || (same_look && (is.kind != NodeKind::Dir || no_numbers))
    }

    /// Like [`Identity::matches`], for what cannot be undone. Two known numbers must be the same.
    /// Most disks give the number of a deleted file to the next one, so the item must look the
    /// same too, unless `unique_numbers` says that this disk never does.
    pub(crate) fn certainly_matches(&self, now: &Identity, unique_numbers: bool) -> bool {
        let same_number = self.inode.zip(now.inode).map(|(was, is)| was == is);
        self.matches(now)
            && match same_number {
                Some(true) if unique_numbers => true,
                Some(false) => false,
                _ => self.fingerprint == now.fingerprint,
            }
    }
}

/// Whether the disk of `path` never uses a file number twice. Of the ones known, only APFS.
pub(crate) fn has_unique_numbers(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        // A link is not followed: its folder is on the same disk.
        let stat = path.parent().and_then(|p| rustix::fs::statfs(p).ok());
        stat.is_some_and(|s| {
            let name = s.f_fstypename.iter().map(|c| *c as u8);
            name.take_while(|c| *c != 0).eq(*b"apfs")
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

/// An item that was just moved to the trash.
#[derive(Debug)]
pub(crate) struct Moved {
    folder: PathBuf,
    name: OsString,
    before: Option<Identity>,
    /// Known at once on macOS only.
    location: Option<PathBuf>,
}

/// What the record of a running clean keeps of a [`Moved`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Note {
    /// The folder it was in, with links resolved.
    #[serde(with = "crate::path_serde")]
    folder: PathBuf,
    /// What it looked like.
    before: Option<Identity>,
}

impl Moved {
    /// What moving `path` to the trash is about to do.
    pub(crate) fn expected(path: &Path) -> Option<Moved> {
        Some(Moved {
            folder: canonical_deep(path.parent()?),
            name: path.file_name()?.to_owned(),
            before: Identity::of(path).ok(),
            location: None,
        })
    }

    pub(crate) fn note(&self) -> Note {
        Note {
            folder: self.folder.clone(),
            before: self.before,
        }
    }

    /// Where it is now, if the system told.
    pub(crate) fn settled(&self) -> Option<Trashed> {
        let location = self.location.clone()?;
        // Without Full Disk Access the trash may not say; a move keeps the identity.
        let identity = Identity::of(&location).ok().or(self.before)?;
        Some(Trashed {
            location,
            folder: self.folder.clone(),
            identity,
        })
    }
}

/// Finds an item of a clean that was cut short. Long after, the trash can hold another item from
/// the same place, so only one that is certainly the same counts. The note is not trusted:
/// nothing outside the trash is opened.
pub(crate) fn find_again(
    path: &Path,
    note: &Note,
    trash: &TrashPlaces,
    listed: Option<&[Listed]>,
) -> Option<Trashed> {
    let (name, before) = (path.file_name()?, note.before?);
    let from = note.folder.join(name);
    let places: Vec<PathBuf> = match listed {
        Some(listed) => listed
            .iter()
            .filter(|item| same_original(&item.original, &from))
            .map(|item| item.location.clone())
            .collect(),
        // macOS keeps the name, unless the trash already holds it.
        None => trash.folders.iter().map(|f| f.join(name)).collect(),
    };
    places.into_iter().find_map(|location| {
        let identity = trash
            .contains(&location)
            .then(|| Identity::of(&location).ok())??;
        before.matches(&identity).then(|| Trashed {
            location,
            folder: note.folder.clone(),
            identity,
        })
    })
}

/// Moves a path to the system trash. A link is moved, never its target.
pub(crate) fn move_to_trash(path: &Path) -> Result<Moved, String> {
    let moved = Moved::expected(path).ok_or("not a file or folder")?;
    let location = system_trash(path, &moved.folder.join(&moved.name))?;
    Ok(Moved { location, ..moved })
}

/// Tests of this crate never reach the real trash.
#[cfg(test)]
fn system_trash(path: &Path, _real: &Path) -> Result<Option<PathBuf>, String> {
    fake_trash::take(path).map(Some)
}

/// A folder that stands in for the trash, one per test.
#[cfg(test)]
pub(crate) mod fake_trash {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    thread_local! {
        static FOLDER: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    }

    /// Without a folder, moving anything to the trash fails.
    pub(crate) fn set(folder: Option<PathBuf>) {
        FOLDER.set(folder);
    }

    /// Names a second item with the same name like macOS does: `a 2.txt`.
    pub(super) fn take(path: &Path) -> Result<PathBuf, String> {
        let folder = FOLDER.with_borrow(Clone::clone);
        let folder = folder.ok_or("no trash in tests")?;
        let mut to = folder.join(path.file_name().unwrap_or_default());
        for number in 2.. {
            if std::fs::symlink_metadata(&to).is_err() {
                break;
            }
            let mut name = path.file_stem().unwrap_or_default().to_os_string();
            name.push(format!(" {number}"));
            if let Some(extension) = path.extension() {
                name.push(".");
                name.push(extension);
            }
            to = folder.join(name);
        }
        std::fs::rename(path, &to).map_err(|e| e.to_string())?;
        Ok(to)
    }
}

/// NSFileManager does not need Finder automation permission (see DECISIONS.md).
#[cfg(all(target_os = "macos", not(test)))]
fn system_trash(path: &Path, real: &Path) -> Result<Option<PathBuf>, String> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let Some(text) = real.to_str() else {
        // Only old disks have such names. The crate knows how to pass them on.
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut context = trash::TrashContext::default();
        context.set_delete_method(DeleteMethod::NsFileManager);
        return context
            .delete(path)
            .map(|()| None)
            .map_err(|e| e.to_string());
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    let mut landed = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut landed))
        .map_err(|e| e.localizedDescription().to_string())?;
    Ok(landed
        .and_then(|url| url.to_file_path())
        .map(|path| crate::safety::normalise(&path)))
}

#[cfg(not(any(target_os = "macos", test)))]
fn system_trash(path: &Path, real: &Path) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "linux")]
    check_link(real)?;
    #[cfg(not(target_os = "linux"))]
    let _ = real;
    trash::delete(path)
        .map(|()| None)
        .map_err(|e| e.to_string())
}

/// Refuses a link that can only go to the trash of another disk. The `trash` crate copies there what
/// the link leads to, and with a folder it tries again forever.
#[cfg(all(target_os = "linux", not(test)))]
fn check_link(link: &Path) -> Result<(), String> {
    use rustix::fs::{Access, access};
    use std::os::unix::fs::MetadataExt;
    if !std::fs::symlink_metadata(link).is_ok_and(|m| m.is_symlink()) {
        return Ok(());
    }
    let places = TrashPlaces::detect();
    let home_trash = places.folders.first().and_then(|files| files.parent());
    let fits = home_trash
        .zip(places.uid.as_deref())
        .is_some_and(|(home, uid)| {
            link_stays_on_its_disk(
                link,
                &canonical_deep(home),
                uid,
                &crate::inspect::all_mount_points(),
                |p| std::fs::metadata(p).ok().map(|m| m.dev()),
                |p| access(p, Access::WRITE_OK | Access::EXEC_OK).is_ok(),
            )
        });
    if fits {
        Ok(())
    } else {
        Err("this link is on a disk without a trash of its own: delete it by hand".into())
    }
}

/// Whether the `trash` crate would move this link with a plain rename. It picks the trash by mount
/// point: the one in the home folder, or `.Trash/<uid>` or `.Trash-<uid>` at the top of another
/// disk, which it makes if it can.
#[cfg(any(target_os = "linux", all(unix, test)))]
fn link_stays_on_its_disk(
    link: &Path,
    home_trash: &Path,
    uid: &str,
    mounts: &[PathBuf],
    disk: impl Fn(&Path) -> Option<u64>,
    writable: impl Fn(&Path) -> bool,
) -> bool {
    let top_of = |path: &Path| {
        let above = mounts.iter().filter(|m| path.starts_with(m));
        above
            .max_by_key(|m| m.components().count())
            .map_or(Path::new("/"), PathBuf::as_path)
            .to_path_buf()
    };
    let top = top_of(link);
    let trash = if top == top_of(home_trash) {
        home_trash.to_path_buf()
    } else {
        use std::os::unix::fs::PermissionsExt;
        let shared = top.join(".Trash");
        let valid = std::fs::symlink_metadata(&shared)
            .is_ok_and(|m| m.is_dir() && m.permissions().mode() & 0o1000 != 0);
        let own = Some(shared.join(uid)).filter(|own| valid && own.is_dir());
        own.unwrap_or_else(|| top.join(format!(".Trash-{uid}")))
    };
    let here = link.parent().and_then(&disk);
    here.is_some()
        && ["files", "info"].iter().all(|folder| {
            let folder = trash.join(folder);
            let existing = folder.ancestors().find(|p| p.exists());
            existing.is_some_and(|p| disk(p) == here && writable(p))
        })
}

/// Finds where each moved item is now. `None` where that cannot be told for certain.
pub(crate) fn locate(moved: Vec<Option<Moved>>, started_at: i64) -> Vec<Option<Trashed>> {
    let unknown = moved.iter().flatten().any(|m| m.location.is_none());
    let listed = if unknown {
        listed_items().ok().flatten().unwrap_or_default()
    } else {
        Vec::new()
    };
    moved
        .into_iter()
        .map(|moved| {
            let mut moved = moved?;
            if moved.location.is_none() {
                moved.location = Some(find(&moved, &listed, started_at)?);
            }
            moved.settled()
        })
        .collect()
}

/// The newest trashed item that came from the same place, preferring one that is certainly
/// the same file.
fn find(moved: &Moved, listed: &[Listed], started_at: i64) -> Option<PathBuf> {
    let from = moved.folder.join(&moved.name);
    listed
        .iter()
        .filter(|item| same_original(&item.original, &from))
        .filter_map(|item| {
            let now = Identity::of(&item.location).ok()?;
            let same = moved.before.is_some_and(|b| b.matches(&now));
            // Dates in the trash have no fractions of a second.
            (same || item.deleted_at >= started_at - 1)
                .then_some(((same, item.deleted_at), &item.location))
        })
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, location)| location.clone())
}

/// One item as the system's own trash records describe it.
#[derive(Debug, Clone)]
pub(crate) struct Listed {
    pub location: PathBuf,
    pub original: PathBuf,
    pub deleted_at: i64,
}

/// Everything in the trash. `Ok(None)` where the system keeps no record an app can read
/// (macOS: only Finder knows).
#[cfg(target_os = "macos")]
pub(crate) fn listed_items() -> Result<Option<Vec<Listed>>, String> {
    Ok(None)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn listed_items() -> Result<Option<Vec<Listed>>, String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    Ok(Some(
        items
            .into_iter()
            .filter_map(|item| {
                Some(Listed {
                    location: location_of(&item)?,
                    original: item.original_path(),
                    deleted_at: item.time_deleted,
                })
            })
            .collect(),
    ))
}

/// Windows names an item by the path of its `$R...` file.
#[cfg(windows)]
fn location_of(item: &trash::TrashItem) -> Option<PathBuf> {
    Some(PathBuf::from(&item.id))
}

/// Linux names it by its `info/<name>.trashinfo`; the item is `files/<name>`.
#[cfg(not(any(windows, target_os = "macos")))]
fn location_of(item: &trash::TrashItem) -> Option<PathBuf> {
    let info = Path::new(&item.id);
    Some(
        info.parent()?
            .parent()?
            .join("files")
            .join(info.file_stem()?),
    )
}

/// Whether the trash's record of an item names this original path.
pub(crate) fn same_original(listed: &Path, path: &Path) -> bool {
    if cfg!(windows) {
        // Resolved Windows paths start with `\\?\`, which the shell leaves out.
        let plain = |p: &Path| {
            let text = p.to_string_lossy().to_lowercase().replace('/', r"\");
            let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
            match text.strip_prefix(r"unc\") {
                Some(share) => format!(r"\\{share}"),
                None => text.to_string(),
            }
        };
        plain(listed) == plain(path)
    } else {
        listed == path
    }
}

/// The folders that make up the user's trash. A location outside them is never read or moved.
#[derive(Debug, Clone)]
pub(crate) struct TrashPlaces {
    folders: Vec<PathBuf>,
    /// The user's number, which names their trash folder on other disks.
    uid: Option<String>,
}

impl TrashPlaces {
    /// The trash of the current user.
    pub(crate) fn detect() -> TrashPlaces {
        let home = crate::paths::home_dir().unwrap_or_default();
        TrashPlaces::new(crate::providers::trash_bin::locations(), &home)
    }

    /// The trash a guard knows about.
    pub(crate) fn of(guard: &SafetyGuard) -> TrashPlaces {
        TrashPlaces::new(guard.config().trash.clone(), &guard.config().home)
    }

    fn new(mut folders: Vec<PathBuf>, home: &Path) -> TrashPlaces {
        if cfg!(target_os = "macos") {
            // Files kept in iCloud Drive have a trash of their own.
            folders.push(home.join("Library/Mobile Documents/com~apple~CloudDocs/.Trash"));
        }
        #[cfg(unix)]
        let uid = {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(home).ok().map(|m| m.uid().to_string())
        };
        #[cfg(not(unix))]
        let uid = None;
        TrashPlaces { folders, uid }
    }

    /// Whether `location` is an item directly inside the user's trash. Looks at the path only,
    /// so that a made-up location (a network share, for example) is never even opened.
    pub(crate) fn contains(&self, location: &Path) -> bool {
        let plain = |c: Component<'_>| !matches!(c, Component::ParentDir | Component::CurDir);
        if !location.is_absolute() || !location.components().all(plain) {
            return false;
        }
        let (Some(folder), Some(_)) = (location.parent(), location.file_name()) else {
            return false;
        };
        if cfg!(windows) {
            return is_recycled(location);
        }
        if self.folders.iter().any(|f| f == folder) {
            return true;
        }
        let Some(uid) = &self.uid else {
            return false;
        };
        let names: Vec<_> = folder
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect();
        let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
        if cfg!(target_os = "macos") {
            matches!(names[..], ["/", "Volumes", _, ".Trashes", user] if user == uid)
        } else {
            match names[..] {
                [.., ".Trash", user, "files"] => user == uid,
                [.., own, "files"] => own.strip_prefix(".Trash-") == Some(uid.as_str()),
                _ => false,
            }
        }
    }

    /// Whether the item is still in the trash, as far as that can be told.
    pub(crate) fn holds(&self, item: &Trashed) -> bool {
        self.contains(&item.location)
            && match Identity::of(&item.location) {
                Ok(now) => item.identity.matches(&now),
                // Not allowed to look is not the same as gone.
                Err(e) => e.kind() == std::io::ErrorKind::PermissionDenied,
            }
    }
}

/// The trash that holds `path`, at any depth: one of `folders`, or, by its name, one of another
/// disk, of iCloud Drive or of another user. For what must not count as a file that stays, so it
/// asks less than [`TrashPlaces::contains`], which says what may be moved.
pub(crate) fn trash_around<'a>(path: &'a Path, folders: &[PathBuf]) -> Option<&'a Path> {
    path.ancestors().skip(1).find(|folder| {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        folders.iter().any(|f| f == folder)
            || [".Trash", ".Trashes"].contains(&&*name)
            || name.starts_with(".Trash-")
            || name.eq_ignore_ascii_case("$Recycle.Bin")
            // A home folder on Linux, for example in a backup.
            || folder.ends_with("Trash/files")
    })
}

/// `C:\$Recycle.Bin\<user>\$R...`, on a local drive.
fn is_recycled(location: &Path) -> bool {
    use std::path::Prefix;
    let mut parts = location.components();
    let local = matches!(
        parts.next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    );
    let names: Vec<_> = parts
        .filter(|c| matches!(c, Component::Normal(_)))
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    local
        && matches!(&names[..], [bin, user, item]
            if bin == "$recycle.bin" && user.starts_with("s-") && item.starts_with("$r"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_trash_is_known_wherever_it_is() {
        let folders = [PathBuf::from("/h/data/Trash/files")];
        let around = |p: &'static str| trash_around(Path::new(p), &folders);
        for (path, trash) in [
            (
                "/mnt/me/.local/share/Trash/files/a",
                "/mnt/me/.local/share/Trash/files",
            ),
            ("/h/data/Trash/files/a/b.mkv", "/h/data/Trash/files"),
            (
                "/media/usb/.Trash-1000/files/a.mkv",
                "/media/usb/.Trash-1000",
            ),
            ("/media/usb/.Trash/1000/files/a.mkv", "/media/usb/.Trash"),
            ("/Volumes/X/.Trashes/501/a.mkv", "/Volumes/X/.Trashes"),
            (
                "/h/Library/Mobile Documents/com~apple~CloudDocs/.Trash/a",
                "/h/Library/Mobile Documents/com~apple~CloudDocs/.Trash",
            ),
            ("/d/$RECYCLE.BIN/S-1-5/$Rabc.mkv", "/d/$RECYCLE.BIN"),
        ] {
            assert_eq!(around(path), Some(Path::new(trash)));
        }
        for path in ["/h/data/Trash", "/h/Trash/a", "/h/.Trashy/a", "/h/.Trash"] {
            assert_eq!(around(path), None, "{path}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_the_users_own_trash_counts() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_path_buf();
        let uid = {
            use std::os::unix::fs::MetadataExt;
            fs::metadata(&home).unwrap().uid()
        };
        let places = TrashPlaces::new(vec![home.join("bin")], &home);
        let yes = |p: &str| assert!(places.contains(Path::new(p)), "{p}");
        let no = |p: &str| assert!(!places.contains(Path::new(p)), "{p}");
        assert!(places.contains(&home.join("bin/x")));
        assert!(!places.contains(&home.join("bin/x/inside")));
        assert!(!places.contains(&home.join("bin")));
        assert!(!places.contains(&home.join("bin/../secret")));
        assert!(!places.contains(&home.join("Documents/x")));
        no("bin/x");
        no("/Volumes/Usb/.Trashes/0/x");
        if cfg!(target_os = "macos") {
            yes(&format!("/Volumes/Usb/.Trashes/{uid}/x"));
            no(&format!("/Volumes/Usb/deep/.Trashes/{uid}/x"));
        } else {
            yes(&format!("/media/usb/.Trash-{uid}/files/x"));
            yes(&format!("/media/usb/.Trash/{uid}/files/x"));
            no(&format!("/media/usb/.Trash-{uid}/info/x"));
            no("/media/usb/.Trash-0/files/x");
        }
    }

    #[cfg(windows)]
    #[test]
    fn only_local_recycle_bins_count() {
        for (path, inside) in [
            (r"C:\$Recycle.Bin\S-1-5-21-1\$RABC.txt", true),
            (r"\\?\D:\$RECYCLE.BIN\S-1-5-21-1\$RABC", true),
            (r"C:\$Recycle.Bin\S-1-5-21-1\$RABC\inside", false),
            (r"C:\$Recycle.Bin\S-1-5-21-1\$IABC.txt", false),
            (r"C:\Users\me\x", false),
            (r"\\evil\$Recycle.Bin\S-1\$RABC", false),
        ] {
            assert_eq!(is_recycled(Path::new(path)), inside, "{path}");
        }
    }

    fn identity(kind: NodeKind, mtime: i64, len: Option<u64>, inode: Option<u64>) -> Identity {
        Identity {
            fingerprint: Fingerprint {
                kind,
                mtime: Some(mtime),
                len,
            },
            inode,
        }
    }

    #[test]
    fn what_lands_in_the_trash_is_found_again() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for folder in ["one", "two", "bin"] {
            fs::create_dir(root.join(folder)).unwrap();
        }
        let files = ["one", "two"].map(|f| root.join(f).join("a.txt"));
        for file in &files {
            fs::write(file, "text").unwrap();
        }
        // Tests that name no trash fail instead of reaching the real one.
        assert!(move_to_trash(&files[0]).is_err() && files[0].exists());

        fake_trash::set(Some(root.join("bin")));
        let moved = files.each_ref().map(|f| Some(move_to_trash(f).unwrap()));
        fake_trash::set(None);
        // An entry that was skipped keeps the others in line.
        let [one, two] = moved;
        let found = locate(vec![one, None, two], 0);
        assert!(found[1].is_none());
        for (item, (folder, name)) in [&found[0], &found[2]]
            .into_iter()
            .zip([("one", "a.txt"), ("two", "a 2.txt")])
        {
            let item = item.as_ref().unwrap();
            assert_eq!(item.location, root.join("bin").join(name));
            assert_eq!(item.folder, canonical_deep(&root.join(folder)));
        }
    }

    #[test]
    fn items_are_recognised_by_number_or_by_size_and_date() {
        let file = identity(NodeKind::File, 5, Some(10), Some(1));
        assert!(file.matches(&identity(NodeKind::File, 5, Some(10), Some(2))));
        assert!(file.matches(&identity(NodeKind::File, 9, Some(10), Some(1))));
        assert!(!file.matches(&identity(NodeKind::File, 9, Some(10), Some(2))));
        assert!(!file.matches(&identity(NodeKind::Symlink, 5, Some(10), Some(1))));
        // Two folders made in the same second are not the same folder.
        let folder = identity(NodeKind::Dir, 5, None, Some(1));
        assert!(!folder.matches(&identity(NodeKind::Dir, 5, None, Some(2))));
        assert!(folder.matches(&identity(NodeKind::Dir, 5, None, None)));
    }

    #[test]
    fn only_the_same_number_is_certain() {
        let file = identity(NodeKind::File, 5, Some(10), Some(1));
        for unique in [true, false] {
            assert!(file.certainly_matches(&file, unique));
            // Everything but the number is the same.
            let twin = identity(NodeKind::File, 5, Some(10), Some(2));
            assert!(file.matches(&twin) && !file.certainly_matches(&twin, unique));
            // Without a number, all the rest must be the same.
            let unknown = identity(NodeKind::File, 5, Some(10), None);
            assert!(file.certainly_matches(&unknown, unique));
            let folder = |mtime| identity(NodeKind::Dir, mtime, None, None);
            assert!(!folder(5).certainly_matches(&folder(6), unique));
            // The number of a deleted file, given to another.
            let reused = identity(NodeKind::File, 9, Some(11), Some(1));
            assert_eq!(file.certainly_matches(&reused, unique), unique);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_only_goes_to_a_trash_on_its_own_disk() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("home/me/sub")).unwrap();
        fs::create_dir_all(root.join("usb/work")).unwrap();
        let mounts = ["/".into(), root.join("home"), root.join("usb")];
        let trash = root.join("home/me/.local/share/Trash");
        // `sub` is a disk of its own without a mount point, as on btrfs.
        let disk = |p: &Path| {
            let sub = p.starts_with(root.join("home/me/sub"));
            Some(if sub {
                3
            } else {
                u64::from(p.starts_with(root.join("usb")))
            })
        };
        let stays = |link: &str, locked: Option<&str>| {
            let writable = |p: &Path| locked.is_none_or(|l| p != root.join(l));
            link_stays_on_its_disk(&root.join(link), &trash, "7", &mounts, disk, writable)
        };
        assert!(stays("home/me/link", None));
        assert!(!stays("home/me/sub/link", None));
        // The crate makes `.Trash-7` if it may.
        assert!(stays("usb/work/link", None));
        assert!(!stays("usb/work/link", Some("usb")));
        fs::create_dir(root.join("usb/.Trash-7")).unwrap();
        assert!(stays("usb/work/link", Some("usb")));
        assert!(!stays("usb/work/link", Some("usb/.Trash-7")));
        // The shared one comes first, if it is safe to use.
        let shared = root.join("usb/.Trash");
        fs::create_dir_all(shared.join("7")).unwrap();
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(stays("usb/work/link", Some("usb/.Trash/7")));
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o1777)).unwrap();
        assert!(!stays("usb/work/link", Some("usb/.Trash/7")));
    }

    #[test]
    fn the_newest_item_from_the_same_place_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        for name in ["old", "new", "other"] {
            fs::write(at(name), name).unwrap();
        }
        let moved = Moved {
            folder: PathBuf::from("/home/me"),
            name: "a.txt".into(),
            before: None,
            location: None,
        };
        let listed = |name: &str, original: &str, deleted_at| Listed {
            location: at(name),
            original: original.into(),
            deleted_at,
        };
        let items = [
            listed("old", "/home/me/a.txt", 100),
            listed("new", "/home/me/a.txt", 200),
            listed("other", "/home/me/b.txt", 300),
        ];
        assert_eq!(find(&moved, &items, 200), Some(at("new")));
        // Something thrown away long before this clean is not what it moved.
        assert_eq!(find(&moved, &items[..1], 200), None);
        // Unless it is certainly the same file.
        let moved = Moved {
            before: Identity::of(&at("old")).ok(),
            ..moved
        };
        assert_eq!(find(&moved, &items[..1], 200), Some(at("old")));
    }
}
