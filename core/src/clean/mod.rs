//! Cleaning: build a plan, preview it, then execute it.
//!
//! 1. [`CleanPlan::build`] runs every item through the [`SafetyGuard`]. Refused items are
//!    listed with the reason and never deleted.
//! 2. The plan is shown to the user: exact paths, sizes, and (on request) every file.
//! 3. [`execute`] re-checks each item and then, depending on [`Mode`], does nothing (dry
//!    run), moves it to the system trash (default) or deletes it permanently.
//! 4. Every real clean is appended to the clean log ([`journal`]).

pub mod journal;

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::analyze::{Action, Item, now_secs};
use crate::providers::ProviderOp;
use crate::safety::{Approved, Origin, Refusal, SafetyGuard};
use crate::scan::CancelToken;
use crate::{Error, Result};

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
    pub path: Option<PathBuf>,
    /// Reason.
    pub reason: Refusal,
    /// Reason as text.
    pub message: String,
    /// Whether "Force" can clean it anyway (see [`Refusal::overridable`]).
    pub overridable: bool,
    /// The item, kept so the plan can be forced later.
    #[serde(skip)]
    item: Option<Item>,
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
    /// Checks every item with the guard. Items nested inside another selected item are
    /// merged into it, so nothing is deleted twice.
    pub fn build(items: Vec<Item>, origin: Origin, guard: &SafetyGuard) -> CleanPlan {
        let mut paths: Vec<PathBuf> = items
            .iter()
            .filter_map(|i| i.path().map(Path::to_path_buf))
            .collect();
        paths.sort();
        let mut entries = Vec::new();
        let mut refused = Vec::new();
        let mut seen_ops = Vec::new();
        for item in items {
            match &item.action {
                Action::Delete { path, fingerprint } => {
                    let nested = paths
                        .iter()
                        .any(|other| other != path && path.starts_with(other));
                    if nested {
                        continue;
                    }
                    if entries
                        .iter()
                        .any(|e: &PlanEntry| e.path() == Some(path.as_path()))
                    {
                        continue;
                    }
                    match guard.approve(path, Some(fingerprint), origin) {
                        Ok(approved) => entries.push(PlanEntry {
                            item,
                            target: Target::Path(approved),
                        }),
                        Err(reason) => refused.push(Refused {
                            label: item.label.clone(),
                            path: Some(path.clone()),
                            message: reason.to_string(),
                            overridable: reason.overridable(),
                            reason,
                            item: Some(item),
                        }),
                    }
                }
                Action::Provider { op } => {
                    if seen_ops.contains(op) {
                        continue;
                    }
                    seen_ops.push(*op);
                    let op = *op;
                    entries.push(PlanEntry {
                        item,
                        target: Target::Provider(op),
                    });
                }
            }
        }
        entries.sort_by_key(|e| std::cmp::Reverse(e.item.size));
        CleanPlan {
            entries,
            refused,
            origin,
        }
    }

    /// "Force": moves every refused item whose protection is soft into the plan. Hard
    /// protections still apply, and each forced item is checked again right before it is
    /// cleaned. Returns how many items were added.
    pub fn force(&mut self, guard: &SafetyGuard) -> usize {
        let mut added = 0;
        let mut still_refused = Vec::new();
        for refused in std::mem::take(&mut self.refused) {
            let candidate = refused
                .item
                .as_ref()
                .filter(|_| refused.overridable)
                .and_then(|item| {
                    let Action::Delete { path, fingerprint } = &item.action else {
                        return None;
                    };
                    Some(guard.approve_with(path, Some(fingerprint), self.origin, true))
                });
            match candidate {
                Some(Ok(approved)) => {
                    if let Some(item) = refused.item {
                        self.entries.push(PlanEntry {
                            item,
                            target: Target::Path(approved),
                        });
                        added += 1;
                    }
                }
                Some(Err(reason)) => still_refused.push(Refused {
                    message: reason.to_string(),
                    overridable: reason.overridable(),
                    reason,
                    ..refused
                }),
                None => still_refused.push(refused),
            }
        }
        self.refused = still_refused;
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.item.size));
        added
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
    pub path: Option<PathBuf>,
    /// Bytes of the item.
    pub size: u64,
    /// Rule that found it, if any.
    pub rule_id: String,
    /// What happened.
    pub outcome: Outcome,
}

/// Result of [`execute`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanReport {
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

/// Moves a path to the system trash.
fn move_to_trash(path: &Path) -> std::result::Result<(), String> {
    #[allow(unused_mut)]
    let mut context = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        // NSFileManager does not need Finder automation permission (see DECISIONS.md).
        context.set_delete_method(DeleteMethod::NsFileManager);
    }
    context.delete(path).map_err(|e| e.to_string())
}

/// Deletes a path permanently. Symlinks are removed as links, never followed.
fn delete_permanently(path: &Path) -> std::io::Result<()> {
    let md = std::fs::symlink_metadata(path)?;
    if md.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Cleans the plan. Each path is checked by the guard again right before it is touched.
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
    let started = Instant::now();
    let started_at = now_secs();
    let total = plan.entries.len();
    let mut results = Vec::with_capacity(total);
    for (done, entry) in plan.entries.iter().enumerate() {
        on_progress(&CleanProgress {
            done,
            total,
            current: entry.item.label.clone(),
        });
        let outcome = if cancel.is_cancelled() {
            Outcome::Skipped {
                reason: "cancelled".into(),
            }
        } else {
            clean_entry(entry, options, guard)
        };
        results.push(EntryResult {
            label: entry.item.label.clone(),
            path: entry.path().map(Path::to_path_buf),
            size: entry.item.size,
            rule_id: entry.item.rule_id.clone(),
            outcome,
        });
    }
    on_progress(&CleanProgress {
        done: total,
        total,
        current: String::new(),
    });
    let freed_bytes = results
        .iter()
        .filter(|r| r.outcome.freed())
        .map(|r| r.size)
        .sum();
    let count = |f: fn(&Outcome) -> bool| results.iter().filter(|r| f(&r.outcome)).count();
    CleanReport {
        mode: options.mode,
        started_at,
        duration_ms: started.elapsed().as_millis() as u64,
        freed_bytes,
        cleaned: count(Outcome::freed),
        skipped: count(|o| matches!(o, Outcome::Skipped { .. })),
        failed: count(|o| matches!(o, Outcome::Failed { .. })),
        results,
    }
}

fn clean_entry(entry: &PlanEntry, options: CleanOptions, guard: &SafetyGuard) -> Outcome {
    if options.mode == Mode::DryRun {
        return Outcome::Skipped {
            reason: "dry run".into(),
        };
    }
    match &entry.target {
        Target::Provider(op) => {
            if !options.confirm_permanent {
                return Outcome::Skipped {
                    reason: "permanent action not confirmed".into(),
                };
            }
            match op.execute() {
                Ok(()) => Outcome::Deleted,
                Err(e) => Outcome::Failed {
                    error: e.to_string(),
                },
            }
        }
        Target::Path(approved) => {
            if options.mode == Mode::Permanent && !options.confirm_permanent {
                return Outcome::Skipped {
                    reason: "permanent deletion not confirmed".into(),
                };
            }
            // Second check, immediately before touching the file system.
            let fresh = match guard.approve_with(
                approved.path(),
                Some(&approved.fingerprint()),
                approved.origin(),
                approved.forced(),
            ) {
                Ok(fresh) => fresh,
                Err(reason) => {
                    return Outcome::Skipped {
                        reason: reason.to_string(),
                    };
                }
            };
            match options.mode {
                Mode::Trash => match move_to_trash(fresh.path()) {
                    Ok(()) => Outcome::Trashed,
                    Err(error) => Outcome::Failed { error },
                },
                Mode::Permanent => match delete_permanently(fresh.path()) {
                    Ok(()) => Outcome::Deleted,
                    Err(e) => Outcome::Failed {
                        error: e.to_string(),
                    },
                },
                Mode::DryRun => Outcome::Skipped {
                    reason: "dry run".into(),
                },
            }
        }
    }
}

/// Builds items for paths the user picked by hand (large files, duplicates, ...).
pub fn items_for_paths(paths: &[PathBuf], cancel: &CancelToken) -> Vec<Item> {
    paths
        .iter()
        .filter_map(|path| {
            let m = crate::scan::measure(path, cancel).ok()?;
            Some(Item {
                label: path.display().to_string(),
                action: Action::Delete {
                    path: path.clone(),
                    fingerprint: m.fingerprint,
                },
                size: m.size,
                files: m.files,
                newest_mtime: m.newest_mtime,
                risk: crate::rules::Risk::Review,
                permanent: false,
                rule_id: "user".into(),
                category: crate::rules::Category::SystemCache,
            })
        })
        .collect()
}
