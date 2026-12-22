//! Cleaning rules, loaded from TOML files.
//!
//! Rules are **data only**: they say where to look and how risky deleting is. They can
//! never run commands. The few actions that need an external tool (Docker, emptying the
//! trash, removing unavailable iOS simulators) are built-in *providers* that a rule can
//! name, so a rule file from the community can never execute arbitrary code.
//!
//! Bundled rule files live in `core/rules/`: `common.toml` for every OS plus one file
//! per OS. Users can add their own files in the config folder (`spacerise rules --paths`).

pub mod glob;

use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// What kind of space a rule frees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    /// Caches of the OS and applications.
    SystemCache,
    /// Build output and dependency folders of software projects.
    DevArtifacts,
    /// Download caches of package managers (npm, pip, cargo, Homebrew, ...).
    PackageCache,
    /// Unused Docker images, containers, volumes and build cache.
    Docker,
    /// Old logs and crash reports.
    Logs,
    /// Installers and disk images left in the Downloads folder.
    Downloads,
    /// Data left behind by apps that are no longer installed.
    Leftovers,
    /// Files already in the trash / recycle bin.
    Trash,
}

impl Category {
    /// Every category, in display order.
    pub const ALL: [Category; 8] = [
        Category::SystemCache,
        Category::DevArtifacts,
        Category::PackageCache,
        Category::Docker,
        Category::Logs,
        Category::Downloads,
        Category::Leftovers,
        Category::Trash,
    ];

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            Category::SystemCache => "System & app caches",
            Category::DevArtifacts => "Developer artifacts",
            Category::PackageCache => "Package manager caches",
            Category::Docker => "Docker",
            Category::Logs => "Logs & crash reports",
            Category::Downloads => "Old downloads",
            Category::Leftovers => "App leftovers",
            Category::Trash => "Trash",
        }
    }

    /// The kebab-case id used in rule files and on the command line.
    pub fn id(self) -> &'static str {
        match self {
            Category::SystemCache => "system-cache",
            Category::DevArtifacts => "dev-artifacts",
            Category::PackageCache => "package-cache",
            Category::Docker => "docker",
            Category::Logs => "logs",
            Category::Downloads => "downloads",
            Category::Leftovers => "leftovers",
            Category::Trash => "trash",
        }
    }
}

/// How careful the user should be before deleting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    /// Regenerated automatically; nothing personal is lost.
    Safe,
    /// Usually fine, but worth a look (it may take time or bandwidth to rebuild).
    Review,
    /// Can lose data or cannot be undone. Never selected by default.
    Caution,
}

impl Risk {
    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            Risk::Safe => "Safe",
            Risk::Review => "Review",
            Risk::Caution => "Caution",
        }
    }
}

/// Built-in integrations a rule can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Provider {
    /// `docker system df` / `docker ... prune`, only if Docker is installed and running.
    Docker,
    /// The user's trash / recycle bin.
    Trash,
    /// iOS simulators whose runtime is no longer installed (`xcrun simctl`).
    IosSimulators,
    /// Data folders of apps that are no longer installed (see
    /// [`crate::finders::leftovers`]). Its items are ordinary folders: they go to the trash.
    AppLeftovers,
}

/// One cleaning rule, as written in a rule file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Unique id, `<os-or-common>.<name>`, lowercase with dashes.
    pub id: String,
    /// Short name shown in the UI.
    pub name: String,
    /// One or two sentences: what this is and what happens if it is deleted.
    pub description: String,
    /// Category.
    pub category: Category,
    /// Risk level.
    pub risk: Risk,
    /// Locations to clean. Must start with a variable such as `{home}` or `{cache}`.
    /// The last segment may use `*` and `?`; each match becomes one item. Instead of the
    /// last one, one folder in the middle may (`{cache}/Vendor/*/caches`), never the first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    /// Name patterns to leave out of `paths` wildcard matches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    /// Folder name to look for inside projects (for example `node_modules`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir_name: Option<String>,
    /// With `dir_name`: at least one of these must exist next to the folder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<String>,
    /// With `dir_name`: at least one of these must exist inside the folder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inside_markers: Vec<String>,
    /// Only offer items not modified for this many days.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub min_age_days: u32,
    /// A built-in provider instead of `paths` or `dir_name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<Provider>,
    /// Extra warning shown next to the rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    #[serde(default, rename = "rule")]
    rules: Vec<Rule>,
}

/// Rule files shipped with Spacerise: `(name, contents)`.
pub const BUNDLED: &[(&str, &str)] = &[
    ("common.toml", include_str!("../../rules/common.toml")),
    ("macos.toml", include_str!("../../rules/macos.toml")),
    ("linux.toml", include_str!("../../rules/linux.toml")),
    ("windows.toml", include_str!("../../rules/windows.toml")),
];

/// The OS-specific bundled file name for the current platform.
pub fn os_rules_file() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos.toml"
    } else if cfg!(windows) {
        "windows.toml"
    } else {
        "linux.toml"
    }
}

/// Variables allowed at the start of a rule path.
pub const VARIABLES: &[&str] = &[
    "home",
    "cache",
    "config",
    "data",
    "data_local",
    "temp",
    "library",
    "downloads",
    "localappdata",
    "appdata",
    "state",
];

/// Parses and validates one rule file.
pub fn parse_rules(source_name: &str, text: &str) -> Result<Vec<Rule>> {
    let file: RuleFile = toml::from_str(text).map_err(|e| Error::Rules {
        source_name: source_name.to_string(),
        message: e.to_string(),
    })?;
    for rule in &file.rules {
        validate(rule).map_err(|message| Error::Rules {
            source_name: source_name.to_string(),
            message: format!("rule {:?}: {message}", rule.id),
        })?;
    }
    Ok(file.rules)
}

fn validate(rule: &Rule) -> std::result::Result<(), String> {
    let id_ok = !rule.id.is_empty()
        && rule.id.contains('.')
        && rule
            .id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.');
    if !id_ok {
        return Err("id must look like `os.short-name` (lowercase, digits, dashes)".into());
    }
    if rule.name.trim().is_empty() || rule.description.trim().is_empty() {
        return Err("name and description are required".into());
    }
    let kinds = usize::from(!rule.paths.is_empty())
        + usize::from(rule.dir_name.is_some())
        + usize::from(rule.provider.is_some());
    if kinds != 1 {
        return Err("set exactly one of `paths`, `dir_name` or `provider`".into());
    }
    if rule.dir_name.is_none() && (!rule.markers.is_empty() || !rule.inside_markers.is_empty()) {
        return Err("`markers` and `inside_markers` only apply to `dir_name` rules".into());
    }
    if let Some(name) = &rule.dir_name
        && (name.is_empty()
            || name.contains(['/', '\\'])
            || glob::has_wildcard(name)
            || name == "..")
    {
        return Err("`dir_name` must be a plain folder name".into());
    }
    for path in &rule.paths {
        validate_path(path)?;
    }
    Ok(())
}

fn validate_path(path: &str) -> std::result::Result<(), String> {
    let Some(rest) = path.strip_prefix('{') else {
        return Err(format!(
            "path {path:?} must start with a variable like {{home}}"
        ));
    };
    let Some((var, tail)) = rest.split_once('}') else {
        return Err(format!("path {path:?} has an unclosed variable"));
    };
    if !VARIABLES.contains(&var) {
        return Err(format!("unknown variable {{{var}}} in {path:?}"));
    }
    if tail.contains('{') {
        return Err(format!(
            "only one variable, at the start, is allowed in {path:?}"
        ));
    }
    let segments: Vec<&str> = tail.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    if segments.iter().any(|s| *s == ".." || *s == ".") {
        return Err(format!("`.` and `..` are not allowed in {path:?}"));
    }
    if let Some((last, parents)) = segments.split_last() {
        let mut wild = (0..parents.len()).filter(|i| glob::has_wildcard(parents[*i]));
        if let Some(first) = wild.next() {
            // `{home}/*/x` would look into every folder; what goes must have an exact name.
            if first == 0 || wild.next().is_some() || glob::has_wildcard(last) {
                return Err(format!(
                    "{path:?}: wildcards are allowed in the last segment, or in one folder \
                     after the first when the last segment is an exact name"
                ));
            }
        }
    }
    if segments.is_empty() {
        return Err(format!(
            "{path:?} points at a whole base folder; add a sub-path or `/*`"
        ));
    }
    Ok(())
}

/// A set of rules with the source they came from.
#[derive(Debug, Clone, Default)]
pub struct RuleSet {
    /// Rules in load order.
    pub rules: Vec<Rule>,
    /// Problems with user rule files (bundled rules are tested and never fail).
    pub warnings: Vec<String>,
}

impl RuleSet {
    /// Bundled rules for this OS plus the user's own rule files, if any.
    pub fn load_default() -> RuleSet {
        let mut set = RuleSet::default();
        for (name, text) in BUNDLED {
            if *name == "common.toml" || *name == os_rules_file() {
                match parse_rules(name, text) {
                    Ok(rules) => set.extend(rules, name),
                    Err(e) => set.warnings.push(e.to_string()),
                }
            }
        }
        if let Some(dir) = user_rules_dir() {
            set.load_dir(&dir);
        }
        set
    }

    /// Loads every `*.toml` file of a folder, recording problems as warnings.
    pub fn load_dir(&mut self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        files.sort();
        for file in files {
            let name = file.display().to_string();
            match std::fs::read_to_string(&file) {
                Ok(text) => match parse_rules(&name, &text) {
                    Ok(rules) => self.extend(rules, &name),
                    Err(e) => self.warnings.push(e.to_string()),
                },
                Err(e) => self.warnings.push(format!("{name}: {e}")),
            }
        }
    }

    fn extend(&mut self, rules: Vec<Rule>, source: &str) {
        let mut seen: HashSet<String> = self.rules.iter().map(|r| r.id.clone()).collect();
        for rule in rules {
            if seen.insert(rule.id.clone()) {
                self.rules.push(rule);
            } else {
                self.warnings
                    .push(format!("{source}: duplicate rule id {:?} ignored", rule.id));
            }
        }
    }

    /// Rules of the given categories (all rules if `categories` is empty).
    pub fn filtered(&self, categories: &[Category], ids: &[String]) -> Vec<Rule> {
        self.rules
            .iter()
            .filter(|r| categories.is_empty() || categories.contains(&r.category))
            .filter(|r| ids.is_empty() || ids.iter().any(|id| id == &r.id))
            .cloned()
            .collect()
    }
}

/// Picks rules by category id (`dev-artifacts`), rule id (`common.node-modules`) or short
/// name (`node_modules`, `node-modules`). An empty selector list selects every rule.
pub fn select_rules(rules: &[Rule], selectors: &[String]) -> Result<Vec<Rule>> {
    if selectors.is_empty() {
        return Ok(rules.to_vec());
    }
    let mut chosen: Vec<Rule> = Vec::new();
    for selector in selectors {
        let wanted = selector.trim().to_ascii_lowercase().replace('_', "-");
        let matched: Vec<&Rule> = rules
            .iter()
            .filter(|r| {
                r.category.id() == wanted
                    || r.id == wanted
                    || r.id
                        .split_once('.')
                        .is_some_and(|(_, short)| short == wanted)
                    || r.name.to_ascii_lowercase().replace('_', "-") == wanted
            })
            .collect();
        if matched.is_empty() {
            return Err(Error::InvalidInput(format!(
                "no rule or category matches {selector:?} (see `spacerise rules`)"
            )));
        }
        for rule in matched {
            if !chosen.iter().any(|c| c.id == rule.id) {
                chosen.push(rule.clone());
            }
        }
    }
    Ok(chosen)
}

/// Folder where users can drop extra rule files.
pub fn user_rules_dir() -> Option<PathBuf> {
    crate::paths::config_dir().map(|d| d.join("rules"))
}

/// Values for the path variables on this computer.
#[derive(Debug, Clone, Default)]
pub struct PathVars {
    values: BTreeMap<String, PathBuf>,
}

impl PathVars {
    /// Resolves the variables for the current user and OS.
    pub fn detect() -> PathVars {
        let mut vars = PathVars::default();
        if let Some(base) = directories::BaseDirs::new() {
            vars.set("home", base.home_dir());
            vars.set("cache", base.cache_dir());
            vars.set("config", base.config_dir());
            vars.set("data", base.data_dir());
            vars.set("data_local", base.data_local_dir());
            if let Some(state) = base.state_dir() {
                vars.set("state", state);
            }
            if cfg!(target_os = "macos") {
                vars.set("library", &base.home_dir().join("Library"));
            }
            if cfg!(windows) {
                vars.set("localappdata", base.data_local_dir());
                vars.set("appdata", base.data_dir());
            }
        }
        if let Some(downloads) = crate::paths::downloads_dir() {
            vars.set("downloads", &downloads);
        }
        vars.set("temp", &std::env::temp_dir());
        vars
    }

    /// Sets one variable (used by tests to point rules at a temp folder).
    pub fn set(&mut self, name: &str, value: &Path) {
        self.values.insert(name.to_string(), value.to_path_buf());
    }

    /// Forgets one variable: rules that use it find nothing.
    pub fn unset(&mut self, name: &str) {
        self.values.remove(name);
    }

    /// Value of a variable.
    pub fn get(&self, name: &str) -> Option<&Path> {
        self.values.get(name).map(PathBuf::as_path)
    }

    /// Expands `{var}/rest` into a path. `None` if the variable has no value on this OS.
    pub fn expand(&self, pattern: &str) -> Option<PathBuf> {
        let rest = pattern.strip_prefix('{')?;
        let (var, tail) = rest.split_once('}')?;
        let mut path = self.get(var)?.to_path_buf();
        for segment in tail.split(['/', '\\']).filter(|s| !s.is_empty()) {
            path.push(segment);
        }
        // Defence in depth: the result must stay below the variable's folder.
        let clean = path
            .components()
            .all(|c| !matches!(c, Component::ParentDir | Component::CurDir));
        clean.then_some(path)
    }

    /// Like [`PathVars::expand`], but a wildcard folder in the middle of the pattern is
    /// replaced by each folder that matches it and none of `exclude`. Links are not followed.
    /// The last segment is left as written.
    pub fn expand_folders(&self, pattern: &str, exclude: &[String]) -> Vec<PathBuf> {
        let Some((var, tail)) = pattern.split_once('}') else {
            return Vec::new();
        };
        let segments: Vec<&str> = tail.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
        let parents = segments.len().saturating_sub(1);
        let Some(at) = segments[..parents]
            .iter()
            .position(|s| glob::has_wildcard(s))
        else {
            return self.expand(pattern).into_iter().collect();
        };
        let below = segments[at + 1..].join("/");
        let Some(base) = self.expand(&format!("{var}}}/{}", segments[..at].join("/"))) else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(base) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                glob::matches(segments[at], &name)
                    && !exclude.iter().any(|x| glob::matches(x, &name))
            })
            .map(|e| e.path().join(&below))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app shows rules in Italian too: every bundled rule needs an entry in
    /// `app/src/lib/i18n/rules.it.ts`, and every startup suggestion a reason there.
    #[test]
    fn every_bundled_rule_has_an_italian_translation() {
        let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/src/lib/i18n/rules.it.ts");
        let Ok(italian) = std::fs::read_to_string(&app) else {
            return; // The core crate built on its own, without the app.
        };
        for (name, text) in BUNDLED {
            for rule in parse_rules(name, text).unwrap() {
                assert!(
                    italian.contains(&format!("\"{}\": {{", rule.id)),
                    "rule {} has no Italian translation in {}",
                    rule.id,
                    app.display()
                );
            }
        }
        for line in include_str!("../../rules/startup.toml").lines() {
            if let Some(name) = line.strip_prefix("name = ") {
                let name = name.trim_matches('"');
                let key_quoted = format!("\"{name}\":");
                let key_plain = format!("  {name}:");
                assert!(
                    italian.contains(&key_quoted) || italian.contains(&key_plain),
                    "startup suggestion {name:?} has no Italian reason"
                );
            }
        }
    }

    #[test]
    fn every_bundled_rule_file_is_valid() {
        let mut ids = HashSet::new();
        for (name, text) in BUNDLED {
            let rules = parse_rules(name, text).unwrap_or_else(|e| panic!("{e}"));
            assert!(!rules.is_empty(), "{name} has no rules");
            for rule in rules {
                assert!(ids.insert(rule.id.clone()), "duplicate id {}", rule.id);
                let prefix = name.trim_end_matches(".toml");
                assert!(
                    rule.id.starts_with(&format!("{prefix}.")),
                    "rule {} in {name} must start with `{prefix}.`",
                    rule.id
                );
            }
        }
    }

    #[test]
    fn rejects_rules_without_a_target() {
        let text = r#"
            [[rule]]
            id = "test.empty"
            name = "Empty"
            description = "No target."
            category = "logs"
            risk = "safe"
        "#;
        assert!(parse_rules("t", text).is_err());
    }

    #[test]
    fn rejects_absolute_and_escaping_paths() {
        for path in [
            "/etc/*",
            "{home}/../other",
            "{nope}/x",
            "{home}/*/deep",
            "{home}/a/*/b/*/c",
            "{home}/a/*/b*",
            "{home}/a/*/../c",
            "{home}",
        ] {
            let text = format!(
                "[[rule]]\nid = \"test.bad\"\nname = \"Bad\"\ndescription = \"d\"\ncategory = \"logs\"\nrisk = \"safe\"\npaths = [{path:?}]\n"
            );
            assert!(parse_rules("t", &text).is_err(), "accepted {path}");
        }
    }

    #[test]
    fn rejects_unknown_fields_such_as_commands() {
        let text = r#"
            [[rule]]
            id = "test.cmd"
            name = "Cmd"
            description = "Tries to run a command."
            category = "logs"
            risk = "safe"
            paths = ["{home}/x"]
            command = "rm -rf /"
        "#;
        assert!(parse_rules("t", text).is_err());
    }

    #[test]
    fn selects_by_category_id_and_short_name() {
        let set = RuleSet::load_default();
        let by_short = select_rules(&set.rules, &["node_modules".into()]).unwrap();
        assert_eq!(by_short.len(), 1);
        assert_eq!(by_short[0].id, "common.node-modules");
        let by_category = select_rules(&set.rules, &["dev-artifacts".into()]).unwrap();
        assert!(by_category.len() > 1);
        assert!(
            by_category
                .iter()
                .all(|r| r.category == Category::DevArtifacts)
        );
        assert!(select_rules(&set.rules, &["nope".into()]).is_err());
        assert_eq!(
            select_rules(&set.rules, &[]).unwrap().len(),
            set.rules.len()
        );
    }

    #[test]
    fn expands_variables() {
        let mut vars = PathVars::default();
        vars.set("home", Path::new("/home/me"));
        assert_eq!(
            vars.expand("{home}/.npm/_cacache"),
            Some(PathBuf::from("/home/me/.npm/_cacache"))
        );
        assert_eq!(vars.expand("{cache}/x"), None);
    }

    #[test]
    fn one_folder_in_the_middle_may_be_a_wildcard() {
        let text = |path: &str| {
            format!(
                "[[rule]]\nid = \"t.a\"\nname = \"A\"\ndescription = \"d\"\ncategory = \"logs\"\nrisk = \"safe\"\npaths = [{path:?}]\n"
            )
        };
        let pattern = "{home}/Browser/Profile */Cache";
        assert!(parse_rules("t", &text(pattern)).is_ok());

        let dir = tempfile::tempdir().unwrap();
        for d in ["Profile 1", "Profile 2", "Profile Keep", "Default"] {
            std::fs::create_dir_all(dir.path().join("Browser").join(d)).unwrap();
        }
        std::fs::write(dir.path().join("Browser/Profile file"), b"x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.path(), dir.path().join("Browser/Profile link")).unwrap();
        let mut vars = PathVars::default();
        vars.set("home", dir.path());
        let mut found = vars.expand_folders(pattern, &["*Keep".into()]);
        found.sort();
        let base = dir.path().join("Browser");
        assert_eq!(
            found,
            vec![base.join("Profile 1/Cache"), base.join("Profile 2/Cache")]
        );
        assert_eq!(
            vars.expand_folders("{home}/x/*", &[]),
            vec![dir.path().join("x/*")]
        );
        assert!(vars.expand_folders("{cache}/a/*/b", &[]).is_empty());
    }

    #[test]
    fn user_rules_cannot_shadow_bundled_ids() {
        let mut set = RuleSet::default();
        let rule = |id: &str| Rule {
            id: id.into(),
            name: "n".into(),
            description: "d".into(),
            category: Category::Logs,
            risk: Risk::Safe,
            paths: vec!["{home}/x".into()],
            exclude: vec![],
            dir_name: None,
            markers: vec![],
            inside_markers: vec![],
            min_age_days: 0,
            provider: None,
            note: None,
        };
        set.extend(vec![rule("a.one")], "bundled");
        set.extend(vec![rule("a.one"), rule("a.two")], "user");
        assert_eq!(set.rules.len(), 2);
        assert_eq!(set.warnings.len(), 1);
    }
}
