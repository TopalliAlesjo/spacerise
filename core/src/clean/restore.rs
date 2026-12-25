//! Undoing a clean: puts what it moved to the trash back where it was.
//!
//! The clean log is an ordinary file that anything running as the user can edit, so it is
//! not trusted. A record can only bring back an item that is directly in the user's own
//! trash, still looks like the one that was thrown away, and came from the place it goes back
//! to, as far as the system can tell. The safety guard's protected places apply to where it
//! goes, and nothing that is already there is ever replaced.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::journal::{Journal, Record};
use super::trashed::{Identity, Listed, TrashPlaces, Trashed, listed_items, same_original};
use super::{EntryResult, Mode, Outcome};
use crate::safety::{SafetyGuard, canonical_deep, same_path};
use crate::{Error, Result};

/// Result of [`restore`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    /// Items put back.
    pub restored: usize,
    /// Items that were not, for any reason.
    pub failed: usize,
    /// Bytes put back.
    pub bytes: u64,
    /// One result per item. Items put back by an earlier undo are left out.
    pub results: Vec<RestoreResult>,
}

/// What happened to one item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    /// Where it was, and is again if it was restored.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub path: PathBuf,
    /// What happened.
    pub status: RestoreStatus,
    /// Why it was not restored.
    pub message: Option<String>,
}

/// What happened to one item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RestoreStatus {
    /// Back where it was.
    Restored,
    /// No longer in the trash.
    Missing,
    /// Something is at its original path, and stays there.
    Occupied,
    /// It could not or may not be put back. It is still in the trash.
    Failed,
}

/// Why an item was not put back.
pub(super) type Stop = (RestoreStatus, String);

fn missing() -> Stop {
    let message = "no longer in the trash".into();
    (RestoreStatus::Missing, message)
}

fn occupied() -> Stop {
    let message = "something else is there now".into();
    (RestoreStatus::Occupied, message)
}

fn failed(message: impl Into<String>) -> Stop {
    (RestoreStatus::Failed, message.into())
}

/// Puts back what the logged clean `id` moved to the trash, and notes it in the log. An error
/// means that nothing was touched.
pub fn restore(journal: &Journal, id: &str, guard: &SafetyGuard) -> Result<RestoreReport> {
    restore_from(&Trash::open(guard)?, journal, id, guard)
}

/// Like [`restore`], with a stand-in for the trash that the system keeps no record of.
#[cfg(all(test, unix))]
pub(super) fn restore_unlisted(
    journal: &Journal,
    id: &str,
    guard: &SafetyGuard,
) -> Result<RestoreReport> {
    let places = TrashPlaces::of(guard);
    let trash = Trash {
        places,
        listed: None,
    };
    restore_from(&trash, journal, id, guard)
}

/// The trash as seen by a restore or a purge.
pub(super) struct Trash {
    places: TrashPlaces,
    /// What the system knows about each item, where it keeps such a record.
    listed: Option<Vec<Listed>>,
}

impl Trash {
    pub(super) fn open(guard: &SafetyGuard) -> Result<Trash> {
        let listed = listed_items().map_err(|message| Error::Tool {
            tool: "trash".into(),
            message,
        })?;
        Ok(Trash {
            places: TrashPlaces::of(guard),
            listed,
        })
    }

    /// The logged clean with this id.
    pub(super) fn record(&self, journal: &Journal, id: &str) -> Result<Record> {
        journal
            .read_with(&self.places)?
            .into_iter()
            .find(|r| r.id() == id)
            .ok_or_else(|| Error::InvalidInput("this clean is not in the log".into()))
    }
}

fn restore_from(
    trash: &Trash,
    journal: &Journal,
    id: &str,
    guard: &SafetyGuard,
) -> Result<RestoreReport> {
    let record = trash.record(journal, id)?;
    let items: Vec<(usize, &EntryResult)> = record
        .report
        .results
        .iter()
        .enumerate()
        .filter(|(_, r)| r.outcome == Outcome::Trashed && !r.restored)
        .collect();
    if !items.iter().any(|(_, r)| r.trashed.is_some()) {
        return Err(Error::InvalidInput(nothing_to_restore(&record).into()));
    }
    let mut report = RestoreReport {
        restored: 0,
        failed: 0,
        bytes: 0,
        results: Vec::new(),
    };
    let mut done = Vec::new();
    for (index, item) in items {
        let Some(path) = &item.path else { continue };
        let (status, message) = match put_back(trash, path, item.trashed.as_ref(), guard) {
            Ok(()) => {
                done.push(index);
                report.restored += 1;
                report.bytes = report.bytes.saturating_add(item.size);
                (RestoreStatus::Restored, None)
            }
            Err((status, message)) => {
                report.failed += 1;
                (status, Some(message))
            }
        };
        report.results.push(RestoreResult {
            path: path.clone(),
            status,
            message,
        });
    }
    // The items are back already: a log failure must not hide the report. Without the note,
    // the next look finds them gone from the trash.
    if !done.is_empty() {
        let _ = journal.mark_restored(id, &done);
    }
    Ok(report)
}

/// Why a clean cannot be undone at all.
pub fn nothing_to_restore(record: &Record) -> &'static str {
    let results = &record.report.results;
    if record.report.mode == Mode::Permanent {
        "this clean deleted permanently, so it cannot be undone"
    } else if results.iter().any(|r| r.restored) {
        "everything in this clean was already put back"
    } else if results.iter().any(|r| r.trashed.is_some()) {
        "nothing from this clean is in the trash any more"
    } else if results.iter().any(|r| r.outcome == Outcome::Trashed) {
        "it is not known where this clean's items are in the trash: put them back by hand"
    } else {
        "this clean moved nothing to the trash"
    }
}

fn put_back(
    trash: &Trash,
    path: &Path,
    item: Option<&Trashed>,
    guard: &SafetyGuard,
) -> std::result::Result<(), Stop> {
    if let (Some(item), Some(name)) = (item, path.file_name()) {
        guard
            .check_destination(path, &item.folder.join(name))
            .map_err(|refusal| failed(refusal.to_string()))?;
    }
    let item = verify(trash, path, item)?;
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(forged());
    };
    // The folder as written must still be the one it was, not a link to somewhere else.
    if !same_path(&canonical_deep(parent), &item.folder) {
        return Err(moved_folder());
    }
    sys::put_back(&item.location, &item.folder, name)
}

fn forged() -> Stop {
    failed("the clean log does not match the trash")
}

/// Whether the item the log speaks of is in the user's trash, is still the same, and came from
/// `path`.
pub(super) fn verify<'a>(
    trash: &Trash,
    path: &Path,
    item: Option<&'a Trashed>,
) -> std::result::Result<&'a Trashed, Stop> {
    let Some(item) = item else {
        return Err(failed(
            "it is not known where it is in the trash: put it back by hand",
        ));
    };
    let Some(name) = path.file_name() else {
        return Err(forged());
    };
    let real = item.folder.join(name);
    if !trash.places.contains(&item.location) {
        return Err(forged());
    }
    match Identity::of(&item.location) {
        Ok(now) if item.identity.matches(&now) => {}
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            return Err(failed(format!("cannot read the trash: {e}")));
        }
        // Gone, or its name was given to something else.
        _ => return Err(missing()),
    }
    let came_from_there = match &trash.listed {
        Some(listed) => {
            let known = listed.iter().find(|l| l.location == item.location);
            known.is_some_and(|l| same_original(&l.original, &real))
        }
        None => name_fits(&item.location, name),
    };
    if !came_from_there {
        return Err(forged());
    }
    Ok(item)
}

fn moved_folder() -> Stop {
    failed("the folder it was in now leads somewhere else")
}

/// Whether an item in the trash can have had this name: the system adds a time before the
/// extension when the trash already holds the name. Only names in plain ASCII are compared,
/// since the system may spell accents in another way; no sensitive name has any.
fn name_fits(location: &Path, name: &OsStr) -> bool {
    let Some(now) = location.file_name() else {
        return false;
    };
    let Some(name) = name.to_str().filter(|name| name.is_ascii()) else {
        return true;
    };
    let now = now.to_string_lossy();
    // Where the extension begins is the system's choice (`a.tar.gz`).
    let ends = name.match_indices('.').map(|(dot, _)| dot);
    now == name
        || ends
            .chain([name.len()])
            .filter(|end| *end > 0)
            .any(|end| now.starts_with(&format!("{} ", &name[..end])))
}

#[cfg(unix)]
mod sys {
    use std::ffi::OsStr;
    use std::os::fd::OwnedFd;
    use std::path::{Component, Path};

    use rustix::fs::{CWD, Mode, OFlags, RenameFlags, mkdirat, open, openat, renameat_with};
    use rustix::io::Errno;

    use super::{Stop, failed, missing, moved_folder, occupied};

    /// On Linux a folder can be opened just to work below it, without the right to list it.
    #[cfg(target_os = "linux")]
    const FOLDER: OFlags = OFlags::PATH.union(OFlags::DIRECTORY).union(OFlags::CLOEXEC);
    #[cfg(not(target_os = "linux"))]
    const FOLDER: OFlags = OFlags::RDONLY
        .union(OFlags::DIRECTORY)
        .union(OFlags::CLOEXEC);

    /// Opens a folder one level at a time from the top, creating what is missing. No link is
    /// followed, so nobody can redirect it, not even while this runs.
    fn open_folder(folder: &Path) -> Result<OwnedFd, Stop> {
        let error = |e: Errno| match e {
            Errno::NOTDIR | Errno::LOOP | Errno::MLINK => moved_folder(),
            e => failed(format!(
                "cannot open {}: {}",
                folder.display(),
                std::io::Error::from(e)
            )),
        };
        let mut fd = open("/", FOLDER, Mode::empty()).map_err(error)?;
        for part in folder.components() {
            let Component::Normal(name) = part else {
                continue;
            };
            let flags = FOLDER | OFlags::NOFOLLOW;
            fd = match openat(&fd, name, flags, Mode::empty()) {
                Err(Errno::NOENT) => {
                    match mkdirat(&fd, name, Mode::from_raw_mode(0o777)) {
                        Ok(()) | Err(Errno::EXIST) => {}
                        Err(e) => return Err(error(e)),
                    }
                    openat(&fd, name, flags, Mode::empty())
                }
                other => other,
            }
            .map_err(error)?;
        }
        Ok(fd)
    }

    /// Moves the item with a rename that fails when the name is taken.
    pub(super) fn put_back(location: &Path, folder: &Path, name: &OsStr) -> Result<(), Stop> {
        let to = open_folder(folder)?;
        match renameat_with(CWD, location, &to, name, RenameFlags::NOREPLACE) {
            Ok(()) => {}
            Err(Errno::EXIST | Errno::NOTEMPTY) => return Err(occupied()),
            Err(Errno::NOENT) => return Err(missing()),
            Err(Errno::XDEV) => {
                return Err(failed(
                    "it is on another disk than the trash: put it back by hand",
                ));
            }
            // Some disks cannot promise not to replace anything.
            Err(Errno::NOTSUP | Errno::INVAL | Errno::NOSYS) => {
                return Err(failed("this disk cannot do it safely: put it back by hand"));
            }
            Err(e) => return Err(failed(std::io::Error::from(e).to_string())),
        }
        crate::providers::trash_bin::forget_info(location);
        Ok(())
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::OsStr;
    use std::path::Path;

    use super::{Stop, failed, occupied};

    /// The shell moves the item, because it also keeps the records of the recycle bin. It has
    /// no "fail if taken" move, so the name is checked right before.
    pub(super) fn put_back(location: &Path, folder: &Path, name: &OsStr) -> Result<(), Stop> {
        let target = folder.join(name);
        std::fs::create_dir_all(folder)
            .map_err(|e| failed(format!("cannot open {}: {e}", folder.display())))?;
        if std::fs::symlink_metadata(&target).is_ok() {
            return Err(occupied());
        }
        // The shell does not take the `\\?\` form.
        let text = folder.to_string_lossy();
        let parent = match text.strip_prefix(r"\\?\UNC\") {
            Some(share) => format!(r"\\{share}").into(),
            None => text.strip_prefix(r"\\?\").unwrap_or(&text).into(),
        };
        let item = trash::TrashItem {
            id: location.as_os_str().to_owned(),
            name: name.to_owned(),
            original_parent: parent,
            time_deleted: 0,
        };
        match trash::os_limited::restore_all([item]) {
            Err(trash::Error::RestoreCollision { .. }) => Err(occupied()),
            Err(e) => Err(failed(e.to_string())),
            // The shell can give up without saying so.
            Ok(()) if std::fs::symlink_metadata(&target).is_err() => {
                Err(failed("the system did not put it back"))
            }
            Ok(()) => Ok(()),
        }
    }
}

#[cfg(test)]
#[cfg(unix)]
pub(super) mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    use crate::apps::AppFolders;
    use crate::clean::{CleanOptions, CleanPlan, CleanReport, execute, items_for_paths};
    use crate::safety::{GuardConfig, Origin};
    use crate::scan::CancelToken;
    use std::fs;
    use std::os::unix::fs::symlink;

    /// A fake home with a fake trash next to it.
    pub(in crate::clean) struct World {
        _dir: tempfile::TempDir,
        pub root: PathBuf,
        pub home: PathBuf,
        guard: SafetyGuard,
        pub journal: Journal,
        pub trash: Trash,
    }

    impl World {
        pub fn new() -> World {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            let home = root.join("users/me");
            for d in ["users/me/Library", "users/other", "bin", "sys"] {
                fs::create_dir_all(root.join(d)).unwrap();
            }
            let guard = SafetyGuard::new(GuardConfig {
                home: home.clone(),
                system: vec![root.join("sys")],
                key_folders: vec![home.clone()],
                secrets: vec![home.join(".ssh")],
                app_data: vec![home.join("Library")],
                user_protected: vec![home.join("keep")],
                trash: vec![root.join("bin")],
                ..GuardConfig::default()
            });
            World {
                journal: Journal::at(root.join("data/clean-log.jsonl")),
                trash: Trash {
                    places: TrashPlaces::of(&guard),
                    listed: None,
                },
                guard,
                home,
                root,
                _dir: dir,
            }
        }

        pub fn write(&self, path: &str, text: &str) -> PathBuf {
            let path = self.home.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }

        /// Moves a path to the fake trash, as the system would.
        pub fn throw_away(&self, path: &Path) -> EntryResult {
            let folder = path.parent().unwrap().canonicalize().unwrap();
            let location = self.root.join("bin").join(path.file_name().unwrap());
            fs::rename(path, &location).unwrap();
            EntryResult {
                label: path.display().to_string(),
                path: Some(path.to_path_buf()),
                size: 10,
                rule_id: "user".into(),
                outcome: Outcome::Trashed,
                partly_freed: 0,
                trashed: Some(Trashed {
                    identity: Identity::of(&location).unwrap(),
                    location,
                    folder,
                }),
                restored: false,
            }
        }

        pub fn log(&self, results: Vec<EntryResult>) -> String {
            let report = CleanReport {
                id: None,
                mode: Mode::Trash,
                started_at: 0,
                duration_ms: 0,
                freed_bytes: 0,
                cleaned: results.len(),
                skipped: 0,
                failed: 0,
                results,
            };
            self.journal.append("test", &report).unwrap()
        }

        pub fn undo(&self, id: &str) -> Result<RestoreReport> {
            restore_from(&self.trash, &self.journal, id, &self.guard)
        }

        /// Undoes one item and returns its result.
        fn undo_one(&self, item: EntryResult) -> RestoreResult {
            let id = self.log(vec![item]);
            self.undo(&id).unwrap().results.remove(0)
        }

        pub fn record(&self, id: &str) -> Record {
            let records = self.journal.read_with(&self.trash.places).unwrap();
            records.into_iter().find(|r| r.id() == id).unwrap()
        }
    }

    fn text(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn files_folders_and_links_go_back_and_are_marked() {
        let w = World::new();
        let file = w.write("Desktop/perché.txt", "one");
        let inside = w.write("work/build/out/a.o", "two");
        let link = w.home.join("work/link");
        symlink("/nowhere", &link).unwrap();
        let folder = w.home.join("work/build");
        let id = w.log([&file, &folder, &link].map(|p| w.throw_away(p)).into());
        // The folder above is gone too: it is made again.
        fs::remove_dir(w.home.join("work")).unwrap();
        assert_eq!(w.record(&id).restorable, 3);

        let report = w.undo(&id).unwrap();
        assert_eq!((report.restored, report.failed, report.bytes), (3, 0, 30));
        assert_eq!((text(&file), text(&inside)), ("one".into(), "two".into()));
        assert_eq!(fs::read_link(&link).unwrap(), Path::new("/nowhere"));
        assert_eq!(fs::read_dir(w.root.join("bin")).unwrap().count(), 0);

        let record = w.record(&id);
        assert_eq!(record.restorable, 0);
        assert!(record.report.results.iter().all(|r| r.restored));
        let again = w.undo(&id).unwrap_err().to_string();
        assert!(again.contains("already put back"), "{again}");
        assert!(w.undo("0000000000000000").is_err());
    }

    #[test]
    fn a_partial_undo_can_be_finished_later() {
        let w = World::new();
        let paths = ["a", "b", "c"].map(|n| w.write(&format!("work/{n}"), n));
        let id = w.log(paths.iter().map(|p| w.throw_away(p)).collect());
        fs::write(&paths[1], "newer").unwrap();
        fs::remove_file(w.root.join("bin/c")).unwrap();

        let report = w.undo(&id).unwrap();
        let status: Vec<_> = report.results.iter().map(|r| r.status).collect();
        use RestoreStatus::{Missing, Occupied, Restored};
        assert_eq!(status, [Restored, Occupied, Missing]);
        assert_eq!((report.restored, report.failed), (1, 2));
        // Neither side of the conflict was touched.
        assert_eq!(text(&paths[1]), "newer");
        assert_eq!(text(&w.root.join("bin/b")), "b");

        let record = w.record(&id);
        assert_eq!(record.restorable, 1);
        assert!(record.report.results[0].restored && !record.report.results[1].restored);
        fs::remove_file(&paths[1]).unwrap();
        let report = w.undo(&id).unwrap();
        assert_eq!((report.restored, report.results.len()), (1, 2));
        assert_eq!(text(&paths[1]), "b");
    }

    #[test]
    fn nothing_at_the_destination_is_replaced() {
        let w = World::new();
        let folder = w.home.join("work/build");
        w.write("work/build/a", "old");
        let item = w.throw_away(&folder);
        // Even an empty folder or a dangling link is somebody's.
        fs::create_dir(&folder).unwrap();
        assert_eq!(w.undo_one(item.clone()).status, RestoreStatus::Occupied);
        fs::remove_dir(&folder).unwrap();
        symlink("/nowhere", &folder).unwrap();
        assert_eq!(w.undo_one(item).status, RestoreStatus::Occupied);
        assert!(fs::symlink_metadata(&folder).unwrap().is_symlink());
    }

    #[test]
    fn another_item_with_the_same_name_is_not_taken() {
        let w = World::new();
        let file = w.write("work/a.txt", "mine");
        let item = w.throw_away(&file);
        let location = item.trashed.as_ref().unwrap().location.clone();
        // Made first, so that it cannot get the same file number.
        fs::write(w.root.join("other"), "something else").unwrap();
        fs::rename(w.root.join("other"), &location).unwrap();
        assert_eq!(w.undo_one(item).status, RestoreStatus::Missing);
        assert!(!file.exists() && location.exists());
    }

    #[test]
    fn a_folder_that_became_a_link_is_not_followed() {
        let w = World::new();
        let file = w.write("work/deep/a.txt", "x");
        let item = w.throw_away(&file);
        fs::remove_dir_all(w.home.join("work")).unwrap();
        fs::create_dir_all(w.root.join("elsewhere/deep")).unwrap();
        symlink(w.root.join("elsewhere"), w.home.join("work")).unwrap();
        let result = w.undo_one(item.clone());
        assert_eq!(result.status, RestoreStatus::Failed);
        assert!(result.message.unwrap().contains("somewhere else"));
        // Not even when the link appears after the checks.
        let location = &item.trashed.as_ref().unwrap().location;
        let folder = &item.trashed.as_ref().unwrap().folder;
        let stop = sys::put_back(location, folder, "a.txt".as_ref()).unwrap_err();
        assert_eq!(stop.0, RestoreStatus::Failed);
        assert!(!w.root.join("elsewhere/deep/a.txt").exists());
        assert!(location.exists());
    }

    #[test]
    fn a_folder_that_was_always_a_link_works() {
        let w = World::new();
        fs::create_dir_all(w.root.join("disk/work")).unwrap();
        symlink(w.root.join("disk/work"), w.home.join("work")).unwrap();
        let file = w.write("work/a.txt", "x");
        let item = w.throw_away(&file);
        assert_eq!(w.undo_one(item).status, RestoreStatus::Restored);
        assert_eq!(text(&w.root.join("disk/work/a.txt")), "x");
    }

    /// Records edited by someone who wants Spacerise to move files for them.
    #[test]
    fn forged_records_move_nothing() {
        let w = World::new();
        let file = w.write("work/a.txt", "x");
        let honest = w.throw_away(&file);
        let location = honest.trashed.as_ref().unwrap().location.clone();
        let forge = |to: PathBuf| {
            // The name in the trash fits, so that only the destination is wrong.
            let from = w.root.join("bin").join(to.file_name().unwrap());
            fs::copy(&location, &from).unwrap();
            let mut item = honest.clone();
            item.trashed = Some(Trashed {
                folder: to.parent().unwrap().to_path_buf(),
                identity: Identity::of(&from).unwrap(),
                location: from,
            });
            item.path = Some(to);
            item
        };
        for to in [
            w.home.join(".ssh/authorized_keys"),
            w.home.join("Library/LaunchAgents/evil.plist"),
            w.home.join(".zshrc"),
            w.home.join("keep/a.txt"),
            w.home.join("work/../.ssh/config"),
            w.root.join("sys/tool"),
            w.root.join("users/other/a.txt"),
            PathBuf::from("relative/a.txt"),
        ] {
            let result = w.undo_one(forge(to.clone()));
            assert_eq!(result.status, RestoreStatus::Failed, "{result:?}");
            assert!(fs::symlink_metadata(&to).is_err(), "{}", to.display());
        }

        // The path shown and the folder used must be the same place.
        let mut item = honest.clone();
        item.trashed.as_mut().unwrap().folder = w.home.join(".ssh");
        assert_eq!(w.undo_one(item).status, RestoreStatus::Failed);
        let mut item = honest.clone();
        item.trashed.as_mut().unwrap().folder = w.home.join("other");
        assert_eq!(w.undo_one(item).status, RestoreStatus::Failed);

        // Only the trash is a source: this would move a file of the user's.
        let mine = w.write("diary.txt", "private");
        let mut item = honest.clone();
        item.path = Some(w.home.join("public/diary.txt"));
        item.trashed = Some(Trashed {
            location: mine.clone(),
            folder: w.home.join("public"),
            identity: Identity::of(&mine).unwrap(),
        });
        assert_eq!(w.undo_one(item).status, RestoreStatus::Failed);
        assert!(mine.exists());

        // An item of another name.
        let mut item = honest.clone();
        item.path = Some(w.home.join("work/b.txt"));
        assert_eq!(w.undo_one(item).status, RestoreStatus::Failed);
        assert!(location.exists());
        assert_eq!(w.undo_one(honest).status, RestoreStatus::Restored);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apps_and_whole_disk_scans_go_back_under_their_usual_name() {
        let w = World::new();
        let guard = SafetyGuard::new(GuardConfig {
            system: vec!["/Applications".into(), "/System".into()],
            apps: AppFolders {
                folders: vec!["/Applications".into()],
                whole_system: false,
            },
            ..w.guard.config().clone()
        });
        let check = |p: &Path| guard.check_destination(p, p);
        assert_eq!(check(Path::new("/Applications/No Such.app")), Ok(()));
        for refused in [
            "/Applications/tool",
            "/Applications/No Such.app/Contents/Helper.app",
            "/System/No Such.app",
        ] {
            assert!(check(Path::new(refused)).is_err(), "{refused}");
        }
        // The folder above no longer exists.
        let on_data =
            |p: PathBuf| Path::new("/System/Volumes/Data").join(p.strip_prefix("/").unwrap());
        assert_eq!(check(&on_data(w.home.join("gone/deep/a"))), Ok(()));
        assert!(check(&on_data(w.home.join(".ssh/a"))).is_err());
    }

    #[test]
    fn the_systems_own_record_must_agree() {
        let mut w = World::new();
        let file = w.write("work/a.txt", "x");
        let item = w.throw_away(&file);
        let listed = |original: PathBuf| Listed {
            location: item.trashed.as_ref().unwrap().location.clone(),
            original,
            deleted_at: 0,
        };
        w.trash.listed = Some(Vec::new());
        assert_eq!(w.undo_one(item.clone()).status, RestoreStatus::Failed);
        w.trash.listed = Some(vec![listed(w.home.join("work/z.txt"))]);
        assert_eq!(w.undo_one(item.clone()).status, RestoreStatus::Failed);
        w.trash.listed = Some(vec![listed(file.clone())]);
        assert_eq!(w.undo_one(item.clone()).status, RestoreStatus::Restored);
        assert!(file.exists());
    }

    #[test]
    fn names_given_by_the_trash_are_recognised() {
        use std::os::unix::ffi::OsStrExt;
        let odd = OsStr::from_bytes(b"caf\xe9.txt");
        assert!(name_fits(&Path::new("/t").join(odd), odd));
        let fits = |now: &str, name: &str| name_fits(&Path::new("/t").join(now), name.as_ref());
        assert!(fits("a.txt", "a.txt"));
        assert!(fits("a 10.20.30.txt", "a.txt"));
        assert!(fits("a.tar 10.20.30.gz", "a.tar.gz") && fits("a 10.20.30.tar.gz", "a.tar.gz"));
        assert!(fits(".zshrc 10.20.30", ".zshrc"));
        assert!(!fits("evil.txt", "a.txt"));
        assert!(!fits("ab.txt", "a.txt"));
        assert!(!fits(" x", ".zshrc"));
    }

    #[test]
    fn old_logs_load_and_old_versions_read_new_lines() {
        /// What version 0.4 reads.
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        #[allow(dead_code)]
        struct OldRecord {
            version: u32,
            source: String,
            mode: Mode,
            started_at: i64,
            cleaned: usize,
            results: Vec<OldResult>,
        }
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        #[allow(dead_code)]
        struct OldResult {
            label: String,
            path: Option<PathBuf>,
            outcome: Outcome,
        }

        let w = World::new();
        let old = r#"{"version":1,"source":"cli","mode":"trash","startedAt":5,"durationMs":1,"freedBytes":3,"cleaned":1,"skipped":0,"failed":0,"results":[{"label":"/x","path":"/x","size":3,"ruleId":"user","outcome":{"status":"trashed"}}]}"#;
        fs::create_dir_all(w.root.join("data")).unwrap();
        fs::write(w.journal.path(), format!("{old}\n")).unwrap();
        let file = w.write("work/a.txt", "x");
        let id = w.log(vec![w.throw_away(&file)]);
        w.undo(&id).unwrap();

        let records = w.journal.read_with(&w.trash.places).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!((records[1].restorable, records[1].id().len()), (0, 16));
        // The id of an old record stays the same.
        assert_eq!(w.record(records[1].id()).report.started_at, 5);
        let error = w.undo(records[1].id()).unwrap_err().to_string();
        assert!(error.contains("by hand"), "{error}");

        let log = text(w.journal.path());
        let read = log
            .lines()
            .filter_map(|l| serde_json::from_str::<OldRecord>(l).ok())
            .count();
        assert_eq!((log.lines().count(), read), (3, 2));
    }

    #[test]
    fn odd_lines_in_the_log_do_no_harm() {
        let w = World::new();
        let file = w.write("work/a.txt", "x");
        let id = w.log(vec![w.throw_away(&file)]);
        let good = text(w.journal.path());
        let mut log = Vec::new();
        log.extend(b"\xff\xfe not text\n[]\n{\"undo\":{\"id\":\"zz\",\"at\":0,\"items\":[99]}}\n");
        log.extend(format!("{{\"undo\":{{\"id\":\"{id}\",\"at\":0,\"items\":[7]}}}}\n").bytes());
        // An id is printed and typed, so it cannot be just anything.
        log.extend(good.replace(&id, "\\u001b[2Jx").bytes());
        log.extend(good.bytes());
        fs::write(w.journal.path(), log).unwrap();
        let records = w.journal.read_with(&w.trash.places).unwrap();
        assert_eq!(records.len(), 2);
        assert!(records.iter().all(|r| r.id().len() == 16));
        assert_eq!(w.undo(&id).unwrap().restored, 1);
    }

    #[test]
    fn permanent_cleans_cannot_be_undone() {
        let w = World::new();
        let file = w.write("work/a.txt", "x");
        let items = items_for_paths(&[file], &CancelToken::new());
        let plan = CleanPlan::build(items, Origin::User, &w.guard);
        let options = CleanOptions {
            mode: Mode::Permanent,
            confirm_permanent: true,
        };
        let mut report = execute(&plan, options, &w.guard, &CancelToken::new(), |_| {});
        assert_eq!(report.cleaned, 1);
        w.journal.log("test", &mut report).unwrap();
        assert_eq!(report.id, None);
        let records = w.journal.read_with(&w.trash.places).unwrap();
        let error = w.undo(records[0].id()).unwrap_err().to_string();
        assert!(error.contains("deleted permanently"), "{error}");
    }
}
