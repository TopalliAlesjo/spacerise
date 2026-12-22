//! Installed apps: list them, preview an uninstall (macOS), start an uninstaller (Windows).

use spacerise_core::Error;
use spacerise_core::apps::{self, AppEntry, UninstallStart, list_apps as list, plan_uninstall};
use spacerise_core::safety::SafetyGuard;
use tauri::State;

use super::clean::{PlanView, store_plan};
use super::{CmdResult, err};
use crate::state::AppState;

/// Installed apps with their sizes, largest first. Can be cancelled.
#[tauri::command]
pub async fn list_apps(state: State<'_, AppState>) -> CmdResult<Vec<AppEntry>> {
    let cancel = state.begin_operation()?;
    tauri::async_runtime::spawn_blocking(move || list(&SafetyGuard::for_current_user()?, &cancel))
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
pub async fn start_uninstall(id: String) -> CmdResult<UninstallStart> {
    tauri::async_runtime::spawn_blocking(move || {
        apps::start_uninstall(&id, &SafetyGuard::for_current_user()?)
    })
    .await
    .map_err(err)?
    .map_err(|e| match e {
        Error::Cancelled => "cancelled".into(),
        other => err(other),
    })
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
