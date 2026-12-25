//! The record of a clean that is still going on.
//!
//! The clean log gets its line when a clean ends. If Spacerise is closed, crashes or the power goes
//! before that, what was already moved to the trash would be impossible to put back. So each clean
//! first writes to a file of its own next to the log, one line before and one after every item.
//! The file is deleted once the clean is in the log and the log is on the disk: one that is still there, and that no process
//! holds locked, belongs to a clean that was cut short, which [`super::journal`] adds to the
//! history.
//!
//! Like the log, these files can be edited by anything running as the user and are not trusted:
//! an undo makes the same checks for both.

use std::cell::LazyCell;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::trashed::{Listed, Moved, Note, TrashPlaces, find_again};
use super::{CleanReport, EntryResult, Mode, Outcome};
use crate::{Error, Result};

/// What an item says when the clean ended while it was being cleaned.
pub const INTERRUPTED: &str = "the clean was interrupted during this item";

const SUFFIX: &str = ".running.jsonl";
/// How often lines are forced onto the disk, in case the power goes. A crash of Spacerise alone
/// loses nothing.
const SYNC_EVERY: Duration = Duration::from_secs(1);
/// Lines can be lost, but never this many in a row.
const MAX_GAP: usize = 1_000;

/// First line of the file.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Start {
    version: u32,
    source: String,
    mode: Mode,
    started_at: i64,
}

/// One item: what will have happened if nothing more is written, then what did happen.
#[derive(Serialize, Deserialize)]
struct Step {
    index: usize,
    done: bool,
    result: EntryResult,
    /// How to find it in the trash, where the system does not tell at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    moved: Option<Note>,
}

/// The file of a clean in progress.
pub(super) struct Running {
    id: String,
    path: PathBuf,
    file: File,
    synced: Instant,
}

impl Running {
    /// Starts the file, and locks it for as long as this clean runs.
    pub(super) fn start(
        folder: &Path,
        id: String,
        source: &str,
        mode: Mode,
        started_at: i64,
    ) -> Result<Running> {
        std::fs::create_dir_all(folder).map_err(|e| Error::io(folder, e))?;
        let path = folder.join(format!("clean-{id}{SUFFIX}"));
        // Windows does not lock a file that is open only for appending.
        let file = OpenOptions::new()
            .create_new(true)
            .read(true)
            .append(true)
            .open(&path)
            .map_err(|e| Error::io(&path, e))?;
        // Without locks (some network disks) the clean only shows in the history too early.
        let _ = file.try_lock();
        let mut running = Running {
            id,
            path,
            file,
            synced: Instant::now(),
        };
        let start = Start {
            version: 1,
            source: source.to_string(),
            mode,
            started_at,
        };
        running
            .write(&start)
            .and_then(|()| running.file.sync_data())
            .map_err(|e| Error::io(&running.path, e))?;
        Ok(running)
    }

    pub(super) fn id(&self) -> &str {
        &self.id
    }

    fn write(&mut self, line: &impl Serialize) -> std::io::Result<()> {
        // Starting with a line end keeps a line that was cut short (full disk) to itself.
        let mut text = b"\n".to_vec();
        serde_json::to_writer(&mut text, line)?;
        text.push(b'\n');
        self.file.write_all(&text)
    }

    /// Notes one item. A failure does not stop the clean: the log at the end reports it.
    fn step(&mut self, step: &Step) {
        if self.write(step).is_ok() && self.synced.elapsed() >= SYNC_EVERY {
            let _ = self.file.sync_data();
            self.synced = Instant::now();
        }
    }

    /// Before an item is touched. `result` is what to say if this is the last line.
    pub(super) fn about_to(&mut self, index: usize, result: &EntryResult) {
        let moved = result.path.as_deref().and_then(Moved::expected);
        self.step(&Step {
            index,
            done: false,
            result: result.clone(),
            moved: moved.map(|m| m.note()),
        });
    }

    /// After an item.
    pub(super) fn done(&mut self, index: usize, result: &EntryResult, moved: Option<&Moved>) {
        self.step(&Step {
            index,
            done: true,
            result: result.clone(),
            moved: moved.map(Moved::note),
        });
    }

    /// Deletes the file: the clean is in the log now.
    pub(super) fn finish(self) {
        let path = self.path.clone();
        drop(self);
        let _ = std::fs::remove_file(path);
    }
}

impl Drop for Running {
    /// Closing the file is not enough: a program that is being started holds a copy of it for an
    /// instant, and the lock with it.
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

/// A clean that was cut short.
pub(super) struct Interrupted {
    pub(super) id: String,
    pub(super) version: u32,
    pub(super) source: String,
    pub(super) report: CleanReport,
}

/// The cleans in `folder` that were cut short. Damaged lines are skipped. `listed` gives what the
/// system knows about the trash, and is only asked when needed.
pub(super) fn interrupted(
    folder: &Path,
    trash: &TrashPlaces,
    listed: impl FnOnce() -> Option<Vec<Listed>>,
) -> Vec<Interrupted> {
    let listed = LazyCell::new(listed);
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let id = name
            .strip_prefix("clean-")
            .and_then(|n| n.strip_suffix(SUFFIX))
            .filter(|id| super::journal::is_id(id));
        if let Some(id) = id
            && let Some(clean) = read(&entry.path(), id, trash, &listed)
        {
            found.push(clean);
        }
    }
    found
}

fn read<F: FnOnce() -> Option<Vec<Listed>>>(
    path: &Path,
    id: &str,
    trash: &TrashPlaces,
    listed: &LazyCell<Option<Vec<Listed>>, F>,
) -> Option<Interrupted> {
    if !std::fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    if matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock)) {
        return None; // Still running.
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let mut lines = bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty());
    let start: Start = serde_json::from_slice(lines.next()?).ok()?;

    let mut steps: Vec<Option<Step>> = Vec::new();
    for step in lines.filter_map(|l| serde_json::from_slice::<Step>(l).ok()) {
        if step.index > steps.len() + MAX_GAP {
            continue;
        }
        if step.index >= steps.len() {
            steps.resize_with(step.index + 1, || None);
        }
        let index = step.index;
        steps[index] = Some(step);
    }
    if steps.is_empty() {
        return None; // Nothing was touched.
    }
    let unknown = || EntryResult {
        label: "?".into(),
        path: None,
        size: 0,
        rule_id: String::new(),
        outcome: Outcome::Failed {
            error: INTERRUPTED.into(),
        },
        partly_freed: 0,
        trashed: None,
        restored: false,
    };
    let results = steps
        .into_iter()
        .map(|step| {
            let Some(mut step) = step else {
                return unknown();
            };
            let may_be_there = start.mode == Mode::Trash
                && step.result.trashed.is_none()
                && (!step.done || step.result.outcome == Outcome::Trashed);
            if may_be_there
                && let (Some(path), Some(note)) = (&step.result.path, &step.moved)
                && let Some(trashed) = find_again(path, note, trash, listed.as_deref())
            {
                step.result.outcome = Outcome::Trashed;
                step.result.trashed = Some(trashed);
            }
            step.result
        })
        .collect();
    Some(Interrupted {
        id: id.to_string(),
        version: start.version,
        source: start.source,
        report: CleanReport::new(start.mode, start.started_at, 0, results),
    })
}

#[cfg(test)]
mod lock_tests {
    use super::*;

    #[test]
    fn the_record_of_a_running_clean_is_locked_on_every_system() {
        let dir = tempfile::tempdir().unwrap();
        let id = "0123456789abcdef".to_string();
        let running = Running::start(dir.path(), id, "app", Mode::Trash, 0).unwrap();
        let other = File::open(&running.path).unwrap();
        let locked = other.try_lock_shared();
        assert!(
            matches!(locked, Err(TryLockError::WouldBlock)),
            "{locked:?}"
        );
        drop(running);
        other.try_lock_shared().unwrap();
    }

    /// A program that starts at that moment holds a copy of every open file for an instant.
    #[cfg(unix)]
    #[test]
    fn the_lock_ends_with_the_clean_even_while_programs_start() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let stop = AtomicBool::new(false);
        let held = std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    while !stop.load(Ordering::Relaxed) {
                        let _ = std::process::Command::new("true").status();
                    }
                });
            }
            let held = (0..300)
                .filter(|i| {
                    let id = format!("{i:016x}");
                    let running = Running::start(dir.path(), id, "app", Mode::Trash, 0).unwrap();
                    let other = File::open(&running.path).unwrap();
                    drop(running);
                    other.try_lock_shared().is_err()
                })
                .count();
            stop.store(true, Ordering::Relaxed);
            held
        });
        assert_eq!(held, 0);
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use crate::clean::journal::{Journal, Record};
    use crate::clean::restore::restore_unlisted;
    use crate::clean::trashed::{Identity, fake_trash};
    use crate::clean::{CleanOptions, CleanPlan, execute_logged, items_for_paths};
    use crate::safety::{GuardConfig, Origin, SafetyGuard};
    use crate::scan::CancelToken;
    use std::fs;

    struct World {
        _dir: tempfile::TempDir,
        root: PathBuf,
        guard: SafetyGuard,
    }

    impl Drop for World {
        fn drop(&mut self) {
            fake_trash::set(None);
        }
    }

    impl World {
        fn new() -> World {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            for folder in ["home/work", "trash", "data"] {
                fs::create_dir_all(root.join(folder)).unwrap();
            }
            fake_trash::set(Some(root.join("trash")));
            let guard = SafetyGuard::new(GuardConfig {
                home: root.join("home"),
                secrets: vec![root.join("home/.ssh")],
                trash: vec![root.join("trash")],
                ..GuardConfig::default()
            });
            World {
                _dir: dir,
                root,
                guard,
            }
        }

        fn journal(&self) -> Journal {
            Journal::at(self.root.join("data/clean-log.jsonl"))
        }

        fn file(&self, name: &str) -> PathBuf {
            let path = self.root.join("home/work").join(name);
            fs::write(&path, name).unwrap();
            path
        }

        fn plan(&self, files: &[PathBuf]) -> CleanPlan {
            let items = items_for_paths(files, &CancelToken::new());
            CleanPlan::build(items, Origin::User, &self.guard)
        }

        fn records(&self) -> Vec<Record> {
            let places = TrashPlaces::of(&self.guard);
            self.journal().read_with(&places).unwrap()
        }

        /// Cleans, and stops the whole program (as far as the log can tell) before the entry
        /// with this number.
        fn clean_until(&self, plan: &CleanPlan, entry: usize) {
            let run = || {
                execute_logged(
                    plan,
                    TRASH,
                    &self.guard,
                    &CancelToken::new(),
                    Ok(self.journal()),
                    "app",
                    |p| {
                        if p.done == entry {
                            std::panic::resume_unwind(Box::new("power cut"));
                        }
                    },
                )
            };
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).is_err());
        }

        fn record_files(&self) -> Vec<PathBuf> {
            let read = fs::read_dir(self.root.join("data")).unwrap();
            let paths = read.flatten().map(|e| e.path());
            paths
                .filter(|p| p.to_string_lossy().ends_with(SUFFIX))
                .collect()
        }
    }

    const TRASH: CleanOptions = CleanOptions {
        mode: Mode::Trash,
        confirm_permanent: false,
    };

    #[test]
    fn a_clean_cut_short_is_in_the_history_and_can_be_undone() {
        let w = World::new();
        let files = ["a", "b", "c"].map(|n| w.file(n));
        w.clean_until(&w.plan(&files), 2);
        assert_eq!(files.iter().filter(|f| f.exists()).count(), 1);
        assert!(!w.journal().path().exists());

        let records = w.records();
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert!(record.unfinished);
        assert_eq!((record.source.as_str(), record.restorable), ("app", 2));
        assert_eq!(
            (record.report.cleaned, record.report.mode),
            (2, Mode::Trash)
        );
        assert!(record.report.freed_bytes > 0);

        let undone = restore_unlisted(&w.journal(), record.id(), &w.guard).unwrap();
        assert_eq!((undone.restored, undone.failed), (2, 0), "{undone:?}");
        assert!(files.iter().all(|f| f.exists()));
        let record = &w.records()[0];
        assert_eq!(record.restorable, 0);
        assert!(record.report.results.iter().all(|r| r.restored));
    }

    #[test]
    fn a_finished_clean_leaves_only_its_line_in_the_log() {
        let w = World::new();
        let plan = w.plan(&[w.file("a")]);
        let clean = |mode| {
            let options = CleanOptions { mode, ..TRASH };
            let journal = Ok(w.journal());
            let cancel = CancelToken::new();
            execute_logged(&plan, options, &w.guard, &cancel, journal, "cli", |_| {})
        };
        assert_eq!(clean(Mode::DryRun).0.cleaned, 0);
        assert!(w.records().is_empty() && w.record_files().is_empty());
        let (report, logged) = clean(Mode::Trash);
        assert!(logged.is_ok() && w.record_files().is_empty());
        let records = w.records();
        assert_eq!(records.len(), 1);
        assert_eq!(Some(records[0].id()), report.id.as_deref());
        assert!(!records[0].unfinished && records[0].restorable == 1);
    }

    #[test]
    fn a_clean_stopped_midway_is_finished_and_can_be_undone() {
        let w = World::new();
        let files = ["a", "b", "c"].map(|n| w.file(n));
        let (plan, cancel) = (w.plan(&files), CancelToken::new());
        let journal = Ok(w.journal());
        let (report, logged) =
            execute_logged(&plan, TRASH, &w.guard, &cancel, journal, "app", |p| {
                if p.done == 1 {
                    cancel.cancel();
                }
            });
        assert!(logged.is_ok());
        assert_eq!((report.cleaned, report.skipped, report.failed), (1, 2, 0));
        assert_eq!(files.iter().filter(|f| f.exists()).count(), 2);
        let records = w.records();
        assert_eq!((records.len(), records[0].restorable), (1, 1));
        assert!(!records[0].unfinished && w.record_files().is_empty());
        let undone = restore_unlisted(&w.journal(), records[0].id(), &w.guard).unwrap();
        assert_eq!((undone.restored, undone.failed), (1, 0));
        assert!(files.iter().all(|f| f.exists()));
    }

    #[test]
    fn a_clean_that_cannot_be_logged_keeps_its_record() {
        let w = World::new();
        let file = w.file("a");
        // Nothing can be appended to a folder.
        fs::create_dir(w.journal().path()).unwrap();
        let (plan, cancel) = (w.plan(std::slice::from_ref(&file)), CancelToken::new());
        let journal = Ok(w.journal());
        let (report, logged) =
            execute_logged(&plan, TRASH, &w.guard, &cancel, journal, "app", |_| {});
        assert!(logged.is_err() && report.cleaned == 1 && !file.exists());
        fs::remove_dir(w.journal().path()).unwrap();
        let records = w.records();
        assert_eq!((records.len(), records[0].restorable), (1, 1));
        assert!(records[0].unfinished);
        assert_eq!(Some(records[0].id()), report.id.as_deref());
        let undone = restore_unlisted(&w.journal(), records[0].id(), &w.guard).unwrap();
        assert_eq!((undone.restored, undone.failed), (1, 0));
        assert!(file.exists());
    }

    /// Until the log is on the disk, a power cut can still take the new line away.
    #[test]
    fn the_record_stays_until_the_log_is_on_the_disk() {
        let w = World::new();
        let journal = w.journal();
        for (first, works) in [(true, false), (false, true)] {
            let before = w.record_files().len();
            let running = journal.start("app", Mode::Trash, 5).unwrap();
            let mut report = CleanReport::new(Mode::Trash, 5, 0, Vec::new());
            let sync = |log: &Journal, is_new: bool| {
                assert_eq!(is_new, first);
                assert!(fs::metadata(log.path()).unwrap().len() > 0);
                assert_eq!(w.record_files().len(), before + 1);
                if works {
                    Ok(())
                } else {
                    Err(std::io::Error::other("no"))
                }
            };
            journal
                .finish_with(running, "app", &mut report, sync)
                .unwrap();
            assert_eq!(w.record_files().len(), before + usize::from(!works));
        }
    }

    #[test]
    fn a_clean_with_both_a_record_and_a_line_counts_once() {
        let w = World::new();
        let plan = w.plan(&[w.file("a")]);
        let journal = w.journal();
        let mut running = journal.start("app", Mode::Trash, 5).unwrap();
        let id = running.id().to_string();
        let cancel = CancelToken::new();
        let mut report = crate::clean::run(
            &plan,
            TRASH,
            &w.guard,
            &cancel,
            5,
            Some(&mut running),
            |_| {},
        );
        let failed = |_: &Journal, _| Err(std::io::Error::other("no"));
        journal
            .finish_with(running, "app", &mut report, failed)
            .unwrap();
        assert_eq!(w.record_files().len(), 1);
        let records = w.records();
        assert_eq!((records.len(), records[0].id()), (1, id.as_str()));
        assert!(!records[0].unfinished && records[0].restorable == 1);
        restore_unlisted(&journal, &id, &w.guard).unwrap();
        let records = w.records();
        assert_eq!((records.len(), records[0].restorable), (1, 0));
    }

    #[test]
    fn records_keep_paths_that_are_not_unicode() {
        use std::os::unix::ffi::OsStrExt;
        let w = World::new();
        let odd = Path::new(std::ffi::OsStr::from_bytes(b"/home/caf\xe9/a"));
        let result = EntryResult {
            label: "x".into(),
            path: Some(odd.to_path_buf()),
            size: 1,
            rule_id: "user".into(),
            outcome: Outcome::Trashed,
            partly_freed: 0,
            trashed: Some(crate::clean::Trashed {
                location: odd.to_path_buf(),
                folder: odd.to_path_buf(),
                identity: Identity::of(&w.root).unwrap(),
            }),
            restored: false,
        };
        let mut running = w.journal().start("app", Mode::Trash, 5).unwrap();
        running.about_to(0, &result);
        drop(running);
        let report = CleanReport::new(Mode::Trash, 9, 0, vec![result]);
        w.journal().append("cli", &report).unwrap();
        let records = w.records();
        assert_eq!(records.len(), 2);
        for record in &records {
            let result = &record.report.results[0];
            assert_eq!(result.path.as_deref(), Some(odd));
            let trashed = result.trashed.as_ref().unwrap();
            assert_eq!((&*trashed.location, &*trashed.folder), (odd, odd));
        }
    }

    /// macOS allows no such names.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_whose_name_is_not_unicode_can_be_undone() {
        use std::os::unix::ffi::OsStrExt;
        let w = World::new();
        let name = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
        let file = w.root.join("home/work").join(name);
        fs::write(&file, "x").unwrap();
        // Both what the record of a clean cut short and the log say.
        let other = w.file("other");
        w.clean_until(&w.plan(&[file.clone(), other]), 2);
        let id = w.records()[0].id().to_string();
        let undone = restore_unlisted(&w.journal(), &id, &w.guard).unwrap();
        assert!(file.exists(), "{undone:?}");
        let (plan, cancel) = (w.plan(std::slice::from_ref(&file)), CancelToken::new());
        let journal = Ok(w.journal());
        let (report, logged) =
            execute_logged(&plan, TRASH, &w.guard, &cancel, journal, "cli", |_| {});
        assert!(logged.is_ok() && !file.exists());
        let id = report.id.unwrap();
        assert_eq!(
            restore_unlisted(&w.journal(), &id, &w.guard)
                .unwrap()
                .restored,
            1
        );
        assert!(file.exists());
    }

    #[test]
    fn a_clean_that_is_still_running_is_not_shown() {
        let w = World::new();
        let journal = w.journal();
        let mut running = journal.start("app", Mode::Trash, 5).unwrap();
        let result = EntryResult {
            label: "x".into(),
            path: Some(w.file("x")),
            size: 1,
            rule_id: "user".into(),
            outcome: Outcome::Failed {
                error: INTERRUPTED.into(),
            },
            partly_freed: 0,
            trashed: None,
            restored: false,
        };
        running.about_to(0, &result);
        assert!(w.records().is_empty());
        drop(running);
        let records = w.records();
        assert_eq!(records.len(), 1);
        // It had not gone yet.
        assert_eq!(records[0].report.results[0].outcome, result.outcome);
        assert_eq!(records[0].restorable, 0);
    }

    /// The program ended after the item was moved and before that was written down.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_item_being_moved_is_found_again() {
        let w = World::new();
        let files = ["a", "b"].map(|n| w.file(n));
        w.clean_until(&w.plan(&files), 1);
        let file = &w.record_files()[0];
        let text = fs::read_to_string(file).unwrap();
        let done = text.rfind("{\"index\":0,\"done\":true").unwrap();
        // The last line is torn, too.
        fs::write(file, &text[..done + 40]).unwrap();
        let record = w.records().remove(0);
        assert_eq!((record.report.cleaned, record.restorable), (1, 1));
        let undone = restore_unlisted(&w.journal(), record.id(), &w.guard).unwrap();
        assert_eq!(undone.restored, 1);
        assert!(files.iter().all(|f| f.exists()));
    }

    /// The record is a plain file: it can neither bring back something that is not in the trash
    /// nor put it where the user would not.
    #[test]
    fn a_forged_record_moves_nothing() {
        let w = World::new();
        let secret = w.file("secret");
        let thrown = w.root.join("trash/config");
        fs::write(&thrown, "evil").unwrap();
        let shell = w.root.join("home/.ssh/config");
        fs::create_dir_all(shell.parent().unwrap()).unwrap();
        let step = |index: usize, path: &Path, location: Option<&Path>, now: &Path| {
            let identity = serde_json::to_value(Identity::of(now).unwrap()).unwrap();
            let folder = path.parent().unwrap();
            let mut result = serde_json::json!({
                "label": "x", "path": path, "size": 1, "ruleId": "user",
                "outcome": {"status": "trashed"}
            });
            if let Some(location) = location {
                result["trashed"] = serde_json::json!({
                    "location": location, "folder": folder, "identity": identity
                });
            }
            let moved = serde_json::json!({"folder": folder, "before": identity});
            let step = serde_json::json!({
                "index": index, "done": true, "result": result, "moved": moved
            });
            format!("{step}\n")
        };
        let start = r#"{"version":1,"source":"app","mode":"trash","startedAt":5}"#;
        let public = w.root.join("home/public/secret");
        let text = format!(
            "{start}\n{}{}{}{}",
            step(0, &public, Some(&secret), &secret),
            step(1, &public, None, &secret),
            step(2, &shell, None, &thrown),
            // Must not make room for that many results.
            step(usize::MAX - 1, &shell, None, &thrown),
        );
        let id = "0123456789abcdef";
        let file = w.root.join(format!("data/clean-{id}{SUFFIX}"));
        fs::write(&file, &text).unwrap();
        fs::write(w.root.join("data/clean-..x.running.jsonl"), &text).unwrap();
        let records = w.records();
        assert_eq!((records.len(), records[0].report.results.len()), (1, 3));
        if let Ok(undone) = restore_unlisted(&w.journal(), id, &w.guard) {
            assert_eq!(undone.restored, 0, "{undone:?}");
        }
        assert!(secret.exists() && thrown.exists());
        assert!(!public.exists() && !shell.exists());
    }

    #[test]
    fn a_record_shows_among_the_cleans_of_its_time() {
        let w = World::new();
        let log = |at: i64| {
            let report = CleanReport::new(Mode::Trash, at, 0, Vec::new());
            w.journal().append("cli", &report).unwrap()
        };
        let (old, new) = (log(5), log(50));
        w.clean_until(&w.plan(&[w.file("a"), w.file("b")]), 1);
        let file = &w.record_files()[0];
        let text = fs::read_to_string(file).unwrap();
        let start = text.find("\"startedAt\":").unwrap();
        let end = start + text[start..].find('}').unwrap();
        fs::write(
            file,
            format!("{}\"startedAt\":20{}", &text[..start], &text[end..]),
        )
        .unwrap();
        let ids: Vec<String> = w.records().iter().map(|r| r.id().to_string()).collect();
        assert_eq!((ids.len(), &ids[0], &ids[2]), (3, &new, &old));
    }

    #[test]
    fn a_line_cut_short_does_not_take_the_next_one_with_it() {
        let w = World::new();
        fs::write(w.journal().path(), "{\"version\":1,\"source\":\"cli\",\"mo").unwrap();
        let report = CleanReport::new(Mode::Trash, 5, 0, Vec::new());
        let ids = [0, 1].map(|_| w.journal().append("cli", &report).unwrap());
        let read: Vec<String> = w.records().iter().map(|r| r.id().to_string()).collect();
        assert_eq!(read, [ids[1].clone(), ids[0].clone()]);
        let text = fs::read_to_string(w.journal().path()).unwrap();
        assert_eq!(text.lines().count(), 3, "no empty lines: {text}");
    }
}
