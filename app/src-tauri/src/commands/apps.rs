//! Installed apps: list them, preview an uninstall (macOS), open the system's uninstaller.

use spacerise_core::Error;
use spacerise_core::apps::{AppEntry, list_apps as list, open_uninstaller as open, plan_uninstall};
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

/// Opens the system's own page for uninstalling apps (Windows, Linux).
#[tauri::command]
pub async fn open_uninstaller(id: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || open(&id, &SafetyGuard::for_current_user()?))
        .await
        .map_err(err)?
        .map_err(err)
}
