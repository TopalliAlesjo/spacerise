//! Smart Clean commands: analyze with the rules, keep the result for selection.

use serde::Serialize;
use spacerise_core::Error;
use spacerise_core::analyze::{Analysis, AnalyzeOptions, AnalyzeProgress, Item, ToVerify, analyze};
use spacerise_core::rules::{Rule, RuleSet, select_rules};
use tauri::State;
use tauri::ipc::Channel;

use super::{CmdResult, err};
use crate::state::{AppState, lock};

/// An item with a stable id (its position in the analysis).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    id: usize,
    #[serde(flatten)]
    item: Item,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindingView {
    rule: Rule,
    size: u64,
    error: Option<String>,
    skipped_recent: usize,
    skipped_protected: usize,
    to_verify: Vec<ToVerify>,
    items: Vec<ItemView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisView {
    findings: Vec<FindingView>,
    total: u64,
    duration_ms: u64,
    warnings: Vec<String>,
}

/// Builds the view; ids follow `Analysis::items()` order, which the backend uses later.
fn view(analysis: &Analysis, warnings: Vec<String>) -> AnalysisView {
    let mut next = 0;
    let findings = analysis
        .findings
        .iter()
        .map(|f| FindingView {
            rule: f.rule.clone(),
            size: f.size,
            error: f.error.clone(),
            skipped_recent: f.skipped_recent,
            skipped_protected: f.skipped_protected,
            to_verify: f.to_verify.clone(),
            items: f
                .items
                .iter()
                .map(|item| {
                    let id = next;
                    next += 1;
                    ItemView {
                        id,
                        item: item.clone(),
                    }
                })
                .collect(),
        })
        .collect();
    AnalysisView {
        findings,
        total: analysis.total(),
        duration_ms: analysis.duration_ms,
        warnings,
    }
}

/// Runs Smart Clean analysis (deletes nothing). `categories` may be empty for all rules.
#[tauri::command]
pub async fn analyze_clean(
    state: State<'_, AppState>,
    categories: Vec<String>,
    on_progress: Channel<AnalyzeProgress>,
) -> CmdResult<AnalysisView> {
    let cancel = state.begin_operation()?;
    let worker_cancel = cancel.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let set = RuleSet::load_default();
        let rules = select_rules(&set.rules, &categories)?;
        let analysis = analyze(&rules, &AnalyzeOptions::detect(), &worker_cancel, |p| {
            let _ = on_progress.send(p.clone());
        })?;
        Ok::<_, Error>((analysis, set.warnings))
    })
    .await
    .map_err(err)?;
    match result {
        Ok((analysis, warnings)) => {
            let out = view(&analysis, warnings);
            *lock(&state.analysis) = Some(analysis);
            Ok(out)
        }
        Err(Error::Cancelled) => Err("cancelled".into()),
        Err(e) => Err(err(e)),
    }
}

// ── Preview and execution ────────────────────────────────────────────────────

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use spacerise_core::clean::journal::{Journal, Record};
use spacerise_core::clean::{
    CleanOptions, CleanPlan, CleanProgress, CleanReport, Mode, PlanSummary, execute_logged,
    items_for_paths,
};
use spacerise_core::safety::{Origin, SafetyGuard};
use spacerise_core::scan::CancelToken;

static NEXT_PLAN: AtomicU64 = AtomicU64::new(1);

/// A plan waiting for the user's decision.
pub struct StoredPlan {
    id: u64,
    plan: CleanPlan,
}

/// The preview shown before anything is cleaned.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanView {
    plan_id: u64,
    #[serde(flatten)]
    summary: PlanSummary,
}

pub(super) fn store_plan(state: &AppState, plan: CleanPlan) -> PlanView {
    let id = NEXT_PLAN.fetch_add(1, Ordering::Relaxed);
    let summary = plan.summary();
    *lock(&state.plan) = Some(StoredPlan { id, plan });
    PlanView {
        plan_id: id,
        summary,
    }
}

/// Builds the plan for Smart Clean items selected by id. Runs every item through the guard.
#[tauri::command]
pub async fn preview_clean(
    state: State<'_, AppState>,
    item_ids: Vec<usize>,
) -> CmdResult<PlanView> {
    let items: Vec<Item> = {
        let analysis = lock(&state.analysis);
        let analysis = analysis.as_ref().ok_or("Analyze first.")?;
        analysis
            .items()
            .enumerate()
            .filter(|(i, _)| item_ids.contains(i))
            .map(|(_, item)| item.clone())
            .collect()
    };
    let plan = tauri::async_runtime::spawn_blocking(move || {
        let guard = SafetyGuard::for_current_user()?;
        Ok::<_, Error>(CleanPlan::build(items, Origin::Rule, &guard))
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    Ok(store_plan(&state, plan))
}

/// Builds the plan for paths the user picked (space map, large and old files, duplicates).
#[tauri::command]
pub async fn preview_paths(state: State<'_, AppState>, paths: Vec<PathBuf>) -> CmdResult<PlanView> {
    let plan = tauri::async_runtime::spawn_blocking(move || {
        let guard = SafetyGuard::for_current_user()?;
        let items = items_for_paths(&paths, &CancelToken::new());
        Ok::<_, Error>(CleanPlan::build(items, Origin::User, &guard))
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    Ok(store_plan(&state, plan))
}

/// "Force": adds the items skipped by soft protections to the previewed plan. Hard
/// protections still apply. The UI asks for confirmation first (unless the user chose
/// "don't ask again" and the items go to the trash).
#[tauri::command]
pub async fn force_plan(state: State<'_, AppState>, plan_id: u64) -> CmdResult<PlanView> {
    let mut plan = {
        let stored = lock(&state.plan);
        match stored.as_ref() {
            Some(s) if s.id == plan_id => s.plan.clone(),
            _ => return Err("This preview is out of date. Review again.".into()),
        }
    };
    let plan = tauri::async_runtime::spawn_blocking(move || {
        let guard = SafetyGuard::for_current_user()?;
        plan.force(&guard);
        Ok::<_, Error>(plan)
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    Ok(store_plan(&state, plan))
}

/// Every file one plan entry would remove (capped), for the detailed preview.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanFiles {
    files: Vec<PathBuf>,
    truncated: bool,
}

#[tauri::command]
pub async fn plan_files(
    state: State<'_, AppState>,
    plan_id: u64,
    index: usize,
    limit: usize,
) -> CmdResult<PlanFiles> {
    let plan = {
        let stored = lock(&state.plan);
        match stored.as_ref() {
            Some(s) if s.id == plan_id => s.plan.clone(),
            _ => return Err("This preview is out of date. Review again.".into()),
        }
    };
    let (files, truncated) =
        tauri::async_runtime::spawn_blocking(move || plan.list_files(index, limit))
            .await
            .map_err(err)?
            .map_err(err)?;
    Ok(PlanFiles { files, truncated })
}

/// Executes a previewed plan. `confirm_permanent` must be true for permanent mode and for
/// permanent actions (Docker, emptying the trash); the UI only sets it after the user typed
/// the confirmation.
#[tauri::command]
pub async fn execute_clean(
    state: State<'_, AppState>,
    plan_id: u64,
    mode: Mode,
    confirm_permanent: bool,
    on_progress: Channel<CleanProgress>,
) -> CmdResult<CleanReport> {
    // First, so that a refused clean keeps its preview.
    let changing = state.begin_changes()?;
    let plan = {
        let mut stored = lock(&state.plan);
        let current = stored.as_ref().is_some_and(|s| s.id == plan_id);
        if !current {
            return Err("This preview is out of date. Review again.".into());
        }
        // A dry run keeps the plan so the user can still clean afterwards.
        if mode == Mode::DryRun {
            stored.as_ref().map(|s| s.plan.clone())
        } else {
            stored.take().map(|s| s.plan)
        }
        .ok_or("This preview is out of date. Review again.")?
    };
    let report = tauri::async_runtime::spawn_blocking(move || {
        // Held until the clean has ended, even if the window goes away.
        let cancel = &changing.cancel;
        let guard = SafetyGuard::for_current_user()?;
        let options = CleanOptions {
            mode,
            confirm_permanent,
        };
        let journal = Journal::default_location();
        let (report, logged) =
            execute_logged(&plan, options, &guard, cancel, journal, "app", |p| {
                let _ = on_progress.send(p.clone());
            });
        // The clean already happened: a log failure must not hide the report.
        if let Err(e) = logged {
            eprintln!("could not write the clean log: {e}");
        }
        Ok::<_, Error>(report)
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    if report.cleaned > 0 || report.freed_bytes > 0 {
        // The analysis no longer matches the disk.
        *lock(&state.analysis) = None;
        // Take what was cleaned out of the space map, so it matches without a new scan.
        let mut scan = lock(&state.scan);
        if let Some(tree) = scan.as_mut() {
            let tree = std::sync::Arc::make_mut(tree);
            for result in report.results.iter().filter(|r| r.outcome.freed()) {
                if let Some(path) = &result.path {
                    remove_from_tree(tree, path);
                }
            }
        }
    }
    Ok(report)
}

/// The local log of past cleans, newest first.
#[tauri::command]
pub async fn clean_history() -> CmdResult<Vec<Record>> {
    tauri::async_runtime::spawn_blocking(|| Journal::default_location()?.read_all())
        .await
        .map_err(err)?
        .map_err(err)
}

/// Removes a cleaned path from the scan tree. On macOS a whole-disk scan names user files
/// `/System/Volumes/Data/Users/...` while rules name them `/Users/...`: both are tried.
fn remove_from_tree(tree: &mut spacerise_core::scan::ScanTree, path: &std::path::Path) {
    if tree.remove_path(path) {
        return;
    }
    if cfg!(target_os = "macos")
        && let Ok(rest) = path.strip_prefix("/")
    {
        tree.remove_path(&std::path::Path::new("/System/Volumes/Data").join(rest));
    }
}
