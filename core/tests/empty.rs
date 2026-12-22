//! The empty-folder finder on a fake home folder in a temp folder.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use spacerise_core::analyze::now_secs;
use spacerise_core::clean::{CleanOptions, CleanPlan, Mode, execute, items_for_paths};
use spacerise_core::finders::empty::{EmptyFolders, EmptyOptions, find_empty};
use spacerise_core::rules::PathVars;
use spacerise_core::safety::{GuardConfig, Origin, SafetyGuard};
use spacerise_core::scan::CancelToken;

struct World {
    _dir: tempfile::TempDir,
    home: PathBuf,
    guard: Arc<SafetyGuard>,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let root = if cfg!(unix) {
            dir.path().canonicalize().unwrap()
        } else {
            dir.path().to_path_buf()
        };
        let home = root.join("home/me");
        fs::create_dir_all(home.join("Documents")).unwrap();
        fs::create_dir_all(root.join("sys/empty")).unwrap();
        let guard = Arc::new(SafetyGuard::new(GuardConfig {
            home: home.clone(),
            system: vec![root.join("sys")],
            key_folders: vec![home.clone(), home.join("Desktop")],
            secrets: vec![home.join("Vault")],
            app_data: vec![home.join("Library"), home.join("AppData")],
            user_protected: vec![home.join("Documents/keep")],
            ..GuardConfig::default()
        }));
        World {
            _dir: dir,
            home,
            guard,
        }
    }

    fn dir(&self, path: &str) {
        fs::create_dir_all(self.home.join(path)).unwrap();
    }

    fn file(&self, path: &str) {
        let path = self.home.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }

    fn find_in(&self, root: &Path, days: i64) -> EmptyFolders {
        let mut vars = PathVars::default();
        vars.set("home", &self.home);
        let options = EmptyOptions {
            root: root.to_path_buf(),
            vars,
            guard: Arc::clone(&self.guard),
            now: now_secs() + days * 86_400,
        };
        find_empty(&options, &CancelToken::new(), |_| {}).unwrap()
    }

    /// Paths found below the home folder, two days from now.
    fn found(&self) -> Vec<String> {
        self.find_in(&self.home, 2)
            .folders
            .iter()
            .map(|f| {
                let rest = f.path.strip_prefix(&self.home).unwrap();
                rest.to_string_lossy().replace('\\', "/")
            })
            .collect()
    }
}

#[test]
fn only_the_outermost_empty_folder_is_listed() {
    let w = World::new();
    w.dir("Documents/old/a/b");
    w.dir("Documents/old/c");
    w.file("Documents/full/note.txt");
    w.dir("Documents/full/nothing");
    let found = w.find_in(&w.home, 2);
    assert_eq!(w.found(), ["Documents/full/nothing", "Documents/old"]);
    assert_eq!(found.folders[1].folders, 3);
    assert!(found.folders[1].modified.is_some());
    assert!(!found.truncated);
    assert_eq!(found.root, w.home);
}

#[test]
fn files_added_by_the_system_do_not_count() {
    let w = World::new();
    w.file("Documents/a/.DS_Store");
    w.file("Documents/b/Thumbs.db");
    w.file("Documents/c/sub/Desktop.ini");
    w.file("Documents/d/.keep");
    w.dir("Documents/e/.DS_Store");
    // `d` holds a file, `e` a hidden folder.
    assert_eq!(w.found(), ["Documents/a", "Documents/b", "Documents/c"]);
}

#[test]
fn places_that_programs_rely_on_are_left_alone() {
    let w = World::new();
    for dir in [
        "Desktop",
        "Music",
        "Videos",
        ".config/app/empty",
        ".tool",
        "Library/Application Support/App/empty",
        "AppData/Local/App/empty",
        "Vault/empty",
        "Documents/keep/empty",
        "Documents/Thing.app/Contents/empty",
        "Documents/Movie.fcpbundle/empty",
        "Documents/App.xcodeproj/xcshareddata",
        "Documents/web/node_modules/pkg/empty",
        "Documents/repo/.git/refs/tags",
        "Documents/repo/src/empty",
        "Documents/editor/resources/app/empty",
        "Documents/venv/share/empty",
        "Documents/Tool/logs",
        "Documents/Game/saves",
    ] {
        w.dir(dir);
    }
    w.file("Documents/venv/pyvenv.cfg");
    w.file("Documents/Tool/bin.DLL");
    w.file("Documents/Game/unins000.exe");
    assert_eq!(w.found(), Vec::<String>::new());
}

/// Repositories and databases stop working without some of their empty folders. Whatever holds one
/// of these markers is kept whole, also when the search starts inside it.
#[test]
fn whole_trees_that_software_needs_are_kept() {
    for (marker, empty) in [
        // A bare repository: with `.git` in its name, and without.
        ("repo.git/HEAD", "repo.git/refs/tags"),
        ("bare/HEAD+objects/pack/x", "bare/refs/tags"),
        ("copy/.svn/wc.db", "copy/.svn/tmp"),
        ("svn/format+db/current+hooks/x", "svn/locks"),
        ("hg/.hg/requires", "hg/sub/empty"),
        ("pg/PG_VERSION", "pg/pg_notify"),
        ("pg/PG_VERSION", "pg/pg_tblspc"),
        ("pg/PG_VERSION", "pg/pg_replslot"),
        ("my/ibdata1", "my/shop"),
        ("maria/aria_log_control", "maria/test"),
        ("mongo/WiredTiger", "mongo/journal"),
        ("level/CURRENT+LOCK", "level/lost"),
        ("Mail/cur/1+new/2+tmp/3", "Mail/.Sent/new"),
        ("mailbox/cur/1", "mailbox/new+mailbox/tmp"),
        ("restic/config+keys/a+snapshots/b", "restic/locks"),
        ("hidden/.state/x", "hidden/.state/deep/empty"),
        ("web/package.json", "web/public/uploads"),
        ("rs/Cargo.toml", "rs/crates/a/tests"),
        ("net/App.SLN", "net/src/App/Models"),
        ("unity/ProjectSettings/x", "unity/Assets/Art"),
        ("cmake/CMakeCache.txt", "cmake/lib"),
        ("song/song.als", "song/Samples/Recorded"),
        ("template/.gitkeep", "template/src/main"),
        ("VMs/linux/linux.vbox", "VMs/linux/Snapshots"),
        ("Win.vmwarevm/disk", "Win.vmwarevm/caches"),
        ("Games/steamapps/a", "Games/steamapps/common/G/saves"),
        ("Renamed/Contents/Info.plist", "Renamed/Contents/PlugIns"),
        ("prefix/bin/tool+lib/a", "prefix/share/man"),
    ] {
        let w = World::new();
        let top = marker.split('/').next().unwrap();
        for (i, file) in marker.split('+').enumerate() {
            let above = if i == 0 { "" } else { &format!("{top}/") };
            w.file(&format!("Documents/{above}{file}"));
        }
        for dir in empty.split('+') {
            w.dir(&format!("Documents/{dir}"));
        }
        assert_eq!(w.found(), Vec::<String>::new(), "{marker}: {empty}");
        // Everything below the marker is kept, so nothing changes from inside.
        let first = empty.split('+').next().unwrap();
        let inside = w.home.join("Documents").join(first);
        for root in [inside.as_path(), inside.parent().unwrap()] {
            assert!(
                w.find_in(root, 2).folders.is_empty(),
                "{marker}: {}",
                root.display()
            );
        }
    }
}

/// Many home folders hold a `package.json` or `.vscode` by chance.
#[test]
fn a_marker_in_the_home_folder_does_not_hide_everything() {
    let w = World::new();
    w.file(".vscode/argv.json");
    w.file("package.json");
    w.dir("Documents/old");
    assert_eq!(w.found(), ["Documents/old"]);
    assert_eq!(w.find_in(&w.home.join("Documents"), 2).folders.len(), 1);
}

#[test]
fn a_folder_kept_inside_keeps_the_ones_above() {
    let w = World::new();
    w.dir("Documents/a/Thing.app");
    w.dir("Documents/a/empty");
    // Documents/keep is protected by the user: Documents itself is a user folder anyway.
    assert_eq!(w.found(), ["Documents/a/empty"]);
}

#[test]
fn recent_folders_wait_a_day() {
    let w = World::new();
    w.dir("Documents/new");
    assert!(w.find_in(&w.home, 0).folders.is_empty());
    assert_eq!(w.find_in(&w.home, 2).folders.len(), 1);
}

#[cfg(unix)]
#[test]
fn a_recent_folder_inside_keeps_the_ones_above() {
    let w = World::new();
    w.dir("Documents/old/new");
    w.dir("Documents/old/other");
    let set = |path: &str, days: i64| {
        let time = std::time::UNIX_EPOCH
            + std::time::Duration::from_secs((now_secs() + days * 86_400) as u64);
        fs::File::open(w.home.join(path))
            .unwrap()
            .set_modified(time)
            .unwrap();
    };
    set("Documents/old/new", 2);
    set("Documents/old", -10);
    assert_eq!(w.found(), ["Documents/old/other"]);
}

#[cfg(unix)]
#[test]
fn links_and_unreadable_folders_are_contents() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let w = World::new();
    w.dir("Documents/target");
    w.dir("Documents/links");
    symlink(
        w.home.join("Documents/target"),
        w.home.join("Documents/links/a"),
    )
    .unwrap();
    w.dir("Documents/junk-link");
    symlink("/nowhere", w.home.join("Documents/junk-link/.DS_Store")).unwrap();
    w.dir("Documents/locked/inside");
    let locked = w.home.join("Documents/locked/inside");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let unreadable = fs::read_dir(&locked).is_err(); // Not for root.
    let found = w.found();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    if unreadable {
        assert_eq!(found, ["Documents/target"]);
    }
}

#[test]
fn a_chosen_folder_is_searched_but_never_offered() {
    let w = World::new();
    w.dir("Documents/chosen");
    assert!(
        w.find_in(&w.home.join("Documents/chosen"), 2)
            .folders
            .is_empty()
    );
    // Inside a repository's metadata, or a system folder, nothing is offered at all.
    w.dir("Documents/repo/.git/refs/tags");
    let git = w.home.join("Documents/repo/.git");
    assert!(w.find_in(&git, 2).folders.is_empty());
    let sys = w.home.join("../../sys").canonicalize().unwrap();
    assert!(w.find_in(&sys, 2).folders.is_empty());
}

#[test]
fn a_very_deep_folder_does_not_overflow() {
    let w = World::new();
    let mut deep = w.home.join("Documents/deep");
    for _ in 0..150 {
        deep.push("d");
    }
    if fs::create_dir_all(&deep).is_ok() {
        // Too deep to be sure: nothing is offered.
        assert!(w.found().is_empty());
    }
}

#[test]
fn cancelling_stops_the_search() {
    let w = World::new();
    let options = EmptyOptions {
        root: w.home.clone(),
        vars: PathVars::default(),
        guard: Arc::clone(&w.guard),
        now: now_secs(),
    };
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(find_empty(&options, &cancel, |_| {}).is_err());
}

#[test]
fn found_folders_go_through_the_usual_plan() {
    let w = World::new();
    w.dir("Documents/old/a");
    w.file("Documents/old/.DS_Store");
    let paths: Vec<PathBuf> = w
        .find_in(&w.home, 2)
        .folders
        .into_iter()
        .map(|f| f.path)
        .collect();
    let items = items_for_paths(&paths, &CancelToken::new());
    let mut plan = CleanPlan::build(items, Origin::User, &w.guard);
    assert_eq!((plan.entries().len(), plan.refused().len()), (1, 0));
    // Something saved there after the preview is not lost.
    w.file("Documents/old/a/new.txt");
    let options = CleanOptions {
        mode: Mode::Permanent,
        confirm_permanent: true,
    };
    let report = execute(&plan, options, &w.guard, &CancelToken::new(), |_| {});
    assert_eq!(report.cleaned, 0);
    assert!(w.home.join("Documents/old/a/new.txt").exists());

    fs::remove_file(w.home.join("Documents/old/a/new.txt")).unwrap();
    plan = CleanPlan::build(
        items_for_paths(&paths, &CancelToken::new()),
        Origin::User,
        &w.guard,
    );
    let report = execute(&plan, options, &w.guard, &CancelToken::new(), |_| {});
    assert_eq!(report.cleaned, 1, "{:?}", report.results);
    assert!(!w.home.join("Documents/old").exists());
}
