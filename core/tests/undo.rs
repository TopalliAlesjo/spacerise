//! Undo with the real system trash. The crate's own tests use a stand-in for it.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use spacerise_core::clean::journal::Journal;
#[cfg(not(target_os = "macos"))]
use spacerise_core::clean::purge::purge;
use spacerise_core::clean::restore::restore;
use spacerise_core::clean::{CleanOptions, CleanPlan, Mode, execute, items_for_paths};
use spacerise_core::safety::{GuardConfig, Origin, SafetyGuard};
use spacerise_core::scan::CancelToken;

/// Moves one file of its own to the real system trash and back: run by hand with
/// `--ignored`. Set `SPACERISE_TEST_DIR` to choose where the file is made.
#[test]
#[ignore = "touches the real system trash"]
fn the_real_trash_gives_items_back() {
    let base = std::env::var_os("SPACERISE_TEST_DIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .canonicalize()
        .unwrap();
    let name = format!("spacerise undo è {}", std::process::id());
    let dir = tempfile::Builder::new().tempdir_in(base).unwrap();
    // Where the real trash is, but nothing else of the real user.
    let guard = SafetyGuard::new(GuardConfig {
        home: spacerise_core::paths::home_dir().unwrap(),
        trash: spacerise_core::providers::trash_bin::locations(),
        ..GuardConfig::default()
    });
    let journal = Journal::at(dir.path().join("log.jsonl"));
    let work = dir.path().join("work");
    let file = work.join(format!("{name}.txt"));
    let folder = work.join(&name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(&file, "mine").unwrap();
    fs::write(folder.join("inside"), "too").unwrap();

    let items = items_for_paths(&[file.clone(), folder.clone()], &CancelToken::new());
    let plan = CleanPlan::build(items, Origin::User, &guard);
    let options = CleanOptions {
        mode: Mode::Trash,
        confirm_permanent: false,
    };
    let mut report = execute(&plan, options, &guard, &CancelToken::new(), |_| {});
    journal.log("test", &mut report).unwrap();
    println!("{report:#?}");
    assert!(!file.exists() && !folder.exists());
    fs::remove_dir(&work).unwrap();
    let result = restore(&journal, &report.id.clone().unwrap(), &guard).unwrap();
    println!("{result:#?}");
    assert_eq!((result.restored, result.failed), (2, 0));
    assert_eq!(fs::read_to_string(&file).unwrap(), "mine");
    assert_eq!(fs::read_to_string(folder.join("inside")).unwrap(), "too");
    for item in &report.results {
        let location = &item.trashed.as_ref().unwrap().location;
        assert!(fs::symlink_metadata(location).is_err());
    }
}

/// Moves two files of its own to the real system trash, deletes one for good and puts the other
/// back. Only for the throwaway machines of the CI.
#[cfg(not(target_os = "macos"))]
#[test]
#[ignore = "touches the real system trash"]
fn only_one_clean_is_deleted_from_the_real_trash() {
    let base = std::env::var_os("SPACERISE_TEST_DIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .canonicalize()
        .unwrap();
    let dir = tempfile::Builder::new().tempdir_in(base).unwrap();
    let guard = SafetyGuard::new(GuardConfig {
        home: spacerise_core::paths::home_dir().unwrap(),
        trash: spacerise_core::providers::trash_bin::locations(),
        ..GuardConfig::default()
    });
    let journal = Journal::at(dir.path().join("log.jsonl"));
    let options = CleanOptions {
        mode: Mode::Trash,
        confirm_permanent: false,
    };
    let clean = |name: &str| {
        let file = dir
            .path()
            .join(format!("spacerise purge {name} {}.txt", std::process::id()));
        fs::write(&file, name).unwrap();
        let items = items_for_paths(std::slice::from_ref(&file), &CancelToken::new());
        let plan = CleanPlan::build(items, Origin::User, &guard);
        let mut report = execute(&plan, options, &guard, &CancelToken::new(), |_| {});
        journal.log("test", &mut report).unwrap();
        assert!(!file.exists());
        let location = report.results[0].trashed.as_ref().unwrap().location.clone();
        assert!(fs::symlink_metadata(&location).is_ok());
        (file, report.id.unwrap(), location)
    };
    let (gone, first, purged) = clean("first");
    let (kept, second, other) = clean("second");
    // Linux keeps a note next to each item, Windows a `$I...` file.
    let note = |location: &std::path::Path| {
        let name = location.file_name().unwrap().to_str().unwrap();
        if cfg!(windows) {
            location.with_file_name(name.replacen("$R", "$I", 1))
        } else {
            let trash = location.parent().unwrap().parent().unwrap();
            trash.join("info").join(format!("{name}.trashinfo"))
        }
    };
    assert!(note(&purged).exists() && note(&other).exists());

    let report = purge(&journal, &first, &guard).unwrap();
    assert_eq!(
        (report.deleted, report.problems.len()),
        (1, 0),
        "{report:?}"
    );
    assert!(fs::symlink_metadata(&purged).is_err());
    assert!(!note(&purged).exists());
    assert!(restore(&journal, &first, &guard).is_ok_and(|r| r.restored == 0));
    assert!(!gone.exists());

    assert!(other.exists() && note(&other).exists());
    let result = restore(&journal, &second, &guard).unwrap();
    assert_eq!((result.restored, result.failed), (1, 0), "{result:?}");
    assert_eq!(fs::read_to_string(&kept).unwrap(), "second");
}
