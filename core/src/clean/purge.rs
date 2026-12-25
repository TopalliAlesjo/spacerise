//! Freeing the space of a clean at once: deletes for good what it moved to the trash, and
//! nothing else that is in there.
//!
//! The clean log is not trusted here either (see [`super::restore`]): an item only goes when it
//! is in the user's own trash, is still the one that was thrown away, and came from the place
//! the log says. DLLs and drivers stay, as they do when the whole trash is emptied.

use std::path::PathBuf;

use serde::Serialize;

use super::Outcome;
use super::journal::Journal;
use super::restore::{RestoreStatus, Trash, nothing_to_restore, verify};
use super::trashed::{Identity, Trashed, has_unique_numbers};
use crate::providers::trash_bin;
use crate::safety::SafetyGuard;
use crate::{Error, Result};

/// Result of [`purge`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurgeReport {
    /// Items deleted for good.
    pub deleted: usize,
    /// Their bytes.
    pub bytes: u64,
    /// Items that are still in the trash, if only in part.
    pub problems: Vec<PurgeProblem>,
}

/// An item that was not deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurgeProblem {
    /// Where it was before the clean.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub path: PathBuf,
    /// Why it stays.
    pub message: String,
}

/// Deletes for good what the logged clean `id` moved to the trash. This cannot be undone: ask the
/// user first. An error means that nothing was touched.
pub fn purge(journal: &Journal, id: &str, guard: &SafetyGuard) -> Result<PurgeReport> {
    purge_from(&Trash::open(guard)?, journal, id)
}

fn is_certain(item: &Trashed) -> bool {
    let unique = has_unique_numbers(&item.location);
    Identity::of(&item.location).is_ok_and(|now| item.identity.certainly_matches(&now, unique))
}

fn purge_from(trash: &Trash, journal: &Journal, id: &str) -> Result<PurgeReport> {
    let record = trash.record(journal, id)?;
    if record.restorable == 0 {
        return Err(Error::InvalidInput(nothing_to_restore(&record).into()));
    }
    let mut report = PurgeReport::default();
    for item in &record.report.results {
        if item.outcome != Outcome::Trashed || item.restored {
            continue;
        }
        let Some(path) = &item.path else { continue };
        if item.trashed.is_none() {
            report.problems.push(PurgeProblem {
                path: path.clone(),
                message: "it is not known where it is in the trash: empty the trash by hand".into(),
            });
            continue;
        }
        let result = match verify(trash, path, item.trashed.as_ref()) {
            Ok(trashed) if !is_certain(trashed) => {
                Err("it changed in the trash, or is another item: empty the trash by hand".into())
            }
            Ok(trashed) => {
                trash_bin::remove_item(&trashed.location, path, trashed.identity.fingerprint)
            }
            // The user emptied the trash or took it out: nothing is left to do.
            Err((RestoreStatus::Missing, _)) => continue,
            Err((_, message)) => Err(message),
        };
        match result {
            Ok(()) => {
                report.deleted += 1;
                report.bytes = report.bytes.saturating_add(item.size);
            }
            Err(message) => report.problems.push(PurgeProblem {
                path: path.clone(),
                message,
            }),
        }
    }
    Ok(report)
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::super::restore::tests::World;
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    impl World {
        fn purge(&self, id: &str) -> Result<PurgeReport> {
            purge_from(&self.trash, &self.journal, id)
        }

        fn in_trash(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(self.root.join("bin"))
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    #[test]
    fn only_the_items_of_the_clean_go() {
        let w = World::new();
        fs::write(w.root.join("bin/mine.txt"), "thrown away by hand").unwrap();
        let target = w.write("work/target.txt", "stays");
        let file = w.write("work/a.txt", "one");
        w.write("work/build/out/a.o", "two");
        let folder = w.home.join("work/build");
        let link = w.home.join("work/link");
        symlink(&target, &link).unwrap();
        let other = w.write("work/other.txt", "another clean");
        let id = w.log([&file, &folder, &link].map(|p| w.throw_away(p)).into());
        w.log(vec![w.throw_away(&other)]);

        let report = w.purge(&id).unwrap();
        assert_eq!((report.deleted, report.bytes), (3, 30));
        assert!(report.problems.is_empty());
        assert_eq!(w.in_trash(), ["mine.txt", "other.txt"]);
        assert!(target.exists());
        // Nothing is left to put back, or to delete.
        assert_eq!(w.record(&id).restorable, 0);
        assert!(w.purge(&id).is_err());
        assert_eq!(w.undo(&id).unwrap().restored, 0);
    }

    #[test]
    fn libraries_stay_whole() {
        let w = World::new();
        w.write("game/data.bin", "one");
        w.write("game/bin/codec.dll", "two");
        let id = w.log(vec![w.throw_away(&w.home.join("game"))]);
        let report = w.purge(&id).unwrap();
        assert_eq!((report.deleted, report.problems.len()), (0, 1));
        assert!(w.root.join("bin/game/data.bin").exists());
        assert!(w.root.join("bin/game/bin/codec.dll").exists());
    }

    #[test]
    fn a_changed_log_or_trash_deletes_nothing_else() {
        let w = World::new();
        // The place in the log is outside the trash.
        let precious = w.write("precious.txt", "keep");
        let mut forged = w.throw_away(&w.write("a.txt", "x"));
        forged.trashed.as_mut().unwrap().location = precious.clone();
        // It names another item of the trash.
        fs::write(w.root.join("bin/mine.txt"), "x").unwrap();
        let mut renamed = w.throw_away(&w.write("b.txt", "x"));
        let trashed = renamed.trashed.as_mut().unwrap();
        trashed.location = w.root.join("bin/mine.txt");
        trashed.identity = crate::clean::trashed::Identity::of(&trashed.location).unwrap();
        // Its name in the trash was given to another file.
        let reused = w.throw_away(&w.write("c.txt", "x"));
        fs::remove_file(w.root.join("bin/c.txt")).unwrap();
        fs::write(w.root.join("bin/c.txt"), "something else").unwrap();
        let good = w.throw_away(&w.write("d.txt", "x"));

        let id = w.log(vec![forged, renamed, reused, good]);
        let report = w.purge(&id).unwrap();
        assert_eq!(report.deleted, 1);
        // The reused name counts as gone, or as doubtful where the file number was reused too.
        assert!(matches!(report.problems.len(), 2 | 3), "{report:?}");
        assert!(precious.exists());
        assert_eq!(w.in_trash(), ["a.txt", "b.txt", "c.txt", "mine.txt"]);
    }

    #[test]
    fn a_reused_file_number_proves_nothing() {
        let w = World::new();
        let id = w.log(vec![w.throw_away(&w.write("a.txt", "x"))]);
        // Written in place: the number stays, as when the system gives it to a new file.
        fs::write(w.root.join("bin/a.txt"), "something else").unwrap();
        let report = w.purge(&id).unwrap();
        let reused = usize::from(!has_unique_numbers(&w.root.join("bin/a.txt")));
        assert_eq!(
            (report.deleted, report.problems.len()),
            (1 - reused, reused)
        );
        assert_eq!(w.in_trash().len(), reused);
    }

    #[test]
    fn a_look_alike_is_left_alone() {
        let w = World::new();
        let id = w.log(vec![w.throw_away(&w.write("a.txt", "mine"))]);
        let location = w.root.join("bin/a.txt");
        let date = fs::metadata(&location).unwrap().modified().unwrap();
        // Made first, so that it cannot get the same file number.
        let other = w.root.join("other");
        fs::write(&other, "else").unwrap();
        let file = fs::File::options().write(true).open(&other).unwrap();
        file.set_modified(date).unwrap();
        fs::rename(&other, &location).unwrap();
        let report = w.purge(&id).unwrap();
        assert_eq!((report.deleted, report.problems.len()), (0, 1));
        assert_eq!(fs::read_to_string(&location).unwrap(), "else");
    }

    #[test]
    fn a_library_with_another_name_in_the_trash_stays() {
        let w = World::new();
        let mut item = w.throw_away(&w.write("codec.dll", "x"));
        let trashed = item.trashed.as_mut().unwrap();
        let renamed = w.root.join("bin/codec 2");
        fs::rename(&trashed.location, &renamed).unwrap();
        trashed.location = renamed.clone();
        let id = w.log(vec![item]);
        let report = w.purge(&id).unwrap();
        assert_eq!((report.deleted, report.problems.len()), (0, 1));
        assert!(report.problems[0].message.contains("DLL"), "{report:?}");
        assert!(renamed.exists());
    }

    #[test]
    fn items_put_back_are_left_alone() {
        let w = World::new();
        let file = w.write("a.txt", "one");
        let id = w.log(vec![w.throw_away(&file)]);
        w.undo(&id).unwrap();
        assert!(w.purge(&id).is_err());
        assert!(file.exists());
    }
}
