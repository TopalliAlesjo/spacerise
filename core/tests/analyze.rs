//! Smart Clean analysis on a fake home folder. Nothing outside the temp folder is read.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use spacerise_core::analyze::{Action, AnalyzeOptions, analyze, now_secs};
use spacerise_core::rules::{PathVars, parse_rules};
use spacerise_core::scan::CancelToken;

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

struct Home {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Home {
    fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        // Canonical path: on macOS the temp dir lives behind the /var -> /private/var symlink.
        let root = real_path(dir.path());
        Home { _dir: dir, root }
    }

    fn options(&self, days_from_now: i64) -> AnalyzeOptions {
        let mut vars = PathVars::default();
        vars.set("home", &self.root);
        vars.set("cache", &self.root.join(".cache"));
        AnalyzeOptions {
            vars,
            project_roots: vec![self.root.clone()],
            now: now_secs() + days_from_now * 86_400,
            providers: false,
            guard: None,
        }
    }
}

const RULES: &str = r#"
[[rule]]
id = "t.app-caches"
name = "App caches"
description = "Generic caches."
category = "system-cache"
risk = "safe"
paths = ["{cache}/*"]
exclude = ["keep-*"]

[[rule]]
id = "t.pip"
name = "pip"
description = "pip cache."
category = "package-cache"
risk = "safe"
paths = ["{cache}/pip"]

[[rule]]
id = "t.node-modules"
name = "node_modules"
description = "JS deps."
category = "dev-artifacts"
risk = "safe"
dir_name = "node_modules"
markers = ["package.json"]
min_age_days = 30
"#;

fn run(home: &Home, days_from_now: i64) -> spacerise_core::analyze::Analysis {
    let rules = parse_rules("test", RULES).unwrap();
    analyze(
        &rules,
        &home.options(days_from_now),
        &CancelToken::new(),
        |_| {},
    )
    .unwrap()
}

fn paths_of(analysis: &spacerise_core::analyze::Analysis, rule: &str) -> Vec<PathBuf> {
    analysis
        .findings
        .iter()
        .filter(|f| f.rule.id == rule)
        .flat_map(|f| f.items.iter())
        .filter_map(|i| match &i.action {
            Action::Delete { path, .. } => Some(path.clone()),
            Action::Provider { .. } => None,
        })
        .collect()
}

#[test]
fn wildcard_rules_list_children_and_honour_excludes() {
    let home = Home::new();
    write(&home.root.join(".cache/app-a/data.bin"), 5_000);
    write(&home.root.join(".cache/app-b/data.bin"), 9_000);
    write(&home.root.join(".cache/keep-me/data.bin"), 1_000);
    let analysis = run(&home, 0);
    let paths = paths_of(&analysis, "t.app-caches");
    assert_eq!(paths.len(), 2);
    assert!(paths.iter().all(|p| !p.ends_with("keep-me")));
    // Largest first.
    assert!(paths[0].ends_with("app-b"));
}

#[test]
fn specific_rules_win_over_generic_ones() {
    let home = Home::new();
    write(&home.root.join(".cache/pip/wheels/x.whl"), 7_000);
    write(&home.root.join(".cache/other/y"), 100);
    let analysis = run(&home, 0);
    assert_eq!(
        paths_of(&analysis, "t.pip"),
        vec![home.root.join(".cache/pip")]
    );
    let generic = paths_of(&analysis, "t.app-caches");
    assert!(
        !generic.iter().any(|p| p.ends_with("pip")),
        "pip counted twice: {generic:?}"
    );
    // Totals are consistent with the items.
    let total: u64 = analysis.items().map(|i| i.size).sum();
    assert_eq!(total, analysis.total());
}

#[test]
fn finds_node_modules_only_next_to_package_json() {
    let home = Home::new();
    write(&home.root.join("code/web/package.json"), 10);
    write(
        &home.root.join("code/web/node_modules/react/index.js"),
        20_000,
    );
    write(
        &home
            .root
            .join("code/web/node_modules/react/node_modules/x/i.js"),
        500,
    );
    write(&home.root.join("code/stray/node_modules/a.js"), 3_000); // no package.json
    write(&home.root.join(".hidden-tool/proj/package.json"), 10);
    write(
        &home.root.join(".hidden-tool/proj/node_modules/b.js"),
        3_000,
    );

    // 60 days from now everything counts as old.
    let analysis = run(&home, 60);
    let found = paths_of(&analysis, "t.node-modules");
    assert_eq!(found, vec![home.root.join("code/web/node_modules")]);
    let item = analysis
        .items()
        .find(|i| i.rule_id == "t.node-modules")
        .unwrap();
    assert_eq!(
        item.files, 2,
        "nested node_modules is part of the parent item"
    );
}

#[test]
fn recently_modified_items_are_skipped() {
    let home = Home::new();
    write(&home.root.join("code/web/package.json"), 10);
    write(&home.root.join("code/web/node_modules/a.js"), 20_000);
    let analysis = run(&home, 0);
    assert!(paths_of(&analysis, "t.node-modules").is_empty());
}

#[cfg(unix)]
#[test]
fn symlinks_are_never_offered() {
    let home = Home::new();
    let outside = home.root.join("precious");
    write(&outside.join("photo.jpg"), 50_000);
    fs::create_dir_all(home.root.join(".cache")).unwrap();
    std::os::unix::fs::symlink(&outside, home.root.join(".cache/link-to-precious")).unwrap();
    let analysis = run(&home, 0);
    assert!(paths_of(&analysis, "t.app-caches").is_empty());
}

#[test]
fn cancellation_stops_analysis() {
    let home = Home::new();
    write(&home.root.join(".cache/a/b"), 10);
    let rules = parse_rules("test", RULES).unwrap();
    let cancel = CancelToken::new();
    cancel.cancel();
    let result = analyze(&rules, &home.options(0), &cancel, |_| {});
    assert!(matches!(result, Err(spacerise_core::Error::Cancelled)));
}

#[test]
fn bundled_rules_run_without_errors_on_a_fake_home() {
    let home = Home::new();
    write(&home.root.join(".cache/some-app/x"), 100);
    let rules = spacerise_core::rules::RuleSet::load_default();
    assert!(rules.warnings.is_empty(), "{:?}", rules.warnings);
    let mut options = home.options(0);
    // Point every variable into the fake home so the real system is never read.
    for var in spacerise_core::rules::VARIABLES {
        options.vars.set(var, &home.root.join(format!(".{var}")));
    }
    options.vars.set("home", &home.root);
    analyze(&rules.rules, &options, &CancelToken::new(), |_| {}).unwrap();
}
