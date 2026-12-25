//! Uninstalling fake apps from a fake `/Applications`, with a fake trash.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::*;
use crate::apps::{AppFolders, find_apps, list_apps, plan_uninstall};
use crate::clean::{
    CleanOptions, CleanPlan, CleanReport, Mode, execute, items_for_paths, journal::Journal,
    restore::restore, trashed::fake_trash,
};
use crate::safety::GuardConfig;

const ID: &str = "com.vendor.Editor";

/// `<root>/Applications` is a system folder, `<root>/home/me` the user's home.
struct World {
    _dir: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    guard: SafetyGuard,
}

impl Drop for World {
    fn drop(&mut self) {
        fake_trash::set(None);
        fake_spotlight::set(None);
    }
}

/// Stands in for Spotlight, one per test. Tests that set nothing do not ask it.
pub(super) mod fake_spotlight {
    use super::Listed;
    use std::cell::RefCell;

    type Answer = Option<Vec<Listed>>;

    thread_local! {
        static ANSWER: RefCell<Option<Answer>> = const { RefCell::new(None) };
    }

    /// `Some(None)` is a Spotlight that does not answer.
    pub(crate) fn set(answer: Option<Answer>) {
        ANSWER.set(answer);
    }

    pub(crate) fn answer() -> Option<Answer> {
        ANSWER.with_borrow(Clone::clone)
    }
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let home = root.join("home/me");
        for d in [
            "home/me/Applications",
            "home/me/Library",
            "Applications",
            "trash",
        ] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fake_trash::set(Some(root.join("trash")));
        let guard = SafetyGuard::new(GuardConfig {
            home: home.clone(),
            system: vec![root.join("Applications")],
            key_folders: vec![home.clone()],
            app_data: vec![home.join("Library")],
            trash: vec![root.join("trash")],
            user_protected: vec![
                root.join("Applications/Kept.app"),
                home.join("Library/Logs"),
            ],
            apps: AppFolders {
                folders: vec![root.join("Applications"), home.join("Applications")],
                whole_system: false,
            },
            ..GuardConfig::default()
        });
        World {
            _dir: dir,
            root,
            home,
            guard,
        }
    }

    fn app(&self, name: &str, id: &str) -> PathBuf {
        let path = self.root.join("Applications").join(name);
        bundle(&path, id);
        path
    }

    fn data(&self, path: &str) -> PathBuf {
        let path = self.home.join("Library").join(path);
        write(&path.join("file"), "data");
        path
    }

    fn list(&self) -> Vec<AppEntry> {
        list_apps(&self.guard, &CancelToken::new()).unwrap()
    }

    fn entry(&self, name: &str) -> AppEntry {
        self.list().into_iter().find(|a| a.name == name).unwrap()
    }

    fn plan(&self, id: &str) -> CleanPlan {
        plan_uninstall(id, true, &self.guard).unwrap()
    }

    fn run(&self, plan: &CleanPlan, mode: Mode) -> CleanReport {
        let options = CleanOptions {
            mode,
            confirm_permanent: true,
        };
        execute(plan, options, &self.guard, &CancelToken::new(), |_| {})
    }

    fn trashed(&self) -> usize {
        fs::read_dir(self.root.join("trash")).unwrap().count()
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn info(id: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
         <key>CFBundleIdentifier</key><string>{id}</string>\
         <key>CFBundleShortVersionString</key><string>1.2</string></dict></plist>"
    )
}

fn bundle(path: &Path, id: &str) {
    write(&path.join("Contents/Info.plist"), &info(id));
    write(&path.join("Contents/MacOS/main"), "program");
}

/// The reason in the list and in the plan are the same, and nothing would be cleaned.
fn assert_stays(w: &World, name: &str, reason: &str) {
    let entry = w.entry(name);
    assert_eq!(entry.removal, Removal::None, "{entry:?}");
    assert_eq!(entry.reason.as_deref(), Some(reason));
    let mut plan = w.plan(&entry.id);
    assert_eq!(plan.force(&w.guard), 0);
    assert!(plan.is_empty());
    assert_eq!(plan.refused()[0].message, reason);
    assert!(plan.refused().iter().all(|r| !r.overridable));
}

#[test]
fn an_app_goes_with_exactly_its_own_data() {
    let w = World::new();
    let app = w.app("Editor.app", ID);
    w.app("Viewer.app", "com.vendor.Viewer");
    let preferences = w.home.join("Library/Preferences/com.vendor.Editor.plist");
    write(&preferences, "x");
    let own = [
        w.data("Containers/com.vendor.Editor"),
        w.data("Application Support/com.vendor.Editor"),
        w.data("Saved Application State/com.vendor.Editor.savedState"),
        preferences,
    ];
    let others = [
        w.data("Containers/com.vendor.Viewer"),
        w.data("Application Support/com.vendor.EditorPro"),
        w.data("Application Support/com.vendor.shared"),
        w.data("Application Support/Vendor"),
        w.data("Application Support/Editor"),
        w.data("Group Containers/group.com.vendor.Editor"),
        w.data("Group Containers/com.vendor.Editor"),
    ];
    let entry = w.entry("Editor");
    assert_eq!((entry.id.as_str(), entry.removal), (ID, Removal::Trash));
    assert_eq!(entry.version.as_deref(), Some("1.2"));
    assert_eq!(entry.data.len(), own.len());
    assert!(entry.size > 0 && entry.data_size > 0);

    let without_data = plan_uninstall(ID, false, &w.guard).unwrap();
    assert_eq!(without_data.entries().len(), 1);

    let plan = w.plan(ID);
    assert!(plan.refused().is_empty(), "{:?}", plan.refused());
    let summary = plan.summary();
    assert!(summary.trash_only && summary.permanent_bytes == 0);
    let report = w.run(&plan, Mode::Trash);
    assert_eq!(
        (report.cleaned, report.failed, report.skipped),
        (5, 0, 0),
        "{report:?}"
    );
    assert_eq!(report.results[0].path.as_deref(), Some(app.as_path()));
    assert!(own.iter().chain([&app]).all(|p| !p.exists()));
    assert!(others.iter().all(|p| p.join("file").exists()));
    assert_eq!(w.trashed(), 5);
}

#[test]
fn data_that_another_app_may_use_stays() {
    for other in [
        ID,
        "COM.vendor.editor",
        "com.vendor.Editor.Helper",
        "com.vendor.Editor.x.y",
    ] {
        let w = World::new();
        w.app("Editor.app", ID);
        bundle(&w.home.join("Applications/Tools/Other.app"), other);
        w.data("Application Support/com.vendor.Editor");
        for name in ["Editor", "Other"] {
            let entry = w.entry(name);
            assert!(entry.data.is_empty(), "{other}: {entry:?}");
        }
        // A copy still has an id of its own.
        let ids: Vec<String> = w.list().into_iter().map(|a| a.id).collect();
        assert_ne!(ids[0], ids[1]);
        let plan = w.plan(&w.entry("Editor").id);
        assert_eq!(plan.entries().len(), 1);
    }
}

#[test]
fn without_spotlight_the_data_stays_and_says_why() {
    let listed = |path: &Path| (path.to_path_buf(), Some(ID.to_string()), None);
    for what in ["fails", "does not list the app", "answers"] {
        let w = World::new();
        let app = w.app("Editor.app", ID);
        let data = w.data("Caches/com.vendor.Editor");
        fake_spotlight::set(Some(match what {
            "fails" => None,
            "answers" => Some(vec![listed(&app)]),
            _ => Some(vec![("/x/Other.app".into(), None, None)]),
        }));
        let (entry, plan) = (w.entry("Editor"), w.plan(ID));
        assert_eq!(entry.removal, Removal::Trash);
        if what == "answers" {
            assert_eq!((entry.data.len(), entry.data_reason), (1, None));
            assert_eq!((plan.entries().len(), plan.refused().len()), (2, 0));
            // It stops answering after the preview.
            fake_spotlight::set(Some(None));
            let report = w.run(&plan, Mode::Trash);
            assert_eq!((report.cleaned, report.skipped), (0, 2), "{report:?}");
            assert!(app.exists() && data.exists());
            continue;
        }
        assert!(entry.data.is_empty() && entry.data_size == 0, "{what}");
        assert_eq!(entry.data_reason.as_deref(), Some(reasons::DATA_UNSURE));
        assert_eq!((plan.entries().len(), plan.refused().len()), (1, 1));
        assert_eq!(plan.refused()[0].message, reasons::DATA_UNSURE);
        assert_eq!(plan.refused()[0].path.as_ref(), Some(&data));
        assert_eq!(w.run(&plan, Mode::Trash).cleaned, 1);
        assert!(!app.exists() && data.exists(), "{what}");
        // Leaving the data was the user's choice: nothing to explain.
        let app = w.app("Editor.app", ID);
        let plan = plan_uninstall(ID, false, &w.guard).unwrap();
        assert!(plan.refused().is_empty() && app.exists());
    }
}

#[test]
fn copies_deep_in_the_app_folders_count() {
    for place in [
        "Applications/a/b/Copy.app",
        "Applications/a/b/c/d/Copy.app",
        "Applications/Suite.app/Contents/Applications/Copy.app",
        "Applications/a/Suite.app/Contents/Library/LoginItems/Copy.app",
    ] {
        let w = World::new();
        w.app("Editor.app", ID);
        bundle(&w.root.join(place), ID);
        w.data("Caches/com.vendor.Editor");
        assert!(w.entry("Editor").data.is_empty(), "{place}");
        assert_eq!(w.plan(ID).entries().len(), 1, "{place}");
    }
}

#[test]
fn copies_that_spotlight_knows_count() {
    let w = World::new();
    let app = w.app("Editor.app", ID);
    w.data("Caches/com.vendor.Editor");
    let elsewhere = w.home.join("Documents/Tools/Editor.app");
    let listed = |path: &Path| (path.to_path_buf(), Some(ID.to_string()), None);
    fake_spotlight::set(Some(Some(vec![listed(&app), listed(&elsewhere)])));
    assert!(w.entry("Editor").data.is_empty());
}

/// Reading it must not end the program.
#[test]
fn an_app_with_a_deeply_nested_information_file_stays() {
    let w = World::new();
    let app = w.app("Broken.app", ID);
    let (open, close) = ("<array>".repeat(300_000), "</array>".repeat(300_000));
    let nested = format!("<key>x</key>{open}{close}</dict>");
    let text = info(ID).replace("</dict>", &nested);
    write(&app.join("Contents/Info.plist"), &text);
    assert_stays(&w, "Broken", reasons::NO_INFO);
}

#[test]
fn helpers_inside_the_app_do_not_count_as_others() {
    let w = World::new();
    let app = w.app("Editor.app", ID);
    bundle(
        &app.join("Contents/Helpers/Helper.app"),
        "com.vendor.Editor.Helper",
    );
    w.data("Caches/com.vendor.Editor");
    assert_eq!(w.list().len(), 1);
    assert_eq!(w.entry("Editor").data.len(), 1);
}

#[test]
fn an_id_can_not_be_a_trick() {
    let w = World::new();
    w.data("Caches/com.apple.Notes");
    w.data("Application Support/x");
    for (id, reason) in [
        ("com.apple.Notes", reasons::APPLE),
        ("COM.Apple.notes", reasons::APPLE),
        ("dev.spacerise.desktop", reasons::SPACERISE),
        ("com.vendor/../../Documents", reasons::NO_INFO),
        ("../../../Documents", reasons::NO_INFO),
        ("com..vendor", reasons::NO_INFO),
        ("com.vendor.Editor x", reasons::NO_INFO),
        ("", reasons::NO_INFO),
    ] {
        w.app("Trick.app", id);
        assert_stays(&w, "Trick", reason);
        assert!(w.entry("Trick").data.is_empty(), "{id}");
    }
    // Too short to name data, but the app itself is clear.
    w.app("Trick.app", "vendor");
    write(&w.home.join("Library/Caches/vendor/file"), "x");
    let entry = w.entry("Trick");
    assert_eq!((entry.removal, entry.data.len()), (Removal::Trash, 0));
}

#[test]
fn apps_without_readable_information_stay() {
    let w = World::new();
    let app = w.app("Broken.app", ID);
    let plist = app.join("Contents/Info.plist");
    w.data("Caches/com.vendor.Editor");
    write(&plist, "<plist><dict><key>CFBundleIdentifier");
    assert_stays(&w, "Broken", reasons::NO_INFO);
    fs::remove_file(&plist).unwrap();
    assert_stays(&w, "Broken", reasons::NO_INFO);
    // Reading a pipe would wait for ever.
    let made = std::process::Command::new("/usr/bin/mkfifo")
        .arg(&plist)
        .status();
    assert!(made.unwrap().success());
    assert_stays(&w, "Broken", reasons::NO_INFO);
}

#[test]
fn links_are_neither_listed_nor_accepted() {
    let w = World::new();
    let elsewhere = w.home.join("Projects/Real.app");
    bundle(&elsewhere, ID);
    let link = w.root.join("Applications/Link.app");
    std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
    std::os::unix::fs::symlink(w.home.join("Projects"), w.root.join("Applications/Folder"))
        .unwrap();
    // A data folder that is a link may lead to files of something else.
    fs::create_dir_all(w.home.join("Library/Caches")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, w.home.join("Library/Caches").join(ID)).unwrap();
    assert!(w.list().is_empty());
    for app in [link, w.root.join("Applications/Folder/Real.app")] {
        let scope = Scope {
            app: app.clone(),
            id: ID.into(),
            data: vec![w.home.join("Library/Caches").join(ID)],
            unsure: Vec::new(),
        };
        let refused = w.guard.approve_app(&app, None, &Arc::new(scope.clone()));
        assert_eq!(refused.unwrap_err(), refusal(reasons::NOT_PART));
        let refused = w
            .guard
            .approve_app(&scope.data[0], None, &Arc::new(scope.clone()));
        assert_eq!(refused.unwrap_err(), refusal(reasons::NOT_PART));
    }
}

#[test]
fn a_scope_can_not_open_anything_else() {
    let w = World::new();
    let app = w.app("Editor.app", ID);
    let other = w.app("Other.app", "com.other.App");
    let documents = w.home.join("Documents");
    write(&documents.join("file"), "x");
    let caches = w.data("Caches/com.other.App");
    // Even one that lists them wrongly.
    let scope = Arc::new(Scope {
        app: app.clone(),
        id: ID.into(),
        data: vec![documents.clone(), caches.clone(), other.clone()],
        unsure: Vec::new(),
    });
    for path in [
        &documents,
        &caches,
        &other,
        &app.join("Contents"),
        &w.root.join("Applications"),
    ] {
        assert!(w.guard.approve_app(path, None, &scope).is_err(), "{path:?}");
    }
    assert!(w.guard.approve_app(&app, None, &scope).is_ok());
    // Without a scope the origin opens nothing, and the usual origins still refuse apps.
    for force in [false, true] {
        for origin in [Origin::Uninstall, Origin::User, Origin::Rule] {
            assert!(w.guard.approve_with(&app, None, origin, force).is_err());
        }
    }
    let items = items_for_paths(std::slice::from_ref(&app), &CancelToken::new());
    assert!(CleanPlan::build(items, Origin::Uninstall, &w.guard).is_empty());
}

#[test]
fn an_app_with_dlls_is_kept_whole_with_its_data() {
    let w = World::new();
    let app = w.app("Editor.app", ID);
    write(&app.join("Contents/Resources/lib/core.DLL"), "x");
    let data = w.data("Caches/com.vendor.Editor");
    assert_stays(&w, "Editor", "DLL or driver file to verify by hand");
    let refused = w.plan(ID);
    assert_eq!(refused.refused().len(), 2);
    assert_eq!(refused.refused()[1].message, reasons::DATA_KEPT);
    assert!(app.exists() && data.exists());
}

#[test]
fn an_uninstall_can_be_undone() {
    let w = World::new();
    let app = w.app("Editor.app", ID);
    // The app and two of its folders have the same name in the trash, or nearly.
    let data = [
        w.data("Containers/com.vendor.Editor"),
        w.data("Caches/com.vendor.Editor"),
    ];
    let mut report = w.run(&w.plan(ID), Mode::Trash);
    assert_eq!((report.cleaned, w.trashed()), (3, 3), "{report:?}");
    assert!(report.can_undo());
    let journal = Journal::at(w.root.join("data/clean-log.jsonl"));
    journal.log("test", &mut report).unwrap();

    let undone = restore(&journal, &report.id.unwrap(), &w.guard).unwrap();
    assert_eq!((undone.restored, undone.failed), (3, 0), "{undone:?}");
    assert!(app.join("Contents/MacOS/main").is_file());
    assert!(data.iter().all(|d| d.join("file").is_file()));
    assert_eq!(w.trashed(), 0);
    // It can be uninstalled again, and an app installed meanwhile is not replaced.
    let mut report = w.run(&w.plan(ID), Mode::Trash);
    journal.log("test", &mut report).unwrap();
    bundle(&app, "com.vendor.Newer");
    let undone = restore(&journal, &report.id.unwrap(), &w.guard).unwrap();
    assert_eq!((undone.restored, undone.failed), (2, 1), "{undone:?}");
    assert_eq!(w.entry("Editor").id, "com.vendor.Newer");
}

#[test]
fn data_with_dlls_stays_while_the_app_goes() {
    let w = World::new();
    let app = w.app("Editor.app", ID);
    let data = w.data("Application Support/com.vendor.Editor");
    write(&data.join("plugin.dll"), "x");
    let plan = w.plan(ID);
    assert_eq!((plan.entries().len(), plan.refused().len()), (1, 1));
    assert_eq!(w.run(&plan, Mode::Trash).cleaned, 1);
    assert!(!app.exists() && data.join("plugin.dll").exists());
}

#[test]
fn folders_the_user_protected_stay() {
    let w = World::new();
    w.app("Kept.app", "com.kept.App");
    let kept = w.plan("com.kept.App");
    assert!(kept.is_empty() && matches!(kept.refused()[0].reason, Refusal::UserProtected { .. }));
    w.app("Editor.app", ID);
    w.data("Logs/com.vendor.Editor");
    let plan = w.plan(ID);
    assert_eq!(plan.entries().len(), 1);
    assert!(matches!(
        plan.refused()[0].reason,
        Refusal::UserProtected { .. }
    ));
}

#[test]
fn when_the_app_can_not_go_its_data_stays() {
    let w = World::new();
    let app = w.app("Editor.app", ID);
    let data = w.data("Caches/com.vendor.Editor");
    let plan = w.plan(ID);
    fake_trash::set(None);
    let report = w.run(&plan, Mode::Trash);
    assert_eq!(
        (report.cleaned, report.failed, report.skipped),
        (0, 1, 1),
        "{report:?}"
    );
    assert!(app.exists() && data.exists());
}

#[test]
fn apps_are_never_deleted_permanently() {
    let w = World::new();
    let app = w.app("Editor.app", ID);
    let data = w.data("Caches/com.vendor.Editor");
    for mode in [Mode::Permanent, Mode::DryRun] {
        let report = w.run(&w.plan(ID), mode);
        assert_eq!((report.cleaned, report.skipped), (0, 2), "{report:?}");
        assert!(app.exists() && data.exists());
    }
}

#[test]
fn what_changes_after_the_preview_stops_everything() {
    type Change = fn(&World, &Path);
    let changes: [(&str, Change); 4] = [
        ("another app now has the id", |w, _| {
            w.app("New.app", ID);
        }),
        ("the app became another one", |_, app| {
            bundle(app, "com.other.App");
        }),
        ("a file was added to the app", |_, app| {
            write(&app.join("Contents/Resources/new"), "x");
        }),
        ("a DLL was added to the app", |_, app| {
            write(&app.join("Contents/MacOS/new.dll"), "x");
        }),
    ];
    for (what, change) in changes {
        let w = World::new();
        let app = w.app("Editor.app", ID);
        let data = w.data("Caches/com.vendor.Editor");
        let plan = w.plan(ID);
        change(&w, &app);
        let report = w.run(&plan, Mode::Trash);
        assert_eq!(
            (report.cleaned, report.skipped),
            (0, 2),
            "{what}: {report:?}"
        );
        assert!(app.exists() && data.exists(), "{what}");
    }
}

/// Not a test: a program that waits, started from inside a fake app.
#[test]
#[ignore = "started by a_running_app_stays"]
fn wait_a_little() {
    std::thread::sleep(Duration::from_secs(60));
}

struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(app: &Path) -> Running {
    let program = app.join("Contents/MacOS/main");
    let child = std::process::Command::new(program)
        .args(["--ignored", "--exact", "apps::macos::tests::wait_a_little"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    Running(child)
}

#[test]
fn a_running_app_stays() {
    let w = World::new();
    let app = w.app("Editor.app", ID);
    let data = w.data("Caches/com.vendor.Editor");
    fs::copy(
        std::env::current_exe().unwrap(),
        app.join("Contents/MacOS/main"),
    )
    .unwrap();
    let plan = w.plan(ID);
    assert_eq!(plan.entries().len(), 2);
    {
        let _running = start(&app);
        // The system lists a new program a moment after it starts.
        let seen = (0..50).any(|_| {
            std::thread::sleep(Duration::from_millis(20));
            w.entry("Editor").running
        });
        assert!(seen);
        assert_stays(&w, "Editor", reasons::RUNNING);
        // Started after the preview.
        let report = w.run(&plan, Mode::Trash);
        assert_eq!((report.cleaned, report.skipped), (0, 2), "{report:?}");
        assert!(app.exists() && data.exists());
    }
    assert!(!w.entry("Editor").running);
}

#[test]
fn background_services_are_only_reported() {
    let w = World::new();
    let app = w.app("Editor.app", ID);
    let service = |label: &str, program: &Path| {
        let file = w.home.join(format!("Library/LaunchAgents/{label}.plist"));
        let text = format!(
            "<plist version=\"1.0\"><dict><key>Label</key><string>{label}</string>\
             <key>ProgramArguments</key><array><string>{}</string></array></dict></plist>",
            program.display()
        );
        write(&file, &text);
        file
    };
    let own = service("com.vendor.updater", &app.join("Contents/MacOS/main"));
    service("com.other.thing", Path::new("/bin/ls"));
    assert_eq!(w.entry("Editor").startup_items, ["com.vendor.updater"]);
    let report = w.run(&w.plan(ID), Mode::Trash);
    assert_eq!(report.cleaned, 1);
    assert!(own.exists());
}

#[test]
fn listing_can_be_cancelled_and_skipping_sizes_is_possible() {
    let w = World::new();
    w.app("Editor.app", ID);
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(
        list_apps(&w.guard, &cancel),
        Err(Error::Cancelled)
    ));
    let quick = find_apps(&w.guard).unwrap();
    assert_eq!((quick.len(), quick[0].size), (1, 0));
    assert!(plan_uninstall("com.missing.App", true, &w.guard).is_err());
    // Ids are compared, never followed.
    let path = w.root.join("Applications/Editor.app");
    assert!(plan_uninstall(&path.display().to_string(), true, &w.guard).is_err());
}

#[test]
fn spotlight_lines_are_parsed() {
    let line = "/Applications/A   b.app   kMDItemCFBundleIdentifier = com.x.A   \
                kMDItemLastUsedDate = 2023-11-14 22:13:20 +0000";
    let (path, id, used) = parse_spotlight(line).unwrap();
    assert_eq!(path, Path::new("/Applications/A   b.app"));
    assert_eq!(
        (id.as_deref(), used),
        (Some("com.x.A"), Some(1_700_000_000))
    );
    let empty = "/x.app   kMDItemCFBundleIdentifier = (null)   kMDItemLastUsedDate = (null)";
    assert_eq!(
        parse_spotlight(empty).unwrap(),
        ("/x.app".into(), None, None)
    );
    assert!(parse_spotlight("second half of a name").is_none());
    assert_eq!(parse_date("1970-01-01 00:00:00 +0000"), Some(0));
    assert_eq!(parse_date("2000-02-29 00:00:00 +0000"), Some(951_782_400));
    for bad in [
        "",
        "yesterday",
        "2023-11-14",
        "2023-13-14 00:00:00 +0000",
        "2023-11-14 22:13:20 +0100",
    ] {
        assert_eq!(parse_date(bad), None, "{bad}");
    }
}
