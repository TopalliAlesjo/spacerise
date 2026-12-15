//! Safety tests: protected list, symlinks, git, change detection, dry run, permanent mode.
//! Everything happens inside a fake file-system layout in a temp folder.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use spacerise_core::analyze::{Action, Item};
use spacerise_core::clean::journal::Journal;
use spacerise_core::clean::{CleanOptions, CleanPlan, Mode, Outcome, execute};
use spacerise_core::providers::ProviderOp;
use spacerise_core::rules::{Category, Risk};
use spacerise_core::safety::{GuardConfig, Origin, Refusal, SafetyGuard};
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
    // Without confirmation the provider is never called.
    let report = execute(&plan, options, &w.guard, &CancelToken::new(), |_| {});
    assert_eq!(report.skipped, 1);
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
