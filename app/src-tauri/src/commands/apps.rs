//! Installed apps: list them, preview an uninstall (macOS), start an uninstaller (Windows).

use serde::Serialize;
use spacerise_core::Error;
use spacerise_core::apps::{self, AppEntry, UninstallStart, list_apps as list, plan_uninstall};
use spacerise_core::clean::{CleanPlan, items_for_paths};
use spacerise_core::safety::{Origin, SafetyGuard};
use spacerise_core::scan::CancelToken;
use tauri::State;

use super::clean::{PlanView, store_plan};
use super::{CmdResult, err};
use crate::state::{AppState, lock};

/// Installed apps with their sizes, largest first. Can be cancelled.
#[tauri::command]
pub async fn list_apps(state: State<'_, AppState>) -> CmdResult<Vec<AppEntry>> {
    let cancel = state.begin_operation()?;
    tauri::async_runtime::spawn_blocking(move || {
        let apps = list(&SafetyGuard::for_current_user()?, &cancel)?;
        super::changes::note(|log, now| log.record_apps(&apps, now));
        Ok(apps)
    })
    .await
    .map_err(err)?
    .map_err(|e| match e {
        Error::Cancelled => "cancelled".into(),
        other => err(other),
    })
}

/// The plan that moves an app, and its data if asked, to the trash. The engine looks the app
/// and its data up again: only the id comes from the UI. Executed with `execute_clean`.
#[tauri::command]
pub async fn preview_uninstall(
    state: State<'_, AppState>,
    id: String,
    include_data: bool,
) -> CmdResult<PlanView> {
    let plan = tauri::async_runtime::spawn_blocking(move || {
        plan_uninstall(&id, include_data, &SafetyGuard::for_current_user()?)
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    Ok(store_plan(&state, plan))
}

/// Starts the app's own uninstaller, has Windows remove a Store app, or opens the system's page
/// for uninstalling. The UI asks the user first; only the id comes from it.
#[tauri::command]
pub async fn start_uninstall(state: State<'_, AppState>, id: String) -> CmdResult<UninstallStart> {
    let (start, app) = tauri::async_runtime::spawn_blocking(move || {
        apps::start_uninstall(&id, &SafetyGuard::for_current_user()?)
    })
    .await
    .map_err(err)?
    .map_err(|e| match e {
        Error::Cancelled => "cancelled".into(),
        other => err(other),
    })?;
    *lock(&state.uninstalling) = Some(app);
    Ok(start)
}

/// The plan that moves what the app with this id left behind to the trash, or `None` when there is
/// nothing. Only for the app uninstalled last, once it is gone. Executed with `execute_clean`.
#[tauri::command]
pub async fn preview_left_behind(
    state: State<'_, AppState>,
    id: String,
) -> CmdResult<Option<PlanView>> {
    let plan = plan_left_behind(&state, id).await?;
    Ok(plan.map(|plan| store_plan(&state, plan)))
}

/// How much the app with this id left behind.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftBehind {
    count: usize,
    size: u64,
}

/// What [`preview_left_behind`] would show, without taking the place of a preview the user may
/// be looking at.
#[tauri::command]
pub async fn left_behind(state: State<'_, AppState>, id: String) -> CmdResult<Option<LeftBehind>> {
    let plan = plan_left_behind(&state, id).await?;
    Ok(plan.map(|plan| {
        let summary = plan.summary();
        LeftBehind {
            count: summary.entries.len(),
            size: summary.total_bytes,
        }
    }))
}

async fn plan_left_behind(state: &AppState, id: String) -> CmdResult<Option<CleanPlan>> {
    let app = lock(&state.uninstalling).clone().filter(|a| a.id == id);
    let Some(app) = app else { return Ok(None) };
    let plan = tauri::async_runtime::spawn_blocking(move || {
        let guard = SafetyGuard::for_current_user()?;
        let items = items_for_paths(&apps::left_behind(&app, &guard)?, &CancelToken::new());
        // Found by the engine, like the leftovers in Smart Clean: the user picks nothing here.
        Ok::<_, Error>(CleanPlan::build(items, Origin::Rule, &guard))
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    let empty = plan.summary().entries.is_empty();
    Ok((!empty).then_some(plan))
}

/// Whether the app with this id is still there.
#[tauri::command]
pub async fn app_installed(id: String) -> CmdResult<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        apps::is_installed(&id, &SafetyGuard::for_current_user()?)
    })
    .await
    .map_err(err)?
    .map_err(err)
}
