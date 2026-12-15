//! Smart Clean analysis: applies the rules and reports what could be freed.
//!
//! Analysis never deletes anything. It produces [`Item`]s, each with the exact path (or
//! provider operation) it refers to, its size and its risk. Cleaning is a separate step
//! that re-checks every item (see [`crate::clean`]).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ignore::{WalkBuilder, WalkState};
use serde::{Deserialize, Serialize};

use crate::providers::{ProviderOp, docker, simulators, trash_bin};
use crate::rules::{Category, PathVars, Provider, Risk, Rule, glob};
use crate::safety::{Origin, SafetyGuard};
use crate::scan::{CancelToken, Fingerprint, measure};
use crate::{Error, Result};

/// What cleaning an item does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    /// Move a file or folder to the trash (or delete it permanently if asked).
    Delete {
        /// Exact path.
        path: PathBuf,
        /// How the path looked during analysis.
        fingerprint: Fingerprint,
    },
    /// Run a built-in provider operation (always permanent).
    Provider {
        /// The operation.
        op: ProviderOp,
    },
}

/// One thing that can be cleaned.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Display label (a path for files and folders).
    pub label: String,
    /// What cleaning it does.
    pub action: Action,
    /// Bytes freed.
    pub size: u64,
    /// Files inside (0 when unknown).
    pub files: u64,
    /// Newest modification time inside, Unix seconds.
    pub newest_mtime: Option<i64>,
    /// Risk of this item (may be higher than its rule's, e.g. Docker volumes).
    pub risk: Risk,
    /// Whether cleaning it bypasses the trash.
    pub permanent: bool,
    /// Rule that found it.
    pub rule_id: String,
    /// Category of that rule.
    pub category: Category,
}

impl Item {
    /// The path, for file and folder items.
    pub fn path(&self) -> Option<&Path> {
        match &self.action {
            Action::Delete { path, .. } => Some(path),
            Action::Provider { .. } => None,
        }
    }
}

/// Results of one rule.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// The rule.
    pub rule: Rule,
    /// Items found, largest first.
    pub items: Vec<Item>,
    /// Total bytes of the items.
    pub size: u64,
    /// Why the rule could not run fully (Docker not running, Full Disk Access missing, ...).
    pub error: Option<String>,
    /// Items left out because they were modified too recently.
    pub skipped_recent: usize,
    /// Items left out because the safety guard refuses them (for example, inside a git
    /// repository and not ignored).
    pub skipped_protected: usize,
}

/// Result of [`analyze`].
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    /// One entry per rule that found something (or failed).
    pub findings: Vec<Finding>,
    /// Wall-clock duration in milliseconds.
    pub duration_ms: u64,
}

impl Analysis {
    /// Total bytes over all findings.
    pub fn total(&self) -> u64 {
        self.findings.iter().map(|f| f.size).sum()
    }

    /// All items of all findings.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.findings.iter().flat_map(|f| f.items.iter())
    }
}

/// Progress of an analysis.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeProgress {
    /// What is being done.
    pub step: String,
    /// Steps finished.
    pub done: usize,
    /// Total steps.
    pub total: usize,
    /// Folders searched so far (project search only).
    pub folders: u64,
}

/// Options for [`analyze`].
#[derive(Debug, Clone)]
pub struct AnalyzeOptions {
    /// Values of the rule path variables.
    pub vars: PathVars,
    /// Folders searched for developer artifacts (default: the home folder).
    pub project_roots: Vec<PathBuf>,
    /// "Now", in Unix seconds (fixed in tests).
    pub now: i64,
    /// Whether to query providers (Docker, trash, simulators).
    pub providers: bool,
    /// When set, items the guard would refuse are not offered at all.
    pub guard: Option<Arc<SafetyGuard>>,
}

impl AnalyzeOptions {
    /// Options for the current user.
    pub fn detect() -> Self {
        Self {
            vars: PathVars::detect(),
            project_roots: crate::paths::home_dir().into_iter().collect(),
            now: now_secs(),
            providers: true,
            guard: SafetyGuard::for_current_user().ok().map(Arc::new),
        }
    }
}

/// Current time in Unix seconds.
pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Runs the rules and reports what could be freed. Never deletes anything.
pub fn analyze<F>(
    rules: &[Rule],
    options: &AnalyzeOptions,
    cancel: &CancelToken,
    on_progress: F,
) -> Result<Analysis>
where
    F: Fn(&AnalyzeProgress) + Sync,
{
    let started = Instant::now();
    let has_search = rules.iter().any(|r| r.dir_name.is_some());
    let total = rules.iter().filter(|r| r.dir_name.is_none()).count() + usize::from(has_search);
    let mut done = 0;
    let report = |step: &str, done: usize, folders: u64| {
        on_progress(&AnalyzeProgress {
            step: step.to_string(),
            done,
            total,
            folders,
        });
    };

    // 1. One walk over the project folders finds every `dir_name` rule at once.
    let mut artifacts: Vec<(usize, PathBuf)> = Vec::new();
    if has_search {
        report("Searching your projects", done, 0);
        artifacts = find_artifacts(rules, options, cancel, |folders| {
            report("Searching your projects", done, folders);
        })?;
        done += 1;
    }

    // 2. Each rule turns into a finding.
    let home_owner = home_owner(&options.vars);
    let mut findings = Vec::new();
    for (index, rule) in rules.iter().enumerate() {
        cancel.check()?;
        if rule.dir_name.is_none() {
            report(&rule.name, done, 0);
        }
        let mut protected = 0;
        let finding = if rule.provider == Some(Provider::AppLeftovers) {
            if !options.providers {
                continue;
            }
            let (items, skipped) = leftover_items(rule, options, cancel, &mut protected)?;
            finding_from(rule, items, None, (skipped, protected))
        } else if let Some(provider) = rule.provider {
            if !options.providers {
                continue;
            }
            match provider_items(rule, provider, cancel) {
                Ok(Some(items)) => finding_from(rule, items, None, (0, 0)),
                Ok(None) => None,
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => finding_from(rule, Vec::new(), Some(e.to_string()), (0, 0)),
            }
        } else {
            let candidates: Vec<PathBuf> = if rule.dir_name.is_some() {
                artifacts
                    .iter()
                    .filter(|(i, _)| *i == index)
                    .map(|(_, p)| p.clone())
                    .collect()
            } else {
                expand_paths(rule, &options.vars, home_owner)
            };
            let candidates = match &options.guard {
                Some(guard) => {
                    let before = candidates.len();
                    let allowed: Vec<PathBuf> = candidates
                        .into_iter()
                        .filter(|p| guard.approve(p, None, Origin::Rule).is_ok())
                        .collect();
                    protected = before - allowed.len();
                    allowed
                }
                None => candidates,
            };
            let (items, skipped) = measure_items(rule, candidates, options.now, cancel)?;
            finding_from(rule, items, None, (skipped, protected))
        };
        if rule.dir_name.is_none() {
            done += 1;
        }
        findings.extend(finding);
    }

    dedupe(&mut findings);
    findings.retain(|f| !f.items.is_empty() || f.error.is_some());
    report("Done", total, 0);
    Ok(Analysis {
        findings,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Leftovers of uninstalled apps, measured like rule paths, each with its own age limit.
fn leftover_items(
    rule: &Rule,
    options: &AnalyzeOptions,
    cancel: &CancelToken,
    protected: &mut usize,
) -> Result<(Vec<Item>, usize)> {
    let mut items = Vec::new();
    let mut skipped = 0;
    for leftover in crate::finders::leftovers::find() {
        cancel.check()?;
        if let Some(guard) = &options.guard
            && guard.approve(&leftover.path, None, Origin::Rule).is_err()
        {
            *protected += 1;
            continue;
        }
        let aged = Rule {
            min_age_days: rule.min_age_days.max(leftover.min_age_days),
            ..rule.clone()
        };
        let (found, recent) = measure_items(&aged, vec![leftover.path], options.now, cancel)?;
        items.extend(found);
        skipped += recent;
    }
    Ok((items, skipped))
}

fn finding_from(
    rule: &Rule,
    mut items: Vec<Item>,
    error: Option<String>,
    skipped: (usize, usize),
) -> Option<Finding> {
    items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.label.cmp(&b.label)));
    let size = items.iter().map(|i| i.size).sum();
    Some(Finding {
        rule: rule.clone(),
        items,
        size,
        error,
        skipped_recent: skipped.0,
        skipped_protected: skipped.1,
    })
}

fn provider_item(
    rule: &Rule,
    op: ProviderOp,
    label: String,
    size: u64,
    files: u64,
    risk: Risk,
) -> Item {
    Item {
        label,
        action: Action::Provider { op },
        size,
        files,
        newest_mtime: None,
        risk,
        permanent: true,
        rule_id: rule.id.clone(),
        category: rule.category,
    }
}

fn provider_items(
    rule: &Rule,
    provider: Provider,
    cancel: &CancelToken,
) -> Result<Option<Vec<Item>>> {
    Ok(match provider {
        Provider::Docker => docker::analyze()?.map(|list| {
            list.into_iter()
                .map(|r| provider_item(rule, r.op, r.label, r.bytes, 0, r.risk.max(rule.risk)))
                .collect()
        }),
        Provider::Trash => trash_bin::analyze(cancel)?.and_then(|t| {
            (t.bytes > 0 || t.items > 0).then(|| {
                vec![provider_item(
                    rule,
                    ProviderOp::EmptyTrash,
                    format!("Empty the trash ({} items)", t.items),
                    t.bytes,
                    t.items,
                    rule.risk,
                )]
            })
        }),
        // Handled by `leftover_items`: its items are folders, not provider operations.
        Provider::AppLeftovers => None,
        Provider::IosSimulators => simulators::analyze(cancel)?.and_then(|u| {
            (!u.devices.is_empty()).then(|| {
                vec![provider_item(
                    rule,
                    ProviderOp::DeleteUnavailableSimulators,
                    format!("{} unavailable simulators", u.devices.len()),
                    u.bytes,
                    0,
                    rule.risk,
                )]
            })
        }),
    })
}

/// Owner of the home folder: items owned by anyone else are never offered.
#[cfg(unix)]
fn home_owner(vars: &PathVars) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    vars.get("home")
        .and_then(|h| std::fs::metadata(h).ok())
        .map(|m| m.uid())
}

#[cfg(not(unix))]
fn home_owner(_vars: &PathVars) -> Option<u32> {
    None
}

#[cfg(unix)]
fn owned_by(md: &std::fs::Metadata, owner: Option<u32>) -> bool {
    use std::os::unix::fs::MetadataExt;
    owner.is_none_or(|uid| md.uid() == uid)
}

#[cfg(not(unix))]
fn owned_by(_md: &std::fs::Metadata, _owner: Option<u32>) -> bool {
    true
}

/// Expands a `paths` rule into existing, user-owned, non-symlink paths.
fn expand_paths(rule: &Rule, vars: &PathVars, owner: Option<u32>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for pattern in &rule.paths {
        let Some(full) = vars.expand(pattern) else {
            continue;
        };
        let last = full
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if glob::has_wildcard(&last) {
            let Some(parent) = full.parent() else {
                continue;
            };
            let Ok(entries) = std::fs::read_dir(parent) else {
                continue;
            };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !glob::matches(&last, &name)
                    || rule.exclude.iter().any(|x| glob::matches(x, &name))
                {
                    continue;
                }
                let path = entry.path();
                if let Ok(md) = std::fs::symlink_metadata(&path)
                    && !md.file_type().is_symlink()
                    && owned_by(&md, owner)
                {
                    out.push(path);
                }
            }
        } else if let Ok(md) = std::fs::symlink_metadata(&full)
            && !md.file_type().is_symlink()
            && owned_by(&md, owner)
        {
            out.push(full);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Measures candidate paths and applies the rule's age limit.
fn measure_items(
    rule: &Rule,
    candidates: Vec<PathBuf>,
    now: i64,
    cancel: &CancelToken,
) -> Result<(Vec<Item>, usize)> {
    let cutoff = now - i64::from(rule.min_age_days) * 86_400;
    let mut items = Vec::new();
    let mut skipped = 0;
    for path in candidates {
        cancel.check()?;
        let m = match measure(&path, cancel) {
            Ok(m) => m,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(_) => continue, // vanished or unreadable: nothing to offer
        };
        if rule.min_age_days > 0 && m.newest_mtime.is_some_and(|t| t > cutoff) {
            skipped += 1;
            continue;
        }
        if m.size == 0 && m.files == 0 {
            continue;
        }
        items.push(Item {
            label: path.display().to_string(),
            action: Action::Delete {
                path,
                fingerprint: m.fingerprint,
            },
            size: m.size,
            files: m.files,
            newest_mtime: m.newest_mtime,
            risk: rule.risk,
            permanent: false,
            rule_id: rule.id.clone(),
            category: rule.category,
        });
    }
    Ok((items, skipped))
}

/// Specificity used to decide which rule owns a path claimed by several.
fn rank(rule: &Rule) -> u8 {
    // Leftovers come last: a folder another rule explains (a cache, a package store) is
    // offered by that rule, never as a leftover.
    if rule.provider == Some(Provider::AppLeftovers) {
        4
    } else if rule.provider.is_some() {
        0
    } else if rule.paths.iter().any(|p| glob::has_wildcard(p)) {
        3
    } else if rule.dir_name.is_some() {
        2
    } else {
        1
    }
}

/// Removes items that overlap an item of a more specific rule, so nothing is counted twice.
fn dedupe(findings: &mut [Finding]) {
    let mut order: Vec<usize> = (0..findings.len()).collect();
    order.sort_by_key(|i| rank(&findings[*i].rule));
    let mut claimed: Vec<PathBuf> = Vec::new();
    for index in order {
        let finding = &mut findings[index];
        finding.items.retain(|item| match item.path() {
            None => true,
            Some(path) => {
                let overlaps = claimed
                    .iter()
                    .any(|c| c == path || c.starts_with(path) || path.starts_with(c));
                !overlaps
            }
        });
        claimed.extend(
            finding
                .items
                .iter()
                .filter_map(|i| i.path().map(Path::to_path_buf)),
        );
        finding.size = finding.items.iter().map(|i| i.size).sum();
    }
}

struct Pattern {
    rule: usize,
    name: String,
    markers: Vec<String>,
    inside: Vec<String>,
}

fn any_exists(dir: &Path, names: &[String]) -> bool {
    names.is_empty()
        || names
            .iter()
            .any(|n| std::fs::symlink_metadata(dir.join(n)).is_ok())
}

/// Folders that are never searched for projects: app data, caches, the trash.
fn search_prune_list(vars: &PathVars) -> HashSet<PathBuf> {
    let mut prune: HashSet<PathBuf> = [
        "library",
        "cache",
        "data",
        "data_local",
        "config",
        "temp",
        "state",
        "appdata",
        "localappdata",
    ]
    .iter()
    .filter_map(|v| vars.get(v).map(Path::to_path_buf))
    .collect();
    if let Some(home) = vars.get("home") {
        for name in [".Trash", "AppData", "Library", ".cache", ".local"] {
            prune.insert(home.join(name));
        }
    }
    // Never prune a search root itself.
    prune
}

/// Walks the project roots once and returns `(rule index, folder)` for every match.
fn find_artifacts<F>(
    rules: &[Rule],
    options: &AnalyzeOptions,
    cancel: &CancelToken,
    on_folders: F,
) -> Result<Vec<(usize, PathBuf)>>
where
    F: Fn(u64) + Sync,
{
    let patterns: Arc<Vec<Pattern>> = Arc::new(
        rules
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                r.dir_name.as_ref().map(|name| Pattern {
                    rule: i,
                    name: name.clone(),
                    markers: r.markers.clone(),
                    inside: r.inside_markers.clone(),
                })
            })
            .collect(),
    );
    let mut prune = search_prune_list(&options.vars);
    for root in &options.project_roots {
        prune.remove(root);
    }
    let prune = Arc::new(prune);
    let found: Arc<Mutex<Vec<(usize, PathBuf)>>> = Arc::default();
    let folders = Arc::new(AtomicU64::new(0));

    for root in &options.project_roots {
        if !root.is_dir() {
            continue;
        }
        let mut builder = WalkBuilder::new(root);
        builder
            .standard_filters(false)
            .hidden(false)
            .parents(false)
            .ignore(false)
            .git_ignore(false)
            .git_global(false)
            .git_exclude(false)
            .follow_links(false)
            .same_file_system(true);
        {
            let patterns = Arc::clone(&patterns);
            let prune = Arc::clone(&prune);
            let found = Arc::clone(&found);
            let folders = Arc::clone(&folders);
            builder.filter_entry(move |entry| {
                if !entry.file_type().is_some_and(|t| t.is_dir()) {
                    return true;
                }
                let path = entry.path();
                if prune.contains(path) {
                    return false;
                }
                folders.fetch_add(1, Ordering::Relaxed);
                let name = entry.file_name().to_string_lossy();
                for p in patterns.iter() {
                    if p.name == name
                        && path
                            .parent()
                            .is_some_and(|parent| any_exists(parent, &p.markers))
                        && any_exists(path, &p.inside)
                    {
                        found
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push((p.rule, path.to_path_buf()));
                        return false;
                    }
                }
                // Nothing of interest lives inside these, and they can be huge.
                if name == "node_modules" || name == ".git" {
                    return false;
                }
                // Tool folders directly in the home folder (.rustup, .npm, ...) hold no projects.
                if entry.depth() == 1 && name.starts_with('.') {
                    return false;
                }
                // Never list cloud-only folders (listing could download them).
                if cfg!(target_os = "macos")
                    && std::fs::symlink_metadata(path)
                        .is_ok_and(|md| crate::scan::platform::is_cloud_only(&md))
                {
                    return false;
                }
                true
            });
        }
        let (done_tx, done_rx) = mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let folders_ref = &folders;
            let on_folders = &on_folders;
            scope.spawn(move || {
                while let Err(mpsc::RecvTimeoutError::Timeout) =
                    done_rx.recv_timeout(Duration::from_millis(150))
                {
                    on_folders(folders_ref.load(Ordering::Relaxed));
                }
            });
            builder.build_parallel().run(|| {
                Box::new(|_| {
                    if cancel.is_cancelled() {
                        WalkState::Quit
                    } else {
                        WalkState::Continue
                    }
                })
            });
            drop(done_tx);
        });
        cancel.check()?;
    }
    let mut found = std::mem::take(&mut *found.lock().unwrap_or_else(PoisonError::into_inner));
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::parse_rules;

    fn rule_set(text: &str) -> Vec<Rule> {
        parse_rules("test", text).unwrap()
    }

    #[test]
    fn rank_prefers_exact_paths_over_wildcards() {
        let rules = rule_set(
            r#"
            [[rule]]
            id = "t.generic"
            name = "g"
            description = "d"
            category = "system-cache"
            risk = "safe"
            paths = ["{cache}/*"]

            [[rule]]
            id = "t.pip"
            name = "p"
            description = "d"
            category = "package-cache"
            risk = "safe"
            paths = ["{cache}/pip"]
            "#,
        );
        assert!(rank(&rules[1]) < rank(&rules[0]));
    }

    #[test]
    fn leftovers_never_claim_what_another_rule_explains() {
        let rules = rule_set(
            r#"
            [[rule]]
            id = "t.cache"
            name = "c"
            description = "d"
            category = "system-cache"
            risk = "safe"
            paths = ["{cache}/*"]

            [[rule]]
            id = "t.left"
            name = "l"
            description = "d"
            category = "leftovers"
            risk = "review"
            provider = "app-leftovers"
            "#,
        );
        let item = |rule: &Rule, path: &str| Item {
            label: path.into(),
            action: Action::Delete {
                path: PathBuf::from(path),
                fingerprint: Fingerprint {
                    kind: crate::scan::NodeKind::Dir,
                    mtime: None,
                    len: None,
                },
            },
            size: 10,
            files: 1,
            newest_mtime: None,
            risk: rule.risk,
            permanent: false,
            rule_id: rule.id.clone(),
            category: rule.category,
        };
        // The leftover is listed first; the cache rule still keeps the path.
        let mut findings = vec![
            finding_from(
                &rules[1],
                vec![item(&rules[1], "/c/npm-cache"), item(&rules[1], "/c/Gone")],
                None,
                (0, 0),
            )
            .unwrap(),
            finding_from(
                &rules[0],
                vec![item(&rules[0], "/c/npm-cache")],
                None,
                (0, 0),
            )
            .unwrap(),
        ];
        dedupe(&mut findings);
        assert_eq!(findings[0].items.len(), 1);
        assert_eq!(findings[0].items[0].label, "/c/Gone");
        assert_eq!(findings[1].items.len(), 1);
    }
}
