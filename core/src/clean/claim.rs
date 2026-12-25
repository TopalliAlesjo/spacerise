//! What a search said about an item, checked again before the item is cleaned.
//!
//! The guard compares an item with how it looked at the preview. That says nothing about the time
//! between the search and the preview, nor about other files: a copy may only go while another one
//! stays, and an empty folder only while it is empty. A claim that no longer holds is a hard
//! refusal. "Force" does not change it: another search does.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::finders::duplicates::{DuplicateFile, Seen, same_content};
use crate::finders::empty::is_still_empty;
use crate::safety::Refusal;
use crate::scan::CancelToken;

/// Why a claim no longer holds. The UI translates them by exact match.
mod reasons {
    pub const CHANGED: &str = "changed since the search";
    pub const NONE_KEPT: &str = "no copy would stay: the others are selected too, or in the trash";
    pub const NO_COPY: &str = "no other copy is left as the search found it, so this one stays";
    pub const UNREADABLE: &str = "could not be compared with the copy that stays";
    pub const NOT_EMPTY: &str = "no longer an empty folder";
}

#[derive(Debug, Clone)]
pub(super) enum Claim {
    /// The same content is in other files.
    Copy {
        seen: Seen,
        /// The copies that are not selected for this clean, nor in the trash.
        kept: Arc<[DuplicateFile]>,
    },
    /// A folder with nothing in it, except other empty folders.
    EmptyFolder,
}

fn refuse(reason: &'static str) -> Refusal {
    Refusal::Search { reason }
}

/// Whether a copy is still there, as the search saw it, and is not `path` under another name.
fn stays(copy: &DuplicateFile, path: &Path) -> bool {
    Seen::of(&copy.path) == Some(copy.seen)
        && same_file::is_same_file(&copy.path, path).is_ok_and(|same| !same)
}

impl Claim {
    /// Whether the claim holds, by names, sizes and dates. Quick: for the preview.
    pub(super) fn check(&self, path: &Path) -> Result<(), Refusal> {
        if std::fs::symlink_metadata(path).is_err() {
            return Err(Refusal::Missing);
        }
        match self {
            Claim::Copy { seen, kept } => {
                if Seen::of(path) != Some(*seen) {
                    return Err(refuse(reasons::CHANGED));
                }
                if kept.is_empty() {
                    return Err(refuse(reasons::NONE_KEPT));
                }
                if !kept.iter().any(|copy| stays(copy, path)) {
                    return Err(refuse(reasons::NO_COPY));
                }
                Ok(())
            }
            Claim::EmptyFolder if is_still_empty(path) => Ok(()),
            Claim::EmptyFolder => Err(refuse(reasons::NOT_EMPTY)),
        }
    }

    /// Whether the claim holds right before the item goes. Copies are compared byte by byte:
    /// a program can change a file and leave its size and date as they were.
    pub(super) fn confirm(&self, path: &Path, cancel: &CancelToken) -> Result<(), String> {
        self.check(path).map_err(|r| r.to_string())?;
        let Claim::Copy { seen, kept } = self else {
            return Ok(());
        };
        let mut reason = reasons::NO_COPY;
        for copy in kept.iter().filter(|copy| stays(copy, path)) {
            let same = same_content(path, &copy.path, cancel);
            if cancel.is_cancelled() {
                return Err("cancelled".into());
            }
            match same {
                // Reading takes time: neither may have changed meanwhile.
                Ok(true) if Seen::of(path) != Some(*seen) => {
                    return Err(refuse(reasons::CHANGED).to_string());
                }
                Ok(true) if stays(copy, path) => return Ok(()),
                Ok(_) => {}
                Err(_) => reason = reasons::UNREADABLE,
            }
        }
        Err(refuse(reason).to_string())
    }
}

/// Every selected path with what a search knows about it. `None` when the search did not find
/// one of them: these are not the results the user was looking at.
pub(super) fn find_all<T>(
    selected: &[PathBuf],
    known: impl IntoIterator<Item = (PathBuf, T)>,
) -> Option<Vec<(PathBuf, T)>> {
    let mut wanted: std::collections::HashSet<&PathBuf> = selected.iter().collect();
    let found = known
        .into_iter()
        .filter(|(path, _)| wanted.remove(path))
        .collect();
    wanted.is_empty().then_some(found)
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::clean::trashed::fake_trash;
    use crate::clean::{CleanOptions, CleanPlan, Mode, Outcome, execute};
    use crate::finders::duplicates::{DuplicateGroup, DuplicateOptions, find_duplicates};
    use crate::finders::empty::EmptyFolder;
    use crate::finders::{find_large, find_old};
    use crate::safety::{GuardConfig, SafetyGuard};
    use crate::scan::{ScanOptions, scan};

    const CONTENT: &[u8] = b"the only holiday video";
    const OTHER: &[u8] = b"something else, longer";

    struct World {
        _dir: tempfile::TempDir,
        root: PathBuf,
        guard: SafetyGuard,
        mode: Mode,
    }

    impl World {
        /// A fake home folder with these files, all with the same content.
        fn new(mode: Mode, copies: &[&str]) -> World {
            let dir = tempfile::tempdir().unwrap();
            let root = if cfg!(unix) {
                dir.path().canonicalize().unwrap()
            } else {
                dir.path().to_path_buf()
            };
            fs::create_dir_all(root.join("home/trash")).unwrap();
            fake_trash::set(Some(root.join("home/trash")));
            let guard = SafetyGuard::new(GuardConfig {
                home: root.join("home"),
                trash: vec![root.join("home/trash")],
                ..GuardConfig::default()
            });
            let w = World {
                _dir: dir,
                root,
                guard,
                mode,
            };
            for name in copies {
                w.write(name, CONTENT);
            }
            w
        }

        fn at(&self, name: &str) -> PathBuf {
            self.root.join("home").join(name)
        }

        fn write(&self, name: &str, content: &[u8]) {
            fs::create_dir_all(self.at(name).parent().unwrap()).unwrap();
            fs::write(self.at(name), content).unwrap();
        }

        /// Changes the content, but neither the size nor the date.
        fn rewrite_quietly(&self, name: &str) {
            assert_eq!(CONTENT.len(), OTHER.len());
            let date = fs::metadata(self.at(name)).unwrap().modified().unwrap();
            self.write(name, OTHER);
            self.set_date(name, date);
        }

        fn set_date(&self, name: &str, date: SystemTime) {
            let file = File::options().write(true).open(self.at(name)).unwrap();
            file.set_modified(date).unwrap();
        }

        fn search(&self) -> Vec<DuplicateGroup> {
            let options = DuplicateOptions {
                root: self.root.join("home"),
                min_size: 1,
            };
            let report = find_duplicates(&options, &CancelToken::new(), |_| {}).unwrap();
            report.groups
        }

        fn plan(&self, groups: &[DuplicateGroup], selected: &[&str]) -> CleanPlan {
            let selected: Vec<PathBuf> = selected.iter().map(|n| self.at(n)).collect();
            CleanPlan::for_duplicates(groups, &selected, &self.guard).unwrap()
        }

        /// Outcomes by path, in order.
        fn clean(&self, plan: &CleanPlan) -> Vec<Outcome> {
            let options = CleanOptions {
                mode: self.mode,
                confirm_permanent: true,
            };
            let report = execute(plan, options, &self.guard, &CancelToken::new(), |_| {});
            let mut results = report.results;
            results.sort_by(|a, b| a.path.cmp(&b.path));
            results.into_iter().map(|r| r.outcome).collect()
        }

        /// Everything is refused for this reason, and Force does not help.
        fn assert_refused(&self, mut plan: CleanPlan, reason: &str) {
            assert!(plan.is_empty(), "{:?}", plan.entries());
            assert_eq!(plan.force(&self.guard), 0);
            assert!(plan.is_empty() && !plan.refused().is_empty());
            for refused in plan.refused() {
                assert_eq!(refused.message, reason);
                assert!(!refused.overridable);
            }
        }
    }

    fn skipped(reason: &str) -> Outcome {
        Outcome::Skipped {
            reason: reason.into(),
        }
    }

    fn in_both_modes(test: impl Fn(Mode)) {
        test(Mode::Permanent);
        test(Mode::Trash);
    }

    #[test]
    fn a_copy_goes_while_another_stays() {
        in_both_modes(|mode| {
            let w = World::new(mode, &["a", "b"]);
            let plan = w.plan(&w.search(), &["b"]);
            assert!(w.clean(&plan)[0].freed());
            assert!(w.at("a").exists() && !w.at("b").exists());
        });
    }

    #[test]
    fn the_last_copy_stays_when_the_other_went_before_the_preview() {
        let w = World::new(Mode::Permanent, &["a", "b"]);
        let groups = w.search();
        fs::remove_file(w.at("a")).unwrap();
        w.assert_refused(w.plan(&groups, &["b"]), reasons::NO_COPY);
    }

    #[test]
    fn a_rewritten_copy_does_not_count_as_one_that_stays() {
        let w = World::new(Mode::Permanent, &["a", "b"]);
        let date = fs::metadata(w.at("a")).unwrap().modified().unwrap();
        let groups = w.search();
        w.write("a", OTHER);
        // Changed again within the same second.
        w.set_date("a", date + Duration::from_micros(1));
        w.assert_refused(w.plan(&groups, &["b"]), reasons::NO_COPY);
    }

    #[test]
    fn the_last_copy_stays_when_the_other_goes_after_the_preview() {
        in_both_modes(|mode| {
            let w = World::new(mode, &["a", "b"]);
            let plan = w.plan(&w.search(), &["b"]);
            assert_eq!(plan.entries().len(), 1);
            fs::remove_file(w.at("a")).unwrap();
            assert_eq!(w.clean(&plan), [skipped(reasons::NO_COPY)]);
            assert!(w.at("b").exists());
        });
    }

    #[test]
    fn copies_are_compared_right_before_one_goes() {
        in_both_modes(|mode| {
            for changed in ["a", "b"] {
                let w = World::new(mode, &["a", "b"]);
                let plan = w.plan(&w.search(), &["b"]);
                w.rewrite_quietly(changed);
                assert_eq!(w.clean(&plan), [skipped(reasons::NO_COPY)]);
                assert!(w.at("b").exists());
            }
        });
    }

    #[test]
    fn a_rewritten_item_stays() {
        in_both_modes(|mode| {
            let w = World::new(mode, &["a", "b"]);
            let groups = w.search();
            let plan = w.plan(&groups, &["b"]);
            w.write("b", b"new work");
            assert_eq!(w.clean(&plan), [skipped(reasons::CHANGED)]);
            w.assert_refused(w.plan(&groups, &["b"]), reasons::CHANGED);
            fs::remove_file(w.at("b")).unwrap();
            w.assert_refused(w.plan(&groups, &["b"]), "no longer exists");
        });
    }

    #[test]
    fn selecting_every_copy_removes_none() {
        let w = World::new(Mode::Permanent, &["a", "b", "c"]);
        w.assert_refused(w.plan(&w.search(), &["a", "b", "c"]), reasons::NONE_KEPT);
    }

    #[test]
    fn a_copy_in_the_trash_does_not_count_as_one_that_stays() {
        let w = World::new(Mode::Permanent, &["trash/a", "b"]);
        w.assert_refused(w.plan(&w.search(), &["b"]), reasons::NONE_KEPT);

        // On another disk. The search leaves it out, so the files change places after it.
        for trash in ["usb/.Trash-1000/files", "usb/me/.local/share/Trash/files"] {
            let w = World::new(Mode::Permanent, &["usb/a", "usb/b"]);
            let mut groups = w.search();
            let trashed = w.at(trash).join("a");
            fs::create_dir_all(w.at(trash)).unwrap();
            fs::rename(w.at("usb/a"), &trashed).unwrap();
            for file in &mut groups[0].files {
                if file.path == w.at("usb/a") {
                    file.path.clone_from(&trashed);
                }
            }
            w.assert_refused(w.plan(&groups, &["usb/b"]), reasons::NONE_KEPT);
            assert!(w.search().is_empty());
        }
    }

    #[test]
    fn one_of_two_copies_that_stay_is_enough() {
        in_both_modes(|mode| {
            let w = World::new(mode, &["a", "b", "c", "d"]);
            let groups = w.search();
            fs::remove_file(w.at("a")).unwrap();
            let plan = w.plan(&groups, &["c", "d"]);
            assert!(w.clean(&plan).iter().all(Outcome::freed));
            assert!(w.at("b").exists());

            let w = World::new(mode, &["a", "b", "c"]);
            let plan = w.plan(&w.search(), &["c"]);
            w.rewrite_quietly("a");
            assert!(w.clean(&plan)[0].freed());

            let w = World::new(mode, &["a", "b", "c"]);
            let plan = w.plan(&w.search(), &["c"]);
            fs::remove_file(w.at("a")).unwrap();
            fs::remove_file(w.at("b")).unwrap();
            assert_eq!(w.clean(&plan), [skipped(reasons::NO_COPY)]);
        });
    }

    /// Two names of one file are not two copies.
    #[test]
    fn the_copy_that_stays_is_another_file() {
        let w = World::new(Mode::Permanent, &["a", "b"]);
        let groups = w.search();
        let plan = w.plan(&groups, &["b"]);
        fs::remove_file(w.at("a")).unwrap();
        fs::hard_link(w.at("b"), w.at("a")).unwrap();
        // Dates and sizes are what the search saw: only the file itself tells.
        let mut linked = groups;
        for file in &mut linked[0].files {
            file.seen = Seen::of(&file.path).unwrap();
        }
        w.assert_refused(w.plan(&linked, &["b"]), reasons::NO_COPY);
        assert_eq!(w.clean(&plan), [skipped(reasons::NO_COPY)]);
    }

    #[test]
    fn comparing_can_be_stopped() {
        let w = World::new(Mode::Permanent, &["a", "b"]);
        let files = w.search().remove(0).files;
        let (selected, cancel) = (files[1].path.clone(), CancelToken::new());
        let claim = Claim::Copy {
            seen: files[1].seen,
            kept: files[..1].into(),
        };
        assert_eq!(claim.confirm(&selected, &cancel), Ok(()));
        cancel.cancel();
        assert_eq!(claim.confirm(&selected, &cancel), Err("cancelled".into()));
    }

    #[test]
    fn only_results_of_the_search_are_accepted() {
        let w = World::new(Mode::Permanent, &["a", "b", "c"]);
        let selected = [w.at("b"), w.at("elsewhere")];
        assert!(CleanPlan::for_duplicates(&w.search(), &selected, &w.guard).is_none());
        assert!(CleanPlan::for_files(&[], &selected, &w.guard).is_none());
        assert!(CleanPlan::for_empty_folders(&[], &selected, &w.guard).is_none());
    }

    #[test]
    fn a_file_that_changed_since_the_search_needs_force() {
        let w = World::new(Mode::Permanent, &["big"]);
        let home = w.root.join("home");
        let tree = scan(&ScanOptions::new(&home), &CancelToken::new(), |_| {}).unwrap();
        let large = find_large(&tree, 1, 10, None);
        let now = crate::analyze::now_secs() + 10 * 86_400;
        let old = find_old(&[home], 5, 1, now, &CancelToken::new()).unwrap();
        let selected = [w.at("big")];
        for files in [&large, &old] {
            let plan = CleanPlan::for_files(files, &selected, &w.guard).unwrap();
            assert_eq!(plan.entries().len(), 1);
        }
        w.write("big", b"new");
        for files in [&large, &old] {
            let mut plan = CleanPlan::for_files(files, &selected, &w.guard).unwrap();
            assert!(plan.is_empty());
            assert_eq!(plan.refused()[0].message, "changed since the analysis");
            assert_eq!(plan.force(&w.guard), 1);
        }
    }

    #[test]
    fn a_folder_that_is_not_empty_any_more_stays() {
        in_both_modes(|mode| {
            let w = World::new(mode, &[]);
            fs::create_dir_all(w.at("old/a/b")).unwrap();
            w.write("old/.DS_Store", b"x");
            let found = [EmptyFolder {
                path: w.at("old"),
                folders: 2,
                modified: None,
            }];
            let plan = || CleanPlan::for_empty_folders(&found, &[w.at("old")], &w.guard).unwrap();
            let before = plan();
            assert_eq!(before.entries().len(), 1);
            // Deep inside: the date of the folder itself does not change.
            w.write("old/a/b/new.txt", b"x");
            w.assert_refused(plan(), reasons::NOT_EMPTY);
            assert_eq!(w.clean(&before), [skipped(reasons::NOT_EMPTY)]);
            fs::remove_file(w.at("old/a/b/new.txt")).unwrap();
            assert!(w.clean(&plan())[0].freed());
            w.assert_refused(plan(), "no longer exists");
        });
    }
}
