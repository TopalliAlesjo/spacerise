//! Cleaning: build a plan, preview it, then execute it.
//!
//! 1. [`CleanPlan::build`] runs every item through the [`SafetyGuard`]. Refused items are
//!    listed with the reason and never deleted. For what a search found, what the search said
//!    must still be true, now and at step 3 ([`CleanPlan::for_duplicates`] and the ones after it).
//! 2. The plan is shown to the user: exact paths, sizes, and (on request) every file.
//! 3. [`execute`] re-checks each item and then, depending on [`Mode`], does nothing (dry
//!    run), moves it to the system trash (default) or deletes it permanently.
//! 4. Every real clean is appended to the clean log ([`journal`]), and noted item by item while it
//!    goes on ([`running`]).
//! 5. What went to the trash can be put back ([`restore`]) or deleted for good ([`purge`]).

mod claim;
pub mod journal;
pub mod purge;
pub mod restore;
pub mod running;
pub mod trashed;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::analyze::{Action, Item, now_secs};
use crate::apps::{Scope, reasons, refusal};
use crate::delete::{self, Cause, Failure, StopAt};
use crate::finders::FoundFile;
use crate::finders::duplicates::{DuplicateFile, DuplicateGroup};
use crate::finders::empty::EmptyFolder;
use crate::inspect::Verify;
use crate::providers::ProviderOp;
use crate::rules::Risk;
use crate::safety::{Approved, Origin, Refusal, SafetyGuard, normalise};
use crate::scan::{CancelToken, Fingerprint, NodeKind, fingerprint};
use crate::{Error, Result};
use claim::Claim;
use running::Running;
use trashed::{Moved, Trashed, locate, move_to_trash};

/// How to clean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Report what would happen; change nothing.
    DryRun,
    /// Move files and folders to the system trash (default).
    Trash,
    /// Delete files and folders permanently.
    Permanent,
}

/// What an entry of the plan will do.
#[derive(Debug, Clone)]
enum Target {
    Path(Approved),
    Provider(ProviderOp),
}

/// One approved entry of a plan.
#[derive(Debug, Clone)]
pub struct PlanEntry {
    item: Item,
    target: Target,
    /// What must still be true of it, when a search found it.
    claim: Option<Claim>,
}

impl PlanEntry {
    /// The item as analysed.
    pub fn item(&self) -> &Item {
        &self.item
    }
    /// The approved path, for file and folder items.
    pub fn path(&self) -> Option<&Path> {
        match &self.target {
            Target::Path(approved) => Some(approved.path()),
            Target::Provider(_) => None,
        }
    }
    /// Whether soft protections were overridden for this entry ("Force").
    pub fn is_forced(&self) -> bool {
        matches!(&self.target, Target::Path(approved) if approved.forced())
    }
    /// Whether the contents must be exactly the ones previewed. Caches marked Safe are
    /// exempt: apps rewrite them all the time.
    fn compares_contents(&self) -> bool {
        matches!(&self.target, Target::Path(approved) if approved.origin() != Origin::Rule)
            || self.item.risk != Risk::Safe
    }
    /// The app being uninstalled, when this entry is part of one.
    fn scope(&self) -> Option<&Arc<Scope>> {
        match &self.target {
            Target::Path(approved) => approved.scope(),
            Target::Provider(_) => None,
        }
    }
    /// Whether this is the bundle of an app being uninstalled (not its data).
    fn is_app(&self) -> bool {
        self.scope().is_some_and(|s| self.path() == Some(s.app()))
    }
    /// Whether this entry bypasses the trash whatever the mode.
    pub fn is_permanent(&self) -> bool {
        matches!(self.target, Target::Provider(_))
    }
}

/// An item that will not be cleaned, and why.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refused {
    /// Item label.
    pub label: String,
    /// Path, when the item is a path.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub path: Option<PathBuf>,
    /// Reason.
    pub reason: Refusal,
    /// Reason as text.
    pub message: String,
    /// Whether "Force" can clean it anyway (see [`Refusal::overridable`]).
    pub overridable: bool,
    /// DLLs and drivers to verify by hand, when that is the reason.
    pub verify: Option<Verify>,
    /// The item, kept so the plan can be forced later.
    #[serde(skip)]
    item: Option<Item>,
    /// What must still be true of it, forced or not.
    #[serde(skip)]
    claim: Option<Claim>,
}

impl Refused {
    fn new(item: Item, reason: Refusal) -> Refused {
        Refused {
            label: item.label.clone(),
            path: item.path().map(Path::to_path_buf),
            message: reason.to_string(),
            overridable: reason.overridable(),
            verify: reason.verify(),
            reason,
            item: Some(item),
            claim: None,
        }
    }
}

/// An entry for an approved path. The preview shows what the guard just measured, which is
/// also what is compared right before cleaning.
fn path_entry(mut item: Item, approved: Approved) -> PlanEntry {
    let measure = approved.measure();
    item.size = measure.size;
    item.files = measure.files;
    item.newest_mtime = measure.newest_mtime;
    PlanEntry {
        item,
        target: Target::Path(approved),
        claim: None,
    }
}

/// Whether what a search said about `path` is still true.
fn check_claim(claim: Option<&Claim>, path: &Path) -> std::result::Result<(), Refusal> {
    claim.map_or(Ok(()), |c| c.check(path))
}

/// Whether a folder above `path` is in `paths`.
fn is_inside_any(path: &Path, paths: &HashSet<PathBuf>) -> bool {
    path.ancestors().skip(1).any(|a| paths.contains(a))
}

/// The exact list of what a clean will touch. Only built by [`CleanPlan::build`].
#[derive(Debug, Clone)]
pub struct CleanPlan {
    entries: Vec<PlanEntry>,
    refused: Vec<Refused>,
    origin: Origin,
}

/// Serializable summary of a plan for previews.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanSummary {
    /// Items that will be cleaned.
    pub entries: Vec<PlanEntryView>,
    /// Items that will be skipped.
    pub refused: Vec<Refused>,
    /// Bytes freed by all entries.
    pub total_bytes: u64,
    /// Bytes that go to the trash (recoverable).
    pub trash_bytes: u64,
    /// Bytes removed permanently whatever the mode (Docker, emptying the trash, ...).
    pub permanent_bytes: u64,
    /// Whether the entries can only go to the trash (uninstalling an app), whatever the mode.
    pub trash_only: bool,
}

/// One entry in a [`PlanSummary`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanEntryView {
    /// Position in the plan.
    pub index: usize,
    /// Added with "Force".
    pub forced: bool,
    /// The item.
    #[serde(flatten)]
    pub item: Item,
}

impl CleanPlan {
    /// Checks every item with the guard. Items nested inside another approved item are
    /// merged into it, so nothing is deleted twice. Items inside a refused one are checked
    /// on their own, except that a selected folder with DLLs is kept whole.
    pub fn build(items: Vec<Item>, origin: Origin, guard: &SafetyGuard) -> CleanPlan {
        let items = items.into_iter().map(|item| (item, None)).collect();
        Self::build_claimed(items, origin, guard)
    }

    /// The plan for copies the user selected among the results of a search. Each one only goes
    /// while a copy that is not selected stays, both as the search saw them. `None` when one of
    /// the paths is not in these results.
    pub fn for_duplicates(
        groups: &[DuplicateGroup],
        selected: &[PathBuf],
        guard: &SafetyGuard,
    ) -> Option<CleanPlan> {
        let chosen: HashSet<&PathBuf> = selected.iter().collect();
        // A copy in the trash goes when it is emptied.
        let trash = &guard.config().trash;
        let trashed = |f: &&DuplicateFile| trashed::trash_around(&f.path, trash).is_some();
        let copies = groups.iter().flat_map(|group| {
            let (go, stay): (Vec<&DuplicateFile>, Vec<&DuplicateFile>) =
                group.files.iter().partition(|f| chosen.contains(&f.path));
            let kept: Arc<[DuplicateFile]> = if go.is_empty() {
                Arc::default()
            } else {
                stay.into_iter().filter(|f| !trashed(f)).cloned().collect()
            };
            go.into_iter().map(move |file| {
                let claim = Claim::Copy {
                    seen: file.seen,
                    kept: Arc::clone(&kept),
                };
                (
                    file.path.clone(),
                    (Some(file.seen.fingerprint), Some(claim)),
                )
            })
        });
        Self::build_found(selected, copies, guard)
    }

    /// The plan for large files, old files or screenshots the user selected: one that changed
    /// since the search is skipped, unless forced. `None` as in [`CleanPlan::for_duplicates`].
    pub fn for_files(
        files: &[FoundFile],
        selected: &[PathBuf],
        guard: &SafetyGuard,
    ) -> Option<CleanPlan> {
        let files = files.iter().map(|f| (f.path.clone(), (Some(f.seen), None)));
        Self::build_found(selected, files, guard)
    }

    /// The plan for empty folders the user selected. One that holds something by now stays.
    /// `None` as in [`CleanPlan::for_duplicates`].
    pub fn for_empty_folders(
        folders: &[EmptyFolder],
        selected: &[PathBuf],
        guard: &SafetyGuard,
    ) -> Option<CleanPlan> {
        let folders = folders
            .iter()
            .map(|f| (f.path.clone(), (None, Some(Claim::EmptyFolder))));
        Self::build_found(selected, folders, guard)
    }

    /// Items as the search saw them, or as they are now where it only has a claim.
    fn build_found(
        selected: &[PathBuf],
        known: impl Iterator<Item = (PathBuf, (Option<Fingerprint>, Option<Claim>))>,
        guard: &SafetyGuard,
    ) -> Option<CleanPlan> {
        let items = claim::find_all(selected, known)?
            .into_iter()
            .map(|(path, (look, claim))| {
                let path = normalise(&path);
                // One that is gone is refused below, with the reason.
                let look = look.or_else(|| fingerprint(&path).ok()).unwrap_or(UNKNOWN);
                (item_for_path(&path, look), claim)
            })
            .collect();
        Some(Self::build_claimed(items, Origin::User, guard))
    }

    fn build_claimed(
        items: Vec<(Item, Option<Claim>)>,
        origin: Origin,
        guard: &SafetyGuard,
    ) -> CleanPlan {
        let mut plan = CleanPlan {
            entries: Vec::new(),
            refused: Vec::new(),
            origin,
        };
        let mut seen_ops = Vec::new();
        let mut candidates = Vec::new();
        for (item, claim) in items {
            match &item.action {
                Action::Delete { path, fingerprint } => {
                    candidates.push((normalise(path), *fingerprint, item, claim));
                }
                Action::Provider { op } => {
                    if seen_ops.contains(op) {
                        continue;
                    }
                    seen_ops.push(*op);
                    let op = *op;
                    match op.check(guard) {
                        Ok(()) => plan.entries.push(PlanEntry {
                            item,
                            target: Target::Provider(op),
                            claim: None,
                        }),
                        Err(reason) => plan.refused.push(Refused::new(item, reason)),
                    }
                }
            }
        }
        // Parents first, so each item knows whether a folder above it was approved.
        candidates.sort_by_key(|(path, ..)| path.components().count());
        let mut seen: HashSet<PathBuf> = HashSet::new();
        let mut approved_paths: HashSet<PathBuf> = HashSet::new();
        let mut kept_whole: HashMap<PathBuf, Refusal> = HashMap::new();
        for (path, fingerprint, item, claim) in candidates {
            if !seen.insert(path.clone()) || is_inside_any(&path, &approved_paths) {
                continue;
            }
            // A selected folder with DLLs is kept whole, so nothing in it goes either.
            if let Some(reason) = path.ancestors().skip(1).find_map(|a| kept_whole.get(a)) {
                plan.refused.push(Refused::new(item, reason.clone()));
                continue;
            }
            let checked = check_claim(claim.as_ref(), &path)
                .and_then(|()| guard.approve(&path, Some(&fingerprint), origin));
            match checked {
                Ok(approved) => {
                    approved_paths.insert(path);
                    plan.entries.push(PlanEntry {
                        claim,
                        ..path_entry(item, approved)
                    });
                }
                Err(reason) => {
                    if matches!(reason, Refusal::NeedsVerification { .. }) {
                        kept_whole.insert(path, reason.clone());
                    }
                    plan.refused.push(Refused {
                        claim,
                        ..Refused::new(item, reason)
                    });
                }
            }
        }
        plan.sort();
        plan
    }

    /// The plan that uninstalls an app: its bundle and the data in its scope. When the app
    /// cannot go, nothing does. `scope` is the reason instead when that is already known.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn uninstall(
        app: &Path,
        scope: std::result::Result<Scope, Refusal>,
        guard: &SafetyGuard,
    ) -> CleanPlan {
        let mut plan = CleanPlan {
            entries: Vec::new(),
            refused: Vec::new(),
            origin: Origin::Uninstall,
        };
        let item = |path: &Path| Item {
            rule_id: "uninstall".into(),
            category: crate::rules::Category::Leftovers,
            ..item_for_path(path, UNKNOWN)
        };
        let mut refuse = |path: &Path, reason: Refusal| {
            // Nothing here can be forced, so no item is kept for it.
            plan.refused.push(Refused {
                overridable: false,
                item: None,
                ..Refused::new(item(path), reason)
            });
        };
        let approve = |path: &Path, scope: &Arc<Scope>| {
            let approved = guard.approve_app(path, None, scope)?;
            let item = Item {
                action: Action::Delete {
                    path: path.to_path_buf(),
                    fingerprint: approved.fingerprint(),
                },
                ..item(path)
            };
            Ok::<_, Refusal>(path_entry(item, approved))
        };
        let scope = match scope {
            Ok(scope) => Arc::new(scope),
            Err(reason) => {
                refuse(app, reason);
                return plan;
            }
        };
        match approve(scope.app(), &scope) {
            Ok(entry) => plan.entries.push(entry),
            Err(reason) => {
                refuse(app, reason);
                for path in scope.data() {
                    refuse(path, refusal(reasons::DATA_KEPT));
                }
                return plan;
            }
        }
        for path in scope.data() {
            match approve(path, &scope) {
                Ok(entry) => plan.entries.push(entry),
                Err(reason) => refuse(path, reason),
            }
        }
        for path in scope.unsure() {
            refuse(path, refusal(reasons::DATA_UNSURE));
        }
        plan.sort();
        plan
    }

    fn sort(&mut self) {
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.item.size));
    }

    /// "Force": moves every refused item whose protection is soft into the plan. Hard
    /// protections still apply, and each forced item is checked again right before it is
    /// cleaned. Returns how many items were added.
    pub fn force(&mut self, guard: &SafetyGuard) -> usize {
        if self.origin == Origin::Uninstall {
            return 0;
        }
        let forced = |plan: &CleanPlan| plan.entries.iter().filter(|e| e.is_forced()).count();
        let before = forced(self);
        let mut still_refused = Vec::new();
        for mut refused in std::mem::take(&mut self.refused) {
            let item = refused.item.take_if(|_| refused.overridable);
            let Some(item) = item else {
                still_refused.push(refused);
                continue;
            };
            let Action::Delete { path, fingerprint } = &item.action else {
                still_refused.push(Refused::new(item, refused.reason));
                continue;
            };
            let claim = refused.claim;
            let checked = check_claim(claim.as_ref(), path)
                .and_then(|()| guard.approve_with(path, Some(fingerprint), self.origin, true));
            match checked {
                Ok(approved) => self.entries.push(PlanEntry {
                    claim,
                    ..path_entry(item, approved)
                }),
                Err(reason) => still_refused.push(Refused {
                    claim,
                    ..Refused::new(item, reason)
                }),
            }
        }
        self.refused = still_refused;
        // A forced folder takes in the items below it.
        let paths: HashSet<PathBuf> = self
            .entries
            .iter()
            .filter_map(|e| e.path().map(Path::to_path_buf))
            .collect();
        self.entries
            .retain(|e| e.path().is_none_or(|p| !is_inside_any(p, &paths)));
        self.refused.retain(|r| {
            r.path
                .as_ref()
                .is_none_or(|p| !is_inside_any(&normalise(p), &paths))
        });
        self.sort();
        forced(self).saturating_sub(before)
    }

    /// Approved entries, largest first.
    pub fn entries(&self) -> &[PlanEntry] {
        &self.entries
    }

    /// Refused items.
    pub fn refused(&self) -> &[Refused] {
        &self.refused
    }

    /// Whether there is nothing to clean.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Serializable summary for previews.
    pub fn summary(&self) -> PlanSummary {
        let total_bytes = self.entries.iter().map(|e| e.item.size).sum();
        let permanent_bytes = self
            .entries
            .iter()
            .filter(|e| e.is_permanent())
            .map(|e| e.item.size)
            .sum();
        PlanSummary {
            entries: self
                .entries
                .iter()
                .enumerate()
                .map(|(index, e)| PlanEntryView {
                    index,
                    forced: e.is_forced(),
                    item: e.item.clone(),
                })
                .collect(),
            refused: self.refused.clone(),
            total_bytes,
            trash_bytes: total_bytes - permanent_bytes,
            permanent_bytes,
            trash_only: self.origin == Origin::Uninstall,
        }
    }

    /// Every file an entry would remove, for the detailed preview (at most `limit`).
    /// Returns the files and whether the list was cut.
    pub fn list_files(&self, index: usize, limit: usize) -> Result<(Vec<PathBuf>, bool)> {
        let entry = self
            .entries
            .get(index)
            .ok_or_else(|| Error::InvalidInput("no such plan entry".into()))?;
        let Some(path) = entry.path() else {
            return Ok((Vec::new(), false));
        };
        let mut files = Vec::new();
        let mut truncated = false;
        let walker = ignore::WalkBuilder::new(path)
            .standard_filters(false)
            .hidden(false)
            .follow_links(false)
            .same_file_system(true)
            .build();
        for entry in walker.flatten() {
            if entry.file_type().is_some_and(|t| !t.is_dir()) {
                if files.len() >= limit {
                    truncated = true;
                    break;
                }
                files.push(entry.into_path());
            }
        }
        Ok((files, truncated))
    }
}

/// Options for [`execute`].
#[derive(Debug, Clone, Copy)]
pub struct CleanOptions {
    /// What to do with files and folders.
    pub mode: Mode,
    /// The user explicitly confirmed permanent deletion. Required for [`Mode::Permanent`]
    /// and for provider operations (Docker, emptying the trash), which are always permanent.
    pub confirm_permanent: bool,
}

/// What happened to one entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum Outcome {
    /// Moved to the trash.
    Trashed,
    /// Deleted permanently.
    Deleted,
    /// Not touched (dry run, missing confirmation, ...).
    Skipped {
        /// Why.
        reason: String,
    },
    /// Cleaning failed; the item is untouched or partly removed.
    Failed {
        /// Error message.
        error: String,
    },
}

impl Outcome {
    /// Whether space was freed.
    pub fn freed(&self) -> bool {
        matches!(self, Outcome::Trashed | Outcome::Deleted)
    }
}

/// Result for one entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryResult {
    /// Item label.
    pub label: String,
    /// Path, when the item is a path.
    #[serde(default, with = "crate::path_serde")]
    pub path: Option<PathBuf>,
    /// Bytes of the item.
    pub size: u64,
    /// Rule that found it, if any.
    pub rule_id: String,
    /// What happened.
    pub outcome: Outcome,
    /// Bytes removed permanently before a deletion that ended early (0 otherwise).
    #[serde(default)]
    pub partly_freed: u64,
    /// Where the item is in the trash, when known: what an undo needs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trashed: Option<Trashed>,
    /// Whether it was put back since. Only set in records read from the clean log.
    #[serde(default)]
    pub restored: bool,
}

/// Result of [`execute`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanReport {
    /// Name of this clean in the log, for an undo. `None` until it is logged, and when
    /// nothing in it can be put back.
    #[serde(default)]
    pub id: Option<String>,
    /// Mode used.
    pub mode: Mode,
    /// Unix seconds when cleaning started.
    pub started_at: i64,
    /// Wall-clock duration in milliseconds.
    pub duration_ms: u64,
    /// Bytes freed (moved to the trash counts as freed from this folder).
    pub freed_bytes: u64,
    /// Entries cleaned.
    pub cleaned: usize,
    /// Entries skipped.
    pub skipped: usize,
    /// Entries that failed.
    pub failed: usize,
    /// Per-entry results.
    pub results: Vec<EntryResult>,
}

impl CleanReport {
    /// Counts what happened to each entry.
    fn new(mode: Mode, started_at: i64, duration_ms: u64, results: Vec<EntryResult>) -> Self {
        let freed = |r: &EntryResult| {
            if r.outcome.freed() {
                r.size
            } else {
                r.partly_freed
            }
        };
        let count = |f: fn(&Outcome) -> bool| results.iter().filter(|r| f(&r.outcome)).count();
        CleanReport {
            id: None,
            mode,
            started_at,
            duration_ms,
            freed_bytes: results.iter().map(freed).fold(0, u64::saturating_add),
            cleaned: count(Outcome::freed),
            skipped: count(|o| matches!(o, Outcome::Skipped { .. })),
            failed: count(|o| matches!(o, Outcome::Failed { .. })),
            results,
        }
    }

    /// Whether anything in it can be put back.
    pub fn can_undo(&self) -> bool {
        self.results.iter().any(|r| r.trashed.is_some())
    }
}

/// Progress of [`execute`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanProgress {
    /// Entries done.
    pub done: usize,
    /// Total entries.
    pub total: usize,
    /// Label of the entry being cleaned.
    pub current: String,
}

/// Tells how a permanent deletion went, and how many bytes went with it when it ended early.
/// `remaining` measures what is left; it only runs in that case.
fn deletion_outcome(
    result: std::result::Result<(), Failure>,
    before: u64,
    remaining: impl FnOnce() -> Option<u64>,
) -> (Outcome, u64) {
    let Err(Failure { cause, removed }) = result else {
        return (Outcome::Deleted, 0);
    };
    if removed == 0 {
        let outcome = match cause {
            Cause::Refused(_) => Outcome::Skipped {
                reason: cause.to_string(),
            },
            Cause::Failed(error) => Outcome::Failed { error },
        };
        return (outcome, 0);
    }
    let freed = remaining().map_or(0, |left| before.saturating_sub(left));
    let error = format!(
        "partly removed ({}), then stopped: {cause}",
        crate::size::format_bytes(freed)
    );
    (Outcome::Failed { error }, freed)
}

/// Cleans the plan without logging it. Each path is checked by the guard again right before it
/// is touched.
pub fn execute<F>(
    plan: &CleanPlan,
    options: CleanOptions,
    guard: &SafetyGuard,
    cancel: &CancelToken,
    on_progress: F,
) -> CleanReport
where
    F: Fn(&CleanProgress),
{
    run(plan, options, guard, cancel, now_secs(), None, on_progress)
}

/// Like [`execute`], and logs the clean, unless it is a dry run. What was done is noted while it
/// goes on, so that even a clean that is cut short can be undone. A log that cannot be written
/// does not stop the clean: that error comes with the report.
pub fn execute_logged<F>(
    plan: &CleanPlan,
    options: CleanOptions,
    guard: &SafetyGuard,
    cancel: &CancelToken,
    journal: Result<journal::Journal>,
    source: &str,
    on_progress: F,
) -> (CleanReport, Result<()>)
where
    F: Fn(&CleanProgress),
{
    let started_at = now_secs();
    let clean = |running: Option<&mut Running>| {
        run(
            plan,
            options,
            guard,
            cancel,
            started_at,
            running,
            on_progress,
        )
    };
    if options.mode == Mode::DryRun {
        return (clean(None), Ok(()));
    }
    let journal = match journal {
        Ok(journal) => journal,
        Err(e) => return (clean(None), Err(e)),
    };
    match journal.start(source, options.mode, started_at) {
        Ok(mut running) => {
            let mut report = clean(Some(&mut running));
            let logged = journal.finish(running, source, &mut report);
            (report, logged)
        }
        Err(_) => {
            let mut report = clean(None);
            let logged = journal.log(source, &mut report);
            (report, logged)
        }
    }
}

fn run<F>(
    plan: &CleanPlan,
    options: CleanOptions,
    guard: &SafetyGuard,
    cancel: &CancelToken,
    started_at: i64,
    mut running: Option<&mut Running>,
    on_progress: F,
) -> CleanReport
where
    F: Fn(&CleanProgress),
{
    let started = Instant::now();
    let total = plan.entries.len();
    let mut results = Vec::with_capacity(total);
    let mut moved = Vec::with_capacity(total);
    // The trash is emptied first: what this clean moves there must stay recoverable.
    // An app goes before its data, which only follows if the app really went.
    let goes_first =
        |e: &&PlanEntry| matches!(e.target, Target::Provider(ProviderOp::EmptyTrash)) || e.is_app();
    let (first, rest): (Vec<_>, Vec<_>) = plan.entries.iter().partition(goes_first);
    let mut app_gone = false;
    for (done, entry) in first.into_iter().chain(rest).enumerate() {
        on_progress(&CleanProgress {
            done,
            total,
            current: entry.item.label.clone(),
        });
        let mut result = EntryResult {
            label: entry.item.label.clone(),
            path: entry.path().map(Path::to_path_buf),
            size: entry.item.size,
            rule_id: entry.item.rule_id.clone(),
            outcome: Outcome::Failed {
                error: running::INTERRUPTED.into(),
            },
            partly_freed: 0,
            trashed: None,
            restored: false,
        };
        let mut landed = None;
        (result.outcome, result.partly_freed) = if cancel.is_cancelled() {
            let reason = "cancelled".into();
            (Outcome::Skipped { reason }, 0)
        } else if options.mode == Mode::Trash
            && entry.scope().is_some()
            && !entry.is_app()
            && !app_gone
        {
            let reason = reasons::DATA_KEPT.into();
            (Outcome::Skipped { reason }, 0)
        } else {
            if let Some(running) = &mut running {
                running.about_to(done, &result);
            }
            clean_entry(entry, options, guard, cancel, &mut landed)
        };
        app_gone |= entry.is_app() && result.outcome == Outcome::Trashed;
        result.trashed = landed.as_ref().and_then(Moved::settled);
        if let Some(running) = &mut running {
            running.done(done, &result, landed.as_ref());
        }
        // One for each result, whatever happened to it.
        moved.push(landed.filter(|_| result.trashed.is_none()));
        results.push(result);
    }
    for (result, trashed) in results.iter_mut().zip(locate(moved, started_at)) {
        result.trashed = result.trashed.take().or(trashed);
    }
    on_progress(&CleanProgress {
        done: total,
        total,
        current: String::new(),
    });
    let duration_ms = started.elapsed().as_millis() as u64;
    CleanReport::new(options.mode, started_at, duration_ms, results)
}

/// Cleans one entry. The number is what a deletion that ended early removed, in bytes.
/// `moved` is set when the item went to the trash.
fn clean_entry(
    entry: &PlanEntry,
    options: CleanOptions,
    guard: &SafetyGuard,
    cancel: &CancelToken,
    moved: &mut Option<Moved>,
) -> (Outcome, u64) {
    let skipped = |reason: String| (Outcome::Skipped { reason }, 0);
    if options.mode == Mode::DryRun {
        return skipped("dry run".into());
    }
    match &entry.target {
        Target::Provider(op) => {
            if !options.confirm_permanent {
                return skipped("permanent action not confirmed".into());
            }
            // Checked again: something may have been trashed since the preview.
            if let Err(reason) = op.check(guard) {
                return skipped(reason.to_string());
            }
            let before = op.size(guard).unwrap_or(entry.item.size);
            deletion_outcome(op.execute(guard), before, || op.size(guard))
        }
        Target::Path(approved) => {
            if options.mode == Mode::Permanent && approved.origin() == Origin::Uninstall {
                return skipped(reasons::TRASH_ONLY.into());
            }
            if options.mode == Mode::Permanent && !options.confirm_permanent {
                return skipped("permanent deletion not confirmed".into());
            }
            if entry.is_app()
                && let Some(Err(reason)) = approved.scope().map(|s| s.recheck(guard))
            {
                return skipped(reason.to_string());
            }
            // First, because comparing copies takes time and the guard must have the last word.
            if let Some(claim) = &entry.claim
                && let Err(reason) = claim.confirm(approved.path(), cancel)
            {
                return skipped(reason);
            }
            // Second check, immediately before touching the file system.
            let fresh = match guard.recheck_with(approved, entry.compares_contents()) {
                Ok(fresh) => fresh,
                Err(reason) => return skipped(reason.to_string()),
            };
            let path = fresh.path();
            match options.mode {
                Mode::Trash => match move_to_trash(path) {
                    Ok(landed) => {
                        *moved = Some(landed);
                        (Outcome::Trashed, 0)
                    }
                    Err(error) => (Outcome::Failed { error }, 0),
                },
                Mode::Permanent => deletion_outcome(
                    delete::remove(path, StopAt::Protected),
                    fresh.measure().size,
                    || {
                        let left = crate::scan::measure(path, &CancelToken::new());
                        left.ok().map(|m| m.size)
                    },
                ),
                Mode::DryRun => skipped("dry run".into()),
            }
        }
    }
}

/// Builds items for paths the user picked by hand (large files, duplicates, ...). Paths that
/// do not exist are left out. Sizes stay at 0 here: [`CleanPlan::build`] fills them in while
/// it checks each path, so a folder is walked only once.
pub fn items_for_paths(paths: &[PathBuf], cancel: &CancelToken) -> Vec<Item> {
    paths
        .iter()
        .take_while(|_| !cancel.is_cancelled())
        .filter_map(|path| {
            let path = normalise(path);
            let fingerprint = fingerprint(&path).ok()?;
            Some(item_for_path(&path, fingerprint))
        })
        .collect()
}

/// Stands in for what the guard sees when it approves a path.
const UNKNOWN: Fingerprint = Fingerprint {
    kind: NodeKind::Other,
    mtime: None,
    len: None,
};

fn item_for_path(path: &Path, fingerprint: Fingerprint) -> Item {
    Item {
        label: path.display().to_string(),
        action: Action::Delete {
            path: path.to_path_buf(),
            fingerprint,
        },
        size: 0,
        files: 0,
        newest_mtime: None,
        risk: Risk::Review,
        permanent: false,
        rule_id: "user".into(),
        category: crate::rules::Category::SystemCache,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delete::hook;
    use crate::safety::GuardConfig;
    use std::fs;

    const PERMANENT: CleanOptions = CleanOptions {
        mode: Mode::Permanent,
        confirm_permanent: true,
    };

    /// A guard whose home and trash are in a temp folder.
    fn world() -> (tempfile::TempDir, PathBuf, SafetyGuard) {
        let dir = tempfile::tempdir().unwrap();
        // Windows would answer with a `\\?\` path.
        let root = if cfg!(windows) {
            dir.path().to_path_buf()
        } else {
            dir.path().canonicalize().unwrap()
        };
        fs::create_dir(root.join("home")).unwrap();
        let guard = SafetyGuard::new(GuardConfig {
            home: root.join("home"),
            trash: vec![root.join("trash")],
            ..GuardConfig::default()
        });
        (dir, root, guard)
    }

    fn write(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![b'x'; bytes]).unwrap();
    }

    /// Writes a file as soon as the first entry next to it is about to go: by then its folder
    /// has been listed, so only another look can find it.
    fn write_during_deletion(path: PathBuf) -> hook::Active {
        hook::set(move |entry| {
            if entry.parent() == path.parent() {
                write(&path, 10);
            }
        })
    }

    fn assert_stopped(report: &CleanReport, name: &str) {
        let result = &report.results[0];
        let Outcome::Failed { error } = &result.outcome else {
            panic!("{result:?}");
        };
        assert!(error.starts_with("partly removed ("), "{error}");
        assert!(error.contains("DLL") && error.ends_with(name), "{error}");
        assert_eq!((report.cleaned, report.failed), (0, 1));
        assert!(result.partly_freed >= 100_000 && result.partly_freed < result.size);
        assert_eq!(report.freed_bytes, result.partly_freed);
    }

    #[test]
    fn a_dll_written_while_deleting_survives() {
        let (_dir, root, guard) = world();
        let folder = root.join("home/build");
        for name in ["a", "b", "c"] {
            write(&folder.join("data").join(name), 100_000);
        }
        let items = items_for_paths(std::slice::from_ref(&folder), &CancelToken::new());
        let plan = CleanPlan::build(items, Origin::User, &guard);
        let _hook = write_during_deletion(folder.join("data/late.dll"));
        let report = execute(&plan, PERMANENT, &guard, &CancelToken::new(), |_| {});
        assert_stopped(&report, "late.dll");
        assert!(folder.join("data/late.dll").exists());
    }

    /// On Windows the shell empties the recycle bin, so there is nothing to interrupt.
    #[cfg(not(windows))]
    #[test]
    fn a_dll_trashed_while_emptying_survives() {
        let (_dir, root, guard) = world();
        write(&root.join("trash/old/a"), 100_000);
        write(&root.join("trash/old/b"), 100_000);
        let item = Item {
            label: "trash".into(),
            action: Action::Provider {
                op: ProviderOp::EmptyTrash,
            },
            size: 300_000,
            files: 2,
            newest_mtime: None,
            risk: Risk::Review,
            permanent: true,
            rule_id: "t".into(),
            category: crate::rules::Category::Trash,
        };
        let plan = CleanPlan::build(vec![item], Origin::Rule, &guard);
        let _hook = write_during_deletion(root.join("trash/old/late.sys"));
        let report = execute(&plan, PERMANENT, &guard, &CancelToken::new(), |_| {});
        assert_stopped(&report, "late.sys");
        assert!(root.join("trash/old/late.sys").exists());
    }
}
