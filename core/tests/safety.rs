//! Safety tests: protected list, symlinks, git, change detection, dry run, permanent mode.
//! Everything happens inside a fake file-system layout in a temp folder.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use spacerise_core::analyze::{Action, Item};
use spacerise_core::clean::journal::Journal;
use spacerise_core::clean::{CleanOptions, CleanPlan, Mode, Outcome, execute, items_for_paths};
use spacerise_core::inspect::Contents;
use spacerise_core::providers::ProviderOp;
use spacerise_core::rules::{Category, Risk};
use spacerise_core::safety::{GuardConfig, Origin, Refusal, SafetyGuard, check_contents};
use spacerise_core::scan::{CancelToken, fingerprint};

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

/// The temp folder with symlinks resolved on Unix (macOS puts it behind `/var` → `/private/var`).
/// On Windows `canonicalize` returns `\\?\` paths, where `/` is not a separator, so the
/// plain path is used there.
fn real_path(path: &Path) -> PathBuf {
    if cfg!(unix) {
        path.canonicalize().unwrap()
    } else {
        path.to_path_buf()
    }
}

/// A fake machine: `<root>/home/me` is the user, `<root>/sys` is a system folder.
struct World {
    _dir: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    guard: SafetyGuard,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let root = real_path(dir.path());
        let home = root.join("home/me");
        for d in [
            "home/me/Desktop",
            "home/me/Library/Caches",
            "home/me/.ssh",
            "home/other",
            "sys",
            "tmp",
            "elsewhere",
        ] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        let config = GuardConfig {
            home: home.clone(),
            rule_roots: vec![root.join("tmp")],
            system: vec![root.join("sys")],
            key_folders: vec![home.clone(), home.join("Desktop")],
            secrets: vec![home.join(".ssh")],
            app_data: vec![home.join("Library")],
            user_protected: vec![home.join("Desktop/projects/important")],
            trash: vec![root.join("trash")],
            ..GuardConfig::default()
        };
        World {
            guard: SafetyGuard::new(config),
            _dir: dir,
            root,
            home,
        }
    }

    fn approve(&self, path: &Path, origin: Origin) -> Result<(), Refusal> {
        self.guard.approve(path, None, origin).map(|_| ())
    }
}

fn item(path: &Path) -> Item {
    Item {
        label: path.display().to_string(),
        action: Action::Delete {
            path: path.to_path_buf(),
            fingerprint: fingerprint(path).unwrap(),
        },
        size: 1,
        files: 1,
        newest_mtime: None,
        risk: Risk::Safe,
        permanent: false,
        rule_id: "test".into(),
        category: Category::SystemCache,
    }
}

const PERMANENT: CleanOptions = CleanOptions {
    mode: Mode::Permanent,
    confirm_permanent: true,
};

#[test]
fn ordinary_files_in_home_are_approved() {
    let w = World::new();
    let file = w.home.join("Desktop/old.zip");
    write(&file, 10);
    assert_eq!(w.approve(&file, Origin::User), Ok(()));
}

#[test]
fn system_folders_and_their_contents_are_refused() {
    let w = World::new();
    let file = w.root.join("sys/kernel.bin");
    write(&file, 10);
    assert!(matches!(
        w.approve(&file, Origin::User),
        Err(Refusal::Protected { .. })
    ));
    assert!(matches!(
        w.approve(&w.root.join("sys"), Origin::User),
        Err(Refusal::Protected { .. })
    ));
}

#[test]
fn folders_containing_key_folders_are_refused() {
    let w = World::new();
    assert_eq!(w.approve(&w.home, Origin::User), Err(Refusal::KeyFolder));
    assert_eq!(
        w.approve(&w.home.join("Desktop"), Origin::User),
        Err(Refusal::KeyFolder)
    );
    assert_eq!(
        w.approve(&w.root.join("home"), Origin::User),
        Err(Refusal::KeyFolder)
    );
}

#[test]
fn credentials_are_refused() {
    let w = World::new();
    let key = w.home.join(".ssh/id_ed25519");
    write(&key, 10);
    assert!(matches!(
        w.approve(&key, Origin::Rule),
        Err(Refusal::Protected { .. })
    ));
    assert!(matches!(
        w.approve(&w.home.join(".ssh"), Origin::Rule),
        Err(Refusal::Protected { .. })
    ));
}

#[test]
fn protected_libraries_are_refused_anywhere() {
    let w = World::new();
    let library = w
        .home
        .join("Desktop/Photos Library.photoslibrary/database/x");
    write(&library, 10);
    assert!(matches!(
        w.approve(&library, Origin::User),
        Err(Refusal::Protected { .. })
    ));
    let keychain = w.home.join("Desktop/login.keychain-db");
    write(&keychain, 10);
    assert!(matches!(
        w.approve(&keychain, Origin::User),
        Err(Refusal::Protected { .. })
    ));
}

#[test]
fn other_users_are_refused() {
    let w = World::new();
    let file = w.root.join("home/other/notes.txt");
    write(&file, 10);
    assert_eq!(w.approve(&file, Origin::User), Err(Refusal::OtherUser));
}

#[test]
fn app_data_is_only_cleaned_by_rules() {
    let w = World::new();
    let cache = w.home.join("Library/Caches/com.example");
    write(&cache.join("blob"), 10);
    assert_eq!(w.approve(&cache, Origin::User), Err(Refusal::AppData));
    assert_eq!(w.approve(&cache, Origin::Rule), Ok(()));
}

#[test]
fn rules_only_clean_inside_home_and_temp() {
    let w = World::new();
    let outside = w.root.join("elsewhere/file");
    write(&outside, 10);
    assert_eq!(w.approve(&outside, Origin::Rule), Err(Refusal::OutsideHome));
    let temp = w.root.join("tmp/old.tmp");
    write(&temp, 10);
    assert_eq!(w.approve(&temp, Origin::Rule), Ok(()));
}

#[test]
fn invalid_and_missing_paths_are_refused() {
    let w = World::new();
    assert_eq!(
        w.approve(Path::new("relative/file"), Origin::User),
        Err(Refusal::InvalidPath)
    );
    assert_eq!(
        w.approve(&w.home.join("Desktop/../Desktop/x"), Origin::User),
        Err(Refusal::InvalidPath)
    );
    assert_eq!(
        w.approve(&w.home.join("nope"), Origin::User),
        Err(Refusal::Missing)
    );
}

#[test]
fn changed_files_are_refused() {
    let w = World::new();
    let file = w.home.join("Desktop/report.pdf");
    write(&file, 100);
    let before = fingerprint(&file).unwrap();
    write(&file, 200);
    assert_eq!(
        w.guard
            .approve(&file, Some(&before), Origin::User)
            .map(|_| ()),
        Err(Refusal::Changed)
    );
}

#[cfg(unix)]
mod symlinks {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn a_symlink_is_removed_as_a_link_and_its_target_survives() {
        let w = World::new();
        let target = w.root.join("elsewhere/precious.txt");
        write(&target, 1_000);
        let link = w.home.join("Desktop/link.txt");
        symlink(&target, &link).unwrap();

        let plan = CleanPlan::build(vec![item(&link)], Origin::User, &w.guard);
        assert_eq!(plan.entries().len(), 1);
        let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
        assert_eq!(report.cleaned, 1);
        assert!(fs::symlink_metadata(&link).is_err(), "link removed");
        assert!(target.exists(), "target untouched");
    }

    #[test]
    fn symlinked_parent_folders_are_resolved_before_checking() {
        let w = World::new();
        write(&w.root.join("sys/config"), 10);
        let sneaky = w.home.join("Desktop/sneaky");
        symlink(w.root.join("sys"), &sneaky).unwrap();
        let through_link = sneaky.join("config");
        assert!(matches!(
            w.approve(&through_link, Origin::User),
            Err(Refusal::Protected { .. })
        ));
    }
}

mod git {
    use super::*;

    fn repo(w: &World) -> PathBuf {
        let repo = w.home.join("Desktop/project");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(repo.join(".gitignore"), "node_modules/\n*.log\n").unwrap();
        write(&repo.join("src/main.rs"), 10);
        write(&repo.join("node_modules/pkg/index.js"), 10);
        write(&repo.join("debug.log"), 10);
        fs::create_dir_all(repo.join("sub")).unwrap();
        fs::write(repo.join("sub/.gitignore"), "!keep.log\n").unwrap();
        write(&repo.join("sub/keep.log"), 10);
        repo
    }

    #[test]
    fn ignored_files_are_approved() {
        let w = World::new();
        let repo = repo(&w);
        assert_eq!(w.approve(&repo.join("node_modules"), Origin::Rule), Ok(()));
        assert_eq!(w.approve(&repo.join("debug.log"), Origin::User), Ok(()));
    }

    #[test]
    fn tracked_or_unignored_files_are_refused() {
        let w = World::new();
        let repo = repo(&w);
        assert!(matches!(
            w.approve(&repo.join("src/main.rs"), Origin::User),
            Err(Refusal::Git { .. })
        ));
        assert!(matches!(
            w.approve(&repo.join("src"), Origin::User),
            Err(Refusal::Git { .. })
        ));
        // A deeper .gitignore can re-include a file.
        assert!(matches!(
            w.approve(&repo.join("sub/keep.log"), Origin::User),
            Err(Refusal::Git { .. })
        ));
    }

    #[test]
    fn repository_metadata_and_roots_are_refused() {
        let w = World::new();
        let repo = repo(&w);
        assert!(matches!(
            w.approve(&repo.join(".git"), Origin::User),
            Err(Refusal::Git { .. })
        ));
        assert!(matches!(
            w.approve(&repo, Origin::User),
            Err(Refusal::Git { .. })
        ));
    }

    #[test]
    fn folders_picked_by_hand_that_contain_a_repository_are_refused() {
        let w = World::new();
        let stuff = w.home.join("Desktop/stuff");
        fs::create_dir_all(stuff.join("deep/repo/.git")).unwrap();
        write(&stuff.join("big.bin"), 10);
        assert!(matches!(
            w.approve(&stuff, Origin::User),
            Err(Refusal::Git { .. })
        ));
    }
}

#[test]
fn dry_run_changes_nothing() {
    let w = World::new();
    let file = w.home.join("Desktop/big.iso");
    write(&file, 5_000);
    let plan = CleanPlan::build(vec![item(&file)], Origin::User, &w.guard);
    let options = CleanOptions {
        mode: Mode::DryRun,
        confirm_permanent: true,
    };
    let report = execute(&plan, options, &w.guard, &CancelToken::new(), |_| {});
    assert!(file.exists());
    assert_eq!(report.cleaned, 0);
    assert_eq!(report.freed_bytes, 0);
    assert!(matches!(report.results[0].outcome, Outcome::Skipped { .. }));
}

#[test]
fn permanent_mode_requires_confirmation() {
    let w = World::new();
    let file = w.home.join("Desktop/big.iso");
    write(&file, 5_000);
    let plan = CleanPlan::build(vec![item(&file)], Origin::User, &w.guard);
    let options = CleanOptions {
        mode: Mode::Permanent,
        confirm_permanent: false,
    };
    let report = execute(&plan, options, &w.guard, &CancelToken::new(), |_| {});
    assert!(file.exists());
    assert_eq!(report.skipped, 1);
}

#[test]
fn permanent_mode_deletes_after_confirmation() {
    let w = World::new();
    let folder = w.home.join("Desktop/build-output");
    write(&folder.join("a/b/c.o"), 5_000);
    let plan = CleanPlan::build(vec![item(&folder)], Origin::User, &w.guard);
    let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
    assert_eq!(report.cleaned, 1, "{:?}", report.results);
    assert!(!folder.exists());
}

#[test]
fn files_changed_after_the_preview_are_skipped() {
    let w = World::new();
    let file = w.home.join("Desktop/draft.txt");
    write(&file, 100);
    let plan = CleanPlan::build(vec![item(&file)], Origin::User, &w.guard);
    write(&file, 999); // the user kept working on it
    let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
    assert!(file.exists());
    assert_eq!(report.skipped, 1);
}

#[test]
fn refused_items_never_reach_the_plan() {
    let w = World::new();
    let secret = w.home.join(".ssh/id_rsa");
    write(&secret, 10);
    let ok = w.home.join("Desktop/fine.bin");
    write(&ok, 10);
    let plan = CleanPlan::build(vec![item(&secret), item(&ok)], Origin::User, &w.guard);
    assert_eq!(plan.entries().len(), 1);
    assert_eq!(plan.refused().len(), 1);
    execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
    assert!(secret.exists());
}

#[test]
fn nested_items_are_merged_into_their_parent() {
    let w = World::new();
    let parent = w.home.join("Desktop/cache");
    let child = parent.join("inner");
    write(&child.join("x"), 10);
    let plan = CleanPlan::build(vec![item(&child), item(&parent)], Origin::User, &w.guard);
    assert_eq!(plan.entries().len(), 1);
    assert_eq!(plan.entries()[0].path(), Some(parent.as_path()));
}

#[test]
fn preview_lists_every_file() {
    let w = World::new();
    let folder = w.home.join("Desktop/many");
    for i in 0..5 {
        write(&folder.join(format!("d{i}/f{i}")), 10);
    }
    let plan = CleanPlan::build(vec![item(&folder)], Origin::User, &w.guard);
    let (files, truncated) = plan.list_files(0, 100).unwrap();
    assert_eq!(files.len(), 5);
    assert!(!truncated);
    let (files, truncated) = plan.list_files(0, 3).unwrap();
    assert_eq!(files.len(), 3);
    assert!(truncated);
}

#[test]
fn provider_actions_need_permanent_confirmation() {
    let w = World::new();
    let docker = Item {
        label: "Unused images".into(),
        action: Action::Provider {
            op: ProviderOp::DockerImages,
        },
        size: 1_000,
        files: 0,
        newest_mtime: None,
        risk: Risk::Review,
        permanent: true,
        rule_id: "common.docker".into(),
        category: Category::Docker,
    };
    let plan = CleanPlan::build(vec![docker], Origin::Rule, &w.guard);
    assert_eq!(plan.summary().permanent_bytes, 1_000);
    let options = CleanOptions {
        mode: Mode::Trash,
        confirm_permanent: false,
    };
    // Without confirmation the provider is never called. Tried on the trash of this test: a
    // mistake here must not reach the images of whoever runs it.
    let trashed = w.root.join("trash/a.txt");
    write(&trashed, 10);
    let trash = Item {
        action: Action::Provider {
            op: ProviderOp::EmptyTrash,
        },
        ..plan.entries()[0].item().clone()
    };
    let plan = CleanPlan::build(vec![trash], Origin::Rule, &w.guard);
    let report = execute(&plan, options, &w.guard, &CancelToken::new(), |_| {});
    assert_eq!((report.skipped, report.results.len()), (1, 1));
    assert!(trashed.exists());
}

#[test]
fn clean_log_round_trips_and_skips_damaged_lines() {
    let w = World::new();
    let file = w.home.join("Desktop/x.bin");
    write(&file, 10);
    let plan = CleanPlan::build(vec![item(&file)], Origin::User, &w.guard);
    let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
    let journal = Journal::at(w.root.join("log/clean-log.jsonl"));
    journal.append("test", &report).unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(journal.path())
        .and_then(|mut f| std::io::Write::write_all(&mut f, b"{not json\n"))
        .unwrap();
    journal.append("test", &report).unwrap();
    let records = journal.read_all().unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].report.cleaned, 1);
}

/// Moves a real file to the real system trash: run by hand with `--ignored`.
#[test]
#[ignore = "touches the real system trash"]
fn trash_mode_moves_to_the_system_trash() {
    let w = World::new();
    let file = w.home.join("Desktop/spacerise-trash-test.txt");
    write(&file, 10);
    let plan = CleanPlan::build(vec![item(&file)], Origin::User, &w.guard);
    let options = CleanOptions {
        mode: Mode::Trash,
        confirm_permanent: false,
    };
    let report = execute(&plan, options, &w.guard, &CancelToken::new(), |_| {});
    assert_eq!(report.results[0].outcome, Outcome::Trashed);
    assert!(!file.exists());
}

#[test]
fn letter_case_variants_are_refused_like_the_original() {
    let w = World::new();
    write(&w.home.join(".ssh/id_ed25519"), 10);
    // On case-insensitive file systems (macOS, Windows) these name the same files; on
    // case-sensitive ones they do not exist. Either way they must never be approved.
    for variant in [".SSH", ".Ssh/id_ed25519", ".SSH/ID_ED25519"] {
        assert!(
            w.approve(&w.home.join(variant), Origin::User).is_err(),
            "{variant} approved"
        );
    }
    assert!(w.approve(&w.home.join("DESKTOP"), Origin::User).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn macos_data_volume_paths_are_checked_like_their_usual_form() {
    // The real home folder through the data volume, as a whole-disk scan sees it.
    let home = spacerise_core::paths::home_dir().unwrap();
    let guard = SafetyGuard::for_current_user().unwrap();
    let via_data = Path::new("/System/Volumes/Data").join(home.strip_prefix("/").unwrap());
    if !via_data.exists() {
        return;
    }
    // Not "system folder": the home folder is a key folder, exactly as `/Users/<me>` is.
    assert_eq!(
        guard.approve(&via_data, None, Origin::User).map(|_| ()),
        Err(Refusal::KeyFolder)
    );
    // And a protected folder stays protected through the alias.
    let ssh = via_data.join(".ssh");
    if ssh.exists() {
        assert!(matches!(
            guard.approve(&ssh, None, Origin::User),
            Err(Refusal::Protected { .. })
        ));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn linux_browser_profiles_are_app_data() {
    let guard = SafetyGuard::for_current_user().unwrap();
    let home = spacerise_core::paths::home_dir().unwrap();
    for folder in [".mozilla", ".thunderbird", "snap", ".var/app"] {
        let config = guard.config();
        assert!(
            config.app_data.iter().any(|a| *a == home.join(folder)),
            "{folder} is not protected"
        );
    }
}

#[test]
fn folders_protected_by_the_user_are_refused_with_their_parents() {
    let w = World::new();
    let inside = w.home.join("Desktop/projects/important/thesis.pdf");
    write(&inside, 10);
    write(&w.home.join("Desktop/projects/other/notes.txt"), 10);
    for path in [
        inside.clone(),
        w.home.join("Desktop/projects/important"),
        w.home.join("Desktop/projects"),
    ] {
        assert!(
            matches!(
                w.approve(&path, Origin::Rule),
                Err(Refusal::UserProtected { .. })
            ),
            "{} not refused",
            path.display()
        );
    }
    // Siblings are unaffected.
    assert_eq!(
        w.approve(&w.home.join("Desktop/projects/other"), Origin::User),
        Ok(())
    );
}

mod force {
    use super::*;

    #[test]
    fn soft_protections_can_be_forced() {
        let w = World::new();
        // App data picked by hand (soft).
        let cache = w.home.join("Library/Caches/com.example/blob");
        write(&cache, 10);
        assert_eq!(w.approve(&cache, Origin::User), Err(Refusal::AppData));
        let forced = w
            .guard
            .approve_with(&cache, None, Origin::User, true)
            .unwrap();
        assert!(forced.forced());
        // A tracked file in a git repository (soft).
        let repo = w.home.join("Desktop/work");
        fs::create_dir_all(repo.join(".git")).unwrap();
        write(&repo.join("notes.txt"), 10);
        assert!(w.approve(&repo.join("notes.txt"), Origin::User).is_err());
        assert!(
            w.guard
                .approve_with(&repo.join("notes.txt"), None, Origin::User, true)
                .is_ok()
        );
        // A file that changed since the review (soft).
        let file = w.home.join("Desktop/draft.txt");
        write(&file, 10);
        let before = fingerprint(&file).unwrap();
        write(&file, 99);
        assert!(
            w.guard
                .approve_with(&file, Some(&before), Origin::User, true)
                .is_ok()
        );
    }

    #[test]
    fn hard_protections_can_never_be_forced() {
        let w = World::new();
        let secret = w.home.join(".ssh/id_rsa");
        write(&secret, 10);
        let system = w.root.join("sys/kernel");
        write(&system, 10);
        let other = w.root.join("home/other/file");
        write(&other, 10);
        let mine = w.home.join("Desktop/projects/important/thesis.pdf");
        write(&mine, 10);
        for (path, origin) in [
            (secret, Origin::User),
            (system, Origin::User),
            (other, Origin::User),
            (mine, Origin::User),
            (w.home.clone(), Origin::User),
            (w.home.join("Desktop"), Origin::User),
            (w.home.join(".git-does-not-exist"), Origin::User),
        ] {
            let result = w.guard.approve_with(&path, None, origin, true);
            assert!(result.is_err(), "{} was forced", path.display());
            assert!(!result.unwrap_err().overridable());
        }
    }

    #[test]
    fn a_forced_plan_cleans_soft_items_and_keeps_hard_ones() {
        let w = World::new();
        let repo = w.home.join("Desktop/work");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let tracked = repo.join("big.bin");
        write(&tracked, 1_000);
        let secret = w.home.join(".ssh/id_rsa");
        write(&secret, 10);
        let mut plan =
            CleanPlan::build(vec![item(&tracked), item(&secret)], Origin::User, &w.guard);
        assert_eq!(plan.entries().len(), 0);
        assert_eq!(plan.refused().len(), 2);
        assert!(plan.refused().iter().any(|r| r.overridable));
        assert!(plan.refused().iter().any(|r| !r.overridable));

        assert_eq!(plan.force(&w.guard), 1);
        assert_eq!(plan.entries().len(), 1);
        assert!(plan.entries()[0].is_forced());
        assert!(plan.summary().entries[0].forced);
        assert_eq!(plan.refused().len(), 1);

        let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
        assert_eq!(report.cleaned, 1, "{:?}", report.results);
        assert!(!tracked.exists());
        assert!(secret.exists());
    }

    #[test]
    fn a_forced_item_that_changes_afterwards_is_skipped() {
        let w = World::new();
        let repo = w.home.join("Desktop/work");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let tracked = repo.join("notes.txt");
        write(&tracked, 100);
        let mut plan = CleanPlan::build(vec![item(&tracked)], Origin::User, &w.guard);
        assert_eq!(plan.force(&w.guard), 1);
        // New content after the user forced the plan: not what they agreed to delete.
        write(&tracked, 5_000);
        let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
        assert_eq!(report.cleaned, 0, "{:?}", report.results);
        assert!(tracked.exists());
    }
}

fn risky_item(path: &Path, risk: Risk) -> Item {
    Item { risk, ..item(path) }
}

fn needs_verification(result: Result<(), Refusal>) -> (u64, Vec<PathBuf>) {
    match result {
        Err(Refusal::NeedsVerification { count, examples }) => (count, examples),
        other => panic!("expected NeedsVerification, got {other:?}"),
    }
}

/// DLLs and drivers are never cleaned: the user verifies them by hand.
mod dlls {
    use super::*;

    #[test]
    fn a_single_file_is_refused_whatever_the_case_or_origin() {
        let w = World::new();
        for name in ["a.dll", "B.DLL", "c.Ocx", "d.sys", "e.DRV", "f.cpl"] {
            for path in [
                w.home.join("Desktop").join(name),
                w.home.join("Library/Caches").join(name),
                w.root.join("tmp").join(name),
            ] {
                write(&path, 10);
                let (count, examples) = needs_verification(w.approve(&path, Origin::Rule));
                assert_eq!(count, 1);
                assert_eq!(examples.len(), 1);
                assert_eq!(examples[0], path);
            }
            let by_hand = w.home.join("Desktop").join(name);
            needs_verification(w.approve(&by_hand, Origin::User));
        }
        // Unix libraries follow the usual rules.
        let dylib = w.home.join("Desktop/libx.dylib");
        write(&dylib, 10);
        assert_eq!(w.approve(&dylib, Origin::User), Ok(()));
    }

    #[test]
    fn a_folder_with_one_at_any_depth_is_refused_whole() {
        let w = World::new();
        let folder = w.home.join("Desktop/app/node_modules");
        write(&folder.join("a/b/c/d/e/f/Native.DLL"), 10);
        for i in 0..4 {
            write(&folder.join(format!("pkg/driver{i}.sys")), 10);
        }
        write(&folder.join("pkg/index.js"), 10);
        let (count, examples) = needs_verification(w.approve(&folder, Origin::Rule));
        assert_eq!(count, 5);
        assert_eq!(examples.len(), 3);
        assert!(examples[0].ends_with("Native.DLL"), "{examples:?}");
        // What does not hold one can still go.
        assert_eq!(
            w.approve(&folder.join("pkg/index.js"), Origin::User),
            Ok(())
        );
    }

    #[test]
    fn force_and_permanent_mode_never_reach_them() {
        let w = World::new();
        let folder = w.home.join("Desktop/tool");
        write(&folder.join("bin/x.dll"), 10);
        let single = w.home.join("Desktop/y.dll");
        write(&single, 10);
        // One that is also softly protected: Force must not get it through either.
        let repo = w.home.join("Desktop/work");
        fs::create_dir_all(repo.join(".git")).unwrap();
        write(&repo.join("z.dll"), 10);
        let items = vec![item(&folder), item(&single), item(&repo.join("z.dll"))];
        let mut plan = CleanPlan::build(items, Origin::User, &w.guard);
        assert!(plan.is_empty());
        assert_eq!(plan.refused().len(), 3);
        for refused in plan.refused() {
            assert!(!refused.overridable, "{refused:?}");
            assert_eq!(refused.verify.as_ref().unwrap().count, 1);
        }
        assert_eq!(plan.force(&w.guard), 0);
        assert!(plan.is_empty());
        execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
        assert!(folder.join("bin/x.dll").exists());
        assert!(single.exists());
        assert!(repo.join("z.dll").exists());
    }

    #[test]
    fn one_added_after_the_preview_blocks_the_clean() {
        let w = World::new();
        // A rule item marked Safe: its contents may change, but not gain a DLL.
        let folder = w.home.join("Library/Caches/app");
        write(&folder.join("sub/data"), 10);
        for (origin, force) in [(Origin::Rule, false), (Origin::User, true)] {
            let mut plan = CleanPlan::build(vec![item(&folder)], origin, &w.guard);
            if force {
                assert_eq!(plan.force(&w.guard), 1);
            }
            assert_eq!(plan.entries().len(), 1);
            let dll = folder.join("sub/late.dll");
            write(&dll, 10);
            let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
            assert_eq!(report.cleaned, 0);
            let Outcome::Skipped { reason } = &report.results[0].outcome else {
                panic!("{:?}", report.results);
            };
            assert!(reason.contains("DLL"), "{reason}");
            assert!(folder.join("sub/data").exists());
            fs::remove_file(dll).unwrap();
        }
    }

    #[test]
    fn json_tells_what_to_verify() {
        let w = World::new();
        let dll = w.home.join("Desktop/y.dll");
        write(&dll, 10);
        let secret = w.home.join(".ssh/id");
        write(&secret, 10);
        let plan = CleanPlan::build(vec![item(&dll), item(&secret)], Origin::User, &w.guard);
        let json = serde_json::to_value(plan.summary()).unwrap();
        let refused = json["refused"].as_array().unwrap();
        let of = |path: &Path| {
            refused
                .iter()
                .find(|r| r["label"] == path.display().to_string())
                .unwrap()
        };
        assert_eq!(of(&dll)["verify"]["count"], 1);
        let example = of(&dll)["verify"]["examples"][0].as_str().unwrap();
        assert_eq!(Path::new(example), dll);
        assert_eq!(of(&dll)["reason"]["kind"], "needsVerification");
        assert!(of(&secret)["verify"].is_null());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_named_like_one_is_only_a_link() {
        let w = World::new();
        let folder = w.home.join("Desktop/links");
        write(&folder.join("a.txt"), 10);
        std::os::unix::fs::symlink("/nowhere", folder.join("x.dll")).unwrap();
        assert_eq!(w.approve(&folder, Origin::User), Ok(()));
    }
}

#[cfg(not(windows))]
mod trash {
    use super::*;

    fn empty_trash() -> Item {
        Item {
            label: "Empty the trash".into(),
            action: Action::Provider {
                op: ProviderOp::EmptyTrash,
            },
            size: 1,
            files: 1,
            newest_mtime: None,
            risk: Risk::Review,
            permanent: true,
            rule_id: "common.trash".into(),
            category: Category::Trash,
        }
    }

    #[test]
    fn a_trash_with_a_dll_is_not_emptied() {
        let w = World::new();
        let dll = w.root.join("trash/old/deep/X.DLL");
        write(&dll, 10);
        let mut plan = CleanPlan::build(vec![empty_trash()], Origin::Rule, &w.guard);
        assert!(plan.is_empty());
        assert_eq!(plan.refused()[0].verify.as_ref().unwrap().count, 1);
        assert_eq!(plan.force(&w.guard), 0);
        assert_eq!(plan.refused().len(), 1);
        assert!(dll.exists());
    }

    #[test]
    fn a_dll_trashed_after_the_preview_stops_the_emptying() {
        let w = World::new();
        write(&w.root.join("trash/a.txt"), 10);
        let plan = CleanPlan::build(vec![empty_trash()], Origin::Rule, &w.guard);
        assert_eq!(plan.entries().len(), 1);
        write(&w.root.join("trash/b.sys"), 10);
        let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
        assert_eq!(report.skipped, 1, "{:?}", report.results);
        assert!(w.root.join("trash/a.txt").exists());
        assert!(w.root.join("trash/b.sys").exists());
    }

    #[test]
    fn the_trash_is_emptied_before_anything_else() {
        let w = World::new();
        write(&w.root.join("trash/a.txt"), 10);
        let big = w.home.join("Library/Caches/big");
        write(&big, 500_000);
        let plan = CleanPlan::build(vec![item(&big), empty_trash()], Origin::Rule, &w.guard);
        assert_eq!(plan.entries()[0].path(), Some(big.as_path()));
        let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
        assert_eq!(report.cleaned, 2, "{:?}", report.results);
        assert_eq!(report.results[0].rule_id, "common.trash");
        assert!(!w.root.join("trash/a.txt").exists());
        assert!(w.root.join("trash").exists());
    }
}

/// The app shows refusals in Italian: the messages the guard really produces are translated
/// here like `tb` in `app/src/lib/i18n.svelte.ts` does, with the texts of `i18n/it.ts`.
mod italian {
    use super::*;
    use regex::{Captures, Regex};

    struct Italian {
        exact: Vec<(String, String)>,
        patterns: Vec<(Regex, String)>,
    }

    impl Italian {
        /// `None` when the core crate is built on its own, without the app.
        fn load() -> Option<Italian> {
            let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/src/lib/i18n/it.ts");
            let source = fs::read_to_string(file).ok()?.replace("\r\n", "\n");
            let text = r#""((?:[^"\\]|\\.)*)""#;
            let entry = Regex::new(&format!(r"(?m)^  (?:{text}|(\w+)):\s+{text},$")).unwrap();
            let pattern = Regex::new(&format!(r"(?m)^  \[/(.+)/, {text}\],$")).unwrap();
            let exact = entry
                .captures_iter(&source)
                .map(|c| {
                    let key = c.get(1).or(c.get(2)).unwrap().as_str();
                    (key.to_string(), c[3].to_string())
                })
                .collect();
            let patterns = pattern
                .captures_iter(&source)
                .map(|c| (Regex::new(&c[1]).unwrap(), c[2].to_string()))
                .collect();
            Some(Italian { exact, patterns })
        }

        /// The translation, or `None` when there is none.
        fn translate(&self, text: &str) -> Option<String> {
            if let Some((_, italian)) = self.exact.iter().find(|(english, _)| english == text) {
                return Some(italian.clone());
            }
            let (pattern, italian) = self.patterns.iter().find(|(p, _)| p.is_match(text))?;
            let groups = pattern.captures(text)?;
            let part = Regex::new(r"\$(\d)").unwrap();
            let fill = |c: &Captures| {
                let group = &groups[c[1].parse::<usize>().unwrap()];
                self.translate(group).unwrap_or_else(|| group.to_string())
            };
            Some(part.replace_all(italian, fill).into_owned())
        }
    }

    /// Fails to compile when a reason is added: produce its message in `messages` too.
    fn kind(refusal: &Refusal) -> usize {
        match refusal {
            Refusal::InvalidPath => 0,
            Refusal::Missing => 1,
            Refusal::Protected { .. } => 2,
            Refusal::KeyFolder => 3,
            Refusal::OtherUser => 4,
            Refusal::AppData => 5,
            Refusal::OutsideHome => 6,
            Refusal::Git { .. } => 7,
            Refusal::NeedsVerification { .. } => 8,
            Refusal::MountPoint => 9,
            Refusal::Unreadable { .. } => 10,
            Refusal::CloudOnly => 11,
            Refusal::Changed => 12,
            Refusal::UserProtected { .. } => 13,
            Refusal::ContainsMount { .. } => 14,
            Refusal::App { .. } => 15,
            Refusal::Search { .. } => 16,
        }
    }
    const KINDS: usize = 17;

    /// Every text in the `reasons` module of a source file, so that a new one cannot be
    /// forgotten here.
    fn reasons(source: &str, refusal: impl Fn(String) -> Refusal) -> Vec<Refusal> {
        let source = source.replace("\r\n", "\n");
        let start = source.find("mod reasons {").unwrap();
        let module = &source[start..start + source[start..].find("\n}").unwrap()];
        let text = Regex::new(r#"(?s)pub const \w+: &str =\s+"([^"]+)";"#).unwrap();
        let reasons: Vec<Refusal> = text
            .captures_iter(module)
            .map(|c| refusal(c[1].to_string()))
            .collect();
        assert_eq!(reasons.len(), module.matches("pub const").count());
        reasons
    }

    fn app_reasons() -> Vec<Refusal> {
        reasons(include_str!("../src/apps/mod.rs"), |reason| Refusal::App {
            reason,
        })
    }

    fn search_reasons() -> Vec<Refusal> {
        reasons(include_str!("../src/clean/claim.rs"), |reason| {
            Refusal::Search {
                reason: reason.leak(),
            }
        })
    }

    /// Every reason, with the details the guard gives it.
    fn refusals(w: &World) -> Vec<Refusal> {
        let home = |path: &str| w.home.join(path);
        for file in [
            ".ssh/id",
            "Library/x",
            "Desktop/Old.photoslibrary/db",
            "Desktop/Keychains/k",
            "Desktop/nested/a (1)/Old.photoslibrary/db",
            "Desktop/nested-keys/Keychains/k",
            "Desktop/projects/important/a",
            "Desktop/repo/.git/HEAD",
            "Desktop/repo/work.txt",
            "Desktop/outer/repo/.git/HEAD",
            "Desktop/one.dll",
            "Desktop/two/a.dll",
            "Desktop/two/b.sys",
            "Desktop/draft",
        ] {
            write(&home(file), 10);
        }
        write(&w.root.join("sys/kernel"), 10);
        write(&w.root.join("home/other/file"), 10);
        write(&w.root.join("elsewhere/file"), 10);
        let user = |path: PathBuf| w.approve(&path, Origin::User).unwrap_err();
        let inside = |contents: Contents| check_contents(&contents, Origin::Rule).unwrap_err();
        let before = fingerprint(&home("Desktop/draft")).unwrap();
        write(&home("Desktop/draft"), 99);
        vec![
            user(PathBuf::from("relative")),
            user(home("Desktop/missing")),
            user(w.root.join("sys/kernel")),
            user(home(".ssh/id")),
            user(home("Desktop/Old.photoslibrary")),
            user(home("Desktop/Keychains")),
            user(home("Desktop/nested")),
            user(home("Desktop/nested-keys")),
            user(home("Desktop")),
            user(w.root.join("home/other/file")),
            user(home("Library/x")),
            w.approve(&w.root.join("elsewhere/file"), Origin::Rule)
                .unwrap_err(),
            user(home("Desktop/repo")),
            user(home("Desktop/repo/.git")),
            user(home("Desktop/repo/work.txt")),
            user(home("Desktop/outer")),
            user(home("Desktop/one.dll")),
            user(home("Desktop/two")),
            inside(Contents {
                mount: Some("/x".into()),
                ..Contents::default()
            }),
            inside(Contents {
                unreadable: Some("/x/my library".into()),
                ..Contents::default()
            }),
            inside(Contents {
                cloud_only: Some("/x".into()),
                ..Contents::default()
            }),
            w.guard
                .approve(&home("Desktop/draft"), Some(&before), Origin::User)
                .unwrap_err(),
            user(home("Desktop/projects/important/a")),
            // Given for a disk itself, which a test cannot mount.
            Refusal::MountPoint,
        ]
    }

    #[test]
    fn every_refusal_has_an_italian_translation() {
        let Some(italian) = Italian::load() else {
            return;
        };
        let w = World::new();
        let mut refusals = refusals(&w);
        refusals.extend(app_reasons());
        refusals.extend(search_reasons());
        let mut kinds: Vec<usize> = refusals.iter().map(kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        assert_eq!(kinds, (0..KINDS).collect::<Vec<_>>(), "a reason is missing");
        for refusal in &refusals {
            let message = refusal.to_string();
            let translated = italian.translate(&message);
            assert!(translated.is_some(), "no Italian for {message:?}");
            // The details inside a message are texts of their own.
            let detail = match refusal {
                Refusal::Protected { what } => what,
                Refusal::Git { detail } => detail,
                _ => continue,
            };
            assert!(
                italian.translate(detail).is_some(),
                "no Italian for the detail {detail:?}"
            );
        }
        // Details inside details, and paths left as they are.
        for (english, expected) in [
            (
                "protected: contains .photoslibrary library (/a (1)/x.photoslibrary)",
                "protetto: contiene: libreria .photoslibrary (/a (1)/x.photoslibrary)",
            ),
            (
                "protected: contains keychains (/a/Keychains)",
                "protetto: contiene: portachiavi (/a/Keychains)",
            ),
            (
                "cannot be read, so it cannot be checked: /x/my library",
                "non è leggibile, quindi non si può controllare: /x/my library",
            ),
            ("Empty the trash (1 item)", "Svuota il Cestino (1 elemento)"),
            (
                "Empty the trash (2 items)",
                "Svuota il Cestino (2 elementi)",
            ),
        ] {
            assert_eq!(italian.translate(english).as_deref(), Some(expected));
        }
    }

    /// The texts of the Memory page and of the space map, read from their sources so that a new
    /// one cannot be forgotten.
    #[test]
    fn memory_and_space_map_texts_have_an_italian_translation() {
        let Some(italian) = Italian::load() else {
            return;
        };
        let memory = include_str!("../src/memory.rs").replace("\r\n", "\n");
        let memory = memory.split("#[cfg(test)]").next().unwrap();
        let errors = memory.matches("Error::InvalidInput(").count();
        let error = Regex::new(r#"Error::InvalidInput\(\s*(?:format!\(\s*)?"([^"]+)""#).unwrap();
        let notes = Regex::new(r#"Some\("([^"]+)"(?:\.into\(\))?\)"#).unwrap();
        let mut texts: Vec<String> = Vec::new();
        texts.extend(error.captures_iter(memory).map(|c| c[1].to_string()));
        assert_eq!(texts.len(), errors, "an error is written in another way");
        let before = texts.len();
        texts.extend(notes.captures_iter(memory).map(|c| c[1].to_string()));
        assert!(texts.len() >= before + 5, "the notes were not found");

        let scan = Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/src-tauri/src/commands");
        let scan = fs::read_to_string(scan.join("scan.rs")).unwrap();
        let label = Regex::new(r#"name: (?:format!\()?"([^"]+)"(?:\.into\(\)|, )"#).unwrap();
        let before = texts.len();
        texts.extend(label.captures_iter(&scan).map(|c| c[1].to_string()));
        assert!(texts.len() >= before + 2, "the labels were not found");

        // A number fits every placeholder: a name, a count or a note.
        let placeholder = Regex::new(r"\{\w*\}").unwrap();
        for text in &texts {
            let message = placeholder.replace_all(text, "7");
            assert!(
                italian.translate(&message).is_some(),
                "no Italian for {message:?}"
            );
        }
        assert_eq!(
            italian
                .translate("Finder cannot be quit from Spacerise: Part of the system")
                .as_deref(),
            Some("Spacerise non può chiudere Finder: Parte del sistema")
        );
    }
}

mod contents {
    use super::*;

    #[test]
    fn nested_libraries_and_keychains_are_refused_for_good() {
        let w = World::new();
        for inside in [
            "Old.photoslibrary/db",
            "x/login.KEYCHAIN-DB",
            "x/Keychains/k",
        ] {
            let folder = w.home.join("Desktop/backup");
            write(&folder.join(inside), 10);
            for origin in [Origin::User, Origin::Rule] {
                let refusal = w
                    .guard
                    .approve_with(&folder, None, origin, true)
                    .unwrap_err();
                assert!(matches!(refusal, Refusal::Protected { .. }), "{inside}");
            }
            fs::remove_dir_all(&folder).unwrap();
        }
    }

    #[test]
    fn mounts_and_cloud_files_inside_are_refused() {
        // Neither can be created in a test: check the decision on what the walk reports.
        let inside = || Some(PathBuf::from("/x"));
        let mount = Contents {
            mount: inside(),
            ..Contents::default()
        };
        assert_eq!(
            check_contents(&mount, Origin::Rule),
            Err(Refusal::ContainsMount {
                folder: "/x".into()
            })
        );
        let cloud = Contents {
            cloud_only: inside(),
            ..Contents::default()
        };
        let refusal = check_contents(&cloud, Origin::Rule).unwrap_err();
        assert_eq!(refusal, Refusal::CloudOnly);
        assert!(refusal.overridable());
        let refusal = check_contents(&mount, Origin::Rule).unwrap_err();
        assert!(!refusal.overridable());
        assert!(refusal.to_string().contains("mounted inside"));
    }

    #[test]
    fn a_repository_inside_an_ignored_folder_is_refused_when_picked_by_hand() {
        let w = World::new();
        let project = w.home.join("Desktop/project");
        fs::create_dir_all(project.join(".git")).unwrap();
        fs::write(project.join(".gitignore"), "scratch/\n").unwrap();
        fs::create_dir_all(project.join("scratch/clone/.git")).unwrap();
        write(&project.join("scratch/clone/work.rs"), 10);
        let refusal = w
            .approve(&project.join("scratch"), Origin::User)
            .unwrap_err();
        assert!(matches!(refusal, Refusal::Git { .. }) && refusal.overridable());
        assert_eq!(w.approve(&project.join("scratch"), Origin::Rule), Ok(()));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_inside_is_refused_for_good() {
        use std::os::unix::fs::PermissionsExt;
        let w = World::new();
        let folder = w.home.join("Desktop/stuff");
        let locked = folder.join("locked");
        write(&locked.join("x.dll"), 10);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let readable_anyway = fs::read_dir(&locked).is_ok(); // running as root
        let result = w.guard.approve_with(&folder, None, Origin::User, true);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        if !readable_anyway {
            assert!(
                matches!(result, Err(Refusal::Unreadable { .. })),
                "{result:?}"
            );
        }
    }
}

mod changed {
    use super::*;

    /// Builds a plan, changes a deep file (the folder's own date stays the same), cleans.
    fn clean_after_change(risk: Risk, origin: Origin, bytes: usize) -> (usize, bool) {
        let w = World::new();
        let folder = w.home.join("Desktop/out");
        write(&folder.join("a/b/data"), 100);
        let plan = CleanPlan::build(vec![risky_item(&folder, risk)], origin, &w.guard);
        assert_eq!(plan.entries()[0].item().files, 1);
        write(&folder.join("a/b/data"), bytes);
        let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
        (report.cleaned, folder.exists())
    }

    #[test]
    fn deep_changes_are_noticed_except_in_safe_caches() {
        for (risk, origin) in [
            (Risk::Review, Origin::User),
            (Risk::Safe, Origin::User),
            (Risk::Review, Origin::Rule),
            (Risk::Caution, Origin::Rule),
        ] {
            assert_eq!(clean_after_change(risk, origin, 200), (0, true), "{risk:?}");
        }
        assert_eq!(
            clean_after_change(Risk::Safe, Origin::Rule, 200),
            (1, false)
        );
    }

    #[test]
    fn a_new_date_alone_counts_as_a_change() {
        let w = World::new();
        let folder = w.home.join("Desktop/out");
        let file = folder.join("a/data");
        write(&file, 100);
        let plan = CleanPlan::build(vec![item(&folder)], Origin::User, &w.guard);
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
        assert_eq!(report.skipped, 1);
        assert!(file.exists());
    }

    #[test]
    fn unchanged_items_are_cleaned() {
        let w = World::new();
        let folder = w.home.join("Desktop/out");
        write(&folder.join("a/data"), 100);
        let items = items_for_paths(&[folder.clone(), w.home.join("nope")], &CancelToken::new());
        assert_eq!(items.len(), 1);
        let plan = CleanPlan::build(items, Origin::User, &w.guard);
        assert_eq!(plan.entries()[0].item().files, 1);
        assert!(plan.summary().total_bytes >= 100);
        let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
        assert_eq!(report.cleaned, 1, "{:?}", report.results);
    }
}

#[cfg(unix)]
#[test]
fn a_trailing_slash_on_a_link_never_reaches_its_target() {
    let w = World::new();
    let target = w.root.join("elsewhere/precious");
    write(&target.join("photo.jpg"), 10);
    let link = w.home.join("Desktop/link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    for ending in ["/", "//", "/."] {
        let given = PathBuf::from(format!("{}{ending}", link.display()));
        let approved = w.guard.approve(&given, None, Origin::User).unwrap();
        assert_eq!(approved.path().as_os_str(), link.as_os_str());
    }
    let given = PathBuf::from(format!("{}/", link.display()));
    let items = items_for_paths(&[given], &CancelToken::new());
    let plan = CleanPlan::build(items, Origin::User, &w.guard);
    let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
    assert_eq!(report.cleaned, 1, "{:?}", report.results);
    assert!(fs::symlink_metadata(&link).is_err());
    assert!(target.join("photo.jpg").exists());
}

#[test]
fn a_child_of_a_refused_folder_is_checked_on_its_own() {
    let w = World::new();
    let parent = w.home.join("Desktop/mixed");
    write(&parent.join("lib/login.keychain-db"), 10);
    let child = parent.join("big.bin");
    write(&child, 10);
    let secret = w.home.join(".ssh/id");
    write(&secret, 10);
    let items = vec![
        item(&child),
        item(&parent),
        item(&secret),
        item(&w.home.join(".ssh")),
    ];
    let plan = CleanPlan::build(items, Origin::User, &w.guard);
    assert_eq!(plan.entries().len(), 1);
    assert_eq!(plan.entries()[0].path(), Some(child.as_path()));
    assert_eq!(plan.refused().len(), 3);
}

#[test]
fn a_forced_folder_takes_in_its_children() {
    let w = World::new();
    let parent = w.home.join("Desktop/stuff");
    fs::create_dir_all(parent.join("repo/.git")).unwrap();
    let child = parent.join("big.bin");
    write(&child, 10);
    let mut plan = CleanPlan::build(vec![item(&child), item(&parent)], Origin::User, &w.guard);
    assert_eq!(plan.entries().len(), 1);
    assert_eq!(plan.refused().len(), 1);
    assert_eq!(plan.force(&w.guard), 1);
    assert_eq!(plan.entries().len(), 1);
    assert_eq!(plan.entries()[0].path(), Some(parent.as_path()));
    let report = execute(&plan, PERMANENT, &w.guard, &CancelToken::new(), |_| {});
    assert_eq!((report.cleaned, report.skipped), (1, 0));
}

#[test]
fn command_line_credentials_are_protected_on_every_os() {
    let guard = SafetyGuard::for_current_user().unwrap();
    let home = spacerise_core::paths::home_dir().unwrap();
    for name in [
        ".ssh",
        ".gnupg",
        ".aws",
        ".kube",
        ".azure",
        ".docker",
        ".npmrc",
        ".git-credentials",
    ] {
        assert!(guard.config().secrets.contains(&home.join(name)), "{name}");
    }
}

mod temp_folder {
    use super::*;

    fn guard_with_temp(w: &World, temp: &Path) -> SafetyGuard {
        SafetyGuard::new(GuardConfig {
            rule_roots: vec![temp.to_path_buf()],
            ..w.guard.config().clone()
        })
    }

    #[test]
    fn the_temp_folder_itself_stays() {
        let w = World::new();
        write(&w.root.join("tmp/x"), 10);
        for origin in [Origin::User, Origin::Rule] {
            let result = w.approve(&w.root.join("tmp"), origin);
            assert_eq!(result, Err(Refusal::KeyFolder));
        }
        assert_eq!(w.approve(&w.root.join("tmp/x"), Origin::User), Ok(()));
    }

    #[test]
    fn a_drive_or_key_folder_is_no_temp_folder() {
        let w = World::new();
        let drive = w.root.ancestors().last().unwrap().to_path_buf();
        for temp in [
            drive,
            w.root.clone(),
            w.root.join("home"),
            w.home.clone(),
            w.home.join("Desktop"),
            w.home.join("Library"),
            w.root.join("sys"),
        ] {
            let guard = guard_with_temp(&w, &temp);
            assert!(guard.config().rule_roots.is_empty(), "{}", temp.display());
            assert!(!guard.is_usable_temp(&temp));
        }
        // With the whole disk as temp folder, system files would have been fair game.
        let guard = guard_with_temp(&w, &w.root);
        let system = w.root.join("sys/kernel");
        write(&system, 10);
        assert!(guard.approve(&system, None, Origin::Rule).is_err());
        assert!(w.guard.is_usable_temp(&w.root.join("tmp")));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_shared_temp_folder_still_works() {
        let config = GuardConfig {
            home: "/home/nobody-here".into(),
            key_folders: vec!["/".into(), "/tmp".into()],
            rule_roots: vec!["/tmp".into()],
            ..GuardConfig::default()
        };
        assert_eq!(SafetyGuard::new(config).config().rule_roots.len(), 1);
    }
}

#[test]
fn a_home_inside_a_system_folder_can_be_cleaned() {
    // Fedora Silverblue: `/home` is a link to `/var/home`.
    let w = World::new();
    let home = w.root.join("var/home/me");
    let config = GuardConfig {
        home: home.clone(),
        system: vec![w.root.join("var")],
        key_folders: vec![home.clone()],
        secrets: vec![home.join(".ssh")],
        ..GuardConfig::default()
    };
    for path in [
        "var/home/me/a",
        "var/home/me/.ssh/k",
        "var/lib/x",
        "var/home/you/a",
    ] {
        write(&w.root.join(path), 10);
    }
    let guard = SafetyGuard::new(config);
    let ok = |path: &str| {
        guard
            .approve(&w.root.join(path), None, Origin::User)
            .is_ok()
    };
    assert!(ok("var/home/me/a"));
    assert!(!ok("var/home/me/.ssh/k"));
    assert!(!ok("var/lib/x"));
    assert!(!ok("var/home/you/a"));
    assert!(!ok("var/home/me"));
    assert!(!ok("var"));
}

#[test]
fn a_selected_folder_with_dlls_keeps_everything_in_it() {
    let w = World::new();
    let parent = w.home.join("Desktop/mixed");
    write(&parent.join("lib/x.dll"), 10);
    let child = parent.join("sub/big.bin");
    write(&child, 10);
    let plan = CleanPlan::build(vec![item(&child), item(&parent)], Origin::User, &w.guard);
    assert!(plan.is_empty());
    assert_eq!(plan.refused().len(), 2, "the child is listed too");
    assert!(plan.refused().iter().all(|r| r.verify.is_some()));
    // Picked alone, the file is the user's own choice.
    let plan = CleanPlan::build(vec![item(&child)], Origin::User, &w.guard);
    assert_eq!(plan.entries().len(), 1);
}

#[cfg(unix)]
#[test]
fn every_meaning_of_a_protected_path_is_protected() {
    use std::os::unix::fs::symlink;
    let w = World::new();
    let desk = w.home.join("Desktop");
    for file in ["data/p/a", "keep/a", "disk/keep/a", "free/a"] {
        write(&desk.join(file), 10);
    }
    symlink(desk.join("data"), desk.join("cur")).unwrap();
    // The folder this leads to is missing, for example on an unplugged disk.
    symlink(desk.join("disk/gone"), desk.join("away")).unwrap();
    let guard = SafetyGuard::new(GuardConfig {
        user_protected: vec![desk.join("cur/p"), desk.join("away/../keep")],
        ..w.guard.config().clone()
    });
    let refused = |path: &str| {
        matches!(
            guard.approve_with(&desk.join(path), None, Origin::User, true),
            Err(Refusal::UserProtected { .. })
        )
    };
    for path in ["cur/p", "data/p", "data/p/a", "data", "keep", "disk/keep/a"] {
        assert!(refused(path), "{path}");
    }
    assert!(!refused("free"));
}

/// Some macOS paths name a file without going through its folders.
#[cfg(target_os = "macos")]
#[test]
fn special_macos_paths_are_refused() {
    use std::os::unix::fs::MetadataExt;
    let w = World::new();
    let file = w.home.join("Desktop/a.txt");
    write(&file, 10);
    assert_eq!(w.approve(&file, Origin::User), Ok(()));
    let md = fs::metadata(&file).unwrap();
    let by_id = format!("{}/{}", md.dev(), md.ino());
    let shown = file.display();
    for top in ["", "/System/Volumes/Data", "/system/volumes/DATA"] {
        for path in [
            format!("{top}/.vol/{by_id}"),
            format!("{top}/.VOL/{by_id}"),
            format!("{top}/.nofollow{shown}"),
            format!("{top}/.NoFollow{shown}"),
            format!("{top}/.resolve/1{shown}"),
        ] {
            let refusal = w
                .guard
                .approve_with(Path::new(&path), None, Origin::User, true)
                .unwrap_err();
            assert!(matches!(refusal, Refusal::Protected { .. }), "{path}");
        }
    }
    // A link into one is no way around.
    let link = w.home.join("Desktop/link");
    std::os::unix::fs::symlink("/.nofollow", &link).unwrap();
    let through = PathBuf::from(format!("{}{shown}", link.display()));
    assert!(w.approve(&through, Origin::User).is_err());
    assert!(file.exists());
}

/// The usual macOS file system takes `ſ` for `s`: the name typed is not the one on disk.
#[cfg(target_os = "macos")]
#[test]
fn the_name_on_disk_counts_not_only_the_one_typed() {
    let w = World::new();
    let desk = w.home.join("Desktop");
    write(&desk.join("driver.sys"), 10);
    write(&desk.join("Old.photoslibrary/db"), 10);
    let typed = desk.join("driver.\u{17f}y\u{17f}");
    if !typed.exists() {
        return; // a case-sensitive disk
    }
    needs_verification(w.approve(&typed, Origin::User));
    assert!(matches!(
        w.approve(&desk.join("Old.photo\u{17f}library"), Origin::User),
        Err(Refusal::Protected { .. })
    ));
}
