//! Undo with the real system trash. The crate's own tests use a stand-in for it.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use spacerise_core::clean::journal::Journal;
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
