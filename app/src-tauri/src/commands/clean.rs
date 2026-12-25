//! Smart Clean commands: analyze with the rules, keep the result for selection.

use serde::{Deserialize, Serialize};
use spacerise_core::Error;
use spacerise_core::analyze::{Analysis, AnalyzeOptions, AnalyzeProgress, Item, ToVerify, analyze};
use spacerise_core::rules::{Rule, RuleSet, select_rules};
use tauri::State;
use tauri::ipc::Channel;

use super::{CmdResult, err};
use crate::state::{AppState, Found, lock};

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
    analysis_id: u64,
    findings: Vec<FindingView>,
    total: u64,
    duration_ms: u64,
    warnings: Vec<String>,
}

/// Builds the view; ids follow `Analysis::items()` order, which the backend uses later.
fn view(analysis_id: u64, analysis: &Analysis, warnings: Vec<String>) -> AnalysisView {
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
        analysis_id,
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
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let out = view(id, &analysis, warnings);
            state.finish(&cancel, || {
                *lock(&state.analysis) = Some(StoredAnalysis { id, analysis });
            })?;
            Ok(out)
        }
        Err(Error::Cancelled) => Err("cancelled".into()),
        Err(e) => Err(err(e)),
    }
}

// ── Preview and execution ────────────────────────────────────────────────────

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use spacerise_core::clean::journal::{Journal, Record};
use spacerise_core::clean::{
    CleanOptions, CleanPlan, CleanProgress, CleanReport, Mode, PlanSummary, execute_logged,
    items_for_paths,
};
use spacerise_core::path_serde::JsonPath;
use spacerise_core::safety::{Origin, SafetyGuard};
use spacerise_core::scan::CancelToken;

/// Numbers analyses and plans.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// An analysis the user can choose from.
pub struct StoredAnalysis {
    id: u64,
    analysis: Analysis,
}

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
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let summary = plan.summary();
    *lock(&state.plan) = Some(StoredPlan { id, plan });
    PlanView {
        plan_id: id,
        summary,
    }
}

/// The items with these ids, which are the ones [`view`] gave them.
fn pick(analysis: &Analysis, ids: &[usize]) -> Vec<Item> {
    let ids: HashSet<usize> = ids.iter().copied().collect();
    analysis
        .items()
        .enumerate()
        .filter(|(i, _)| ids.contains(i))
        .map(|(_, item)| item.clone())
        .collect()
}

/// [`pick`] from the current analysis, if it is the one the user is looking at.
fn pick_current(state: &AppState, id: u64, ids: &[usize]) -> CmdResult<Vec<Item>> {
    match lock(&state.analysis).as_ref() {
        Some(stored) if stored.id == id => Ok(pick(&stored.analysis, ids)),
        Some(_) => Err("This analysis is out of date. Analyze again.".into()),
        None => Err("Analyze first.".into()),
    }
}

/// Builds the plan for Smart Clean items selected by id. Runs every item through the guard.
#[tauri::command]
pub async fn preview_clean(
    state: State<'_, AppState>,
    analysis_id: u64,
    item_ids: Vec<usize>,
) -> CmdResult<PlanView> {
    let items = pick_current(&state, analysis_id, &item_ids)?;
    let plan = tauri::async_runtime::spawn_blocking(move || {
        let guard = SafetyGuard::for_current_user()?;
        Ok::<_, Error>(CleanPlan::build(items, Origin::Rule, &guard))
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    Ok(store_plan(&state, plan))
}

/// Which search found the paths to preview.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Large,
    Old,
    Screenshots,
    Empty,
    Duplicates,
}

/// The plan for results of a search. `None` when they are not from the last one. What the search
/// saw comes from the engine: the UI only tells what is selected.
fn plan_found(
    found: &Found,
    source: Source,
    paths: &[PathBuf],
    guard: &SafetyGuard,
) -> Option<CleanPlan> {
    match source {
        Source::Large => CleanPlan::for_files(&found.large, paths, guard),
        Source::Old => CleanPlan::for_files(&found.old, paths, guard),
        Source::Screenshots => CleanPlan::for_files(&found.screenshots, paths, guard),
        Source::Empty => CleanPlan::for_empty_folders(&found.empty, paths, guard),
        Source::Duplicates => CleanPlan::for_duplicates(&found.duplicates, paths, guard),
    }
}

/// Builds the plan for paths the user picked: results of a search, or anything in the space map
/// when there is no `source`.
#[tauri::command]
pub async fn preview_paths(
    state: State<'_, AppState>,
    paths: Vec<JsonPath>,
    source: Option<Source>,
) -> CmdResult<PlanView> {
    let paths: Vec<PathBuf> = paths.into_iter().map(|path| path.0).collect();
    let found = lock(&state.found).clone();
    let plan = tauri::async_runtime::spawn_blocking(move || {
        let guard = SafetyGuard::for_current_user().map_err(err)?;
        let Some(source) = source else {
            let items = items_for_paths(&paths, &CancelToken::new());
            return Ok(CleanPlan::build(items, Origin::User, &guard));
        };
        plan_found(&found, source, &paths, &guard)
            .ok_or_else(|| "These results are out of date. Search again.".to_string())
    })
    .await
    .map_err(err)??;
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
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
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

/// The plan with this id, if it is the one in the preview. It can be carried out once: only a dry
/// run leaves it there, so the user can still clean afterwards.
fn take_plan(state: &AppState, id: u64, mode: Mode) -> CmdResult<CleanPlan> {
    let mut stored = lock(&state.plan);
    let current = stored.take_if(|s| s.id == id);
    let plan = current.ok_or("This preview is out of date. Review again.")?;
    if mode == Mode::DryRun {
        return Ok(stored.insert(plan).plan.clone());
    }
    Ok(plan.plan)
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
    let plan = take_plan(&state, plan_id, mode)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use spacerise_core::analyze::{Action, Finding};
    use spacerise_core::providers::ProviderOp;
    use spacerise_core::rules::{Category, Risk};
    use spacerise_core::safety::GuardConfig;

    fn finding(labels: &[&str]) -> Finding {
        let rule = serde_json::json!({
            "id": "common.test", "name": "Test", "description": "Test",
            "category": "trash", "risk": "safe", "paths": ["{home}/test"],
        });
        let items = labels.iter().map(|label| Item {
            label: label.to_string(),
            action: Action::Provider {
                op: ProviderOp::EmptyTrash,
            },
            size: 1,
            files: 1,
            newest_mtime: None,
            risk: Risk::Safe,
            permanent: true,
            rule_id: "common.test".into(),
            category: Category::Trash,
        });
        Finding {
            rule: serde_json::from_value(rule).unwrap(),
            items: items.collect(),
            size: 1,
            error: None,
            skipped_recent: 0,
            skipped_protected: 0,
            to_verify: Vec::new(),
        }
    }

    fn analysis() -> Analysis {
        Analysis {
            findings: vec![finding(&["a", "b"]), finding(&[]), finding(&["c", "d"])],
            ..Analysis::default()
        }
    }

    fn labels(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.label.as_str()).collect()
    }

    #[test]
    fn ids_in_the_view_pick_the_same_items() {
        let analysis = analysis();
        let view = view(7, &analysis, Vec::new());
        let shown: Vec<&ItemView> = view.findings.iter().flat_map(|f| &f.items).collect();
        assert_eq!(shown.len(), 4);
        for item in shown {
            assert_eq!(labels(&pick(&analysis, &[item.id])), [&item.item.label]);
        }
        assert_eq!(labels(&pick(&analysis, &[3, 1, 3, 9])), ["b", "d"]);
    }

    #[test]
    fn items_are_only_picked_from_the_analysis_on_screen() {
        let state = AppState::default();
        assert_eq!(pick_current(&state, 1, &[0]).unwrap_err(), "Analyze first.");
        let analysis = analysis();
        *lock(&state.analysis) = Some(StoredAnalysis { id: 2, analysis });
        assert!(pick_current(&state, 1, &[0]).is_err());
        assert_eq!(labels(&pick_current(&state, 2, &[0]).unwrap()), ["a"]);
    }

    #[test]
    fn only_the_current_preview_is_carried_out_and_only_once() {
        let state = AppState::default();
        let guard = SafetyGuard::new(GuardConfig::default());
        let plan = || CleanPlan::build(Vec::new(), Origin::User, &guard);
        let old = store_plan(&state, plan()).plan_id;
        let current = store_plan(&state, plan()).plan_id;
        for mode in [Mode::DryRun, Mode::Trash, Mode::Permanent] {
            assert!(take_plan(&state, old, mode).is_err());
        }
        // Neither a wrong id nor a dry run uses it up.
        assert!(take_plan(&state, current, Mode::DryRun).is_ok());
        assert!(take_plan(&state, current, Mode::Trash).is_ok());
        for mode in [Mode::DryRun, Mode::Trash, Mode::Permanent] {
            assert!(take_plan(&state, current, mode).is_err());
        }
    }
}
