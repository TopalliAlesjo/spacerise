//! Settings: folders the user protected, and where Spacerise keeps its files.

use std::path::PathBuf;

use serde::Serialize;
use spacerise_core::path_serde::JsonPath;
use spacerise_core::settings::{Settings, settings_path};

use tauri::State;

use super::{CmdResult, err};
use crate::state::{AppState, lock};

/// Settings plus the locations shown on the Settings page.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    protected: Vec<PathBuf>,
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    settings_file: Option<PathBuf>,
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    log_file: Option<PathBuf>,
    force_without_asking: bool,
    keep_scan_history: bool,
}

fn view(settings: Settings) -> SettingsView {
    SettingsView {
        force_without_asking: settings.force_without_asking,
        keep_scan_history: settings.keep_scan_history,
        protected: settings.protected,
        settings_file: settings_path(),
        log_file: spacerise_core::clean::journal::Journal::default_location()
            .ok()
            .map(|j| j.path().to_path_buf()),
    }
}

fn change(
    change: impl FnOnce(&mut Settings) -> spacerise_core::Result<()>,
) -> CmdResult<SettingsView> {
    let (settings, ()) = Settings::update(change).map_err(err)?;
    Ok(view(settings))
}

#[tauri::command]
pub fn get_settings() -> CmdResult<SettingsView> {
    Settings::load().map(view).map_err(err)
}

/// Never clean `path` again (nor anything inside it).
#[tauri::command]
pub fn protect_folder(path: JsonPath) -> CmdResult<SettingsView> {
    change(|s| s.protect(&path.0).map(|_| ()))
}

#[tauri::command]
pub fn unprotect_folder(path: JsonPath) -> CmdResult<SettingsView> {
    change(|s| {
        s.unprotect(&path.0);
        Ok(())
    })
}

/// "Don't ask again" for Force (only ever skips the question when items go to the trash).
#[tauri::command]
pub fn set_force_without_asking(value: bool) -> CmdResult<SettingsView> {
    change(|s| {
        s.force_without_asking = value;
        Ok(())
    })
}

/// Keep folder sizes after each scan, the free space of each disk and the list of apps and startup
/// programs, to show what changed.
/// Turning it off also deletes what was kept so far.
#[tauri::command]
pub fn set_keep_scan_history(state: State<'_, AppState>, value: bool) -> CmdResult<SettingsView> {
    let view = change(|s| {
        s.keep_scan_history = value;
        Ok(())
    })?;
    if !value {
        forget_scan_history(state)?;
    }
    Ok(view)
}

/// Deletes everything kept to show what changed.
#[tauri::command]
pub fn forget_scan_history(state: State<'_, AppState>) -> CmdResult<()> {
    // What the current scan shows was computed from that history: forget it too.
    *lock(&state.changes) = None;
    if let Some(history) = spacerise_core::disk_history::DiskHistory::open_default() {
        history.clear().map_err(err)?;
    }
    if let Some(log) = spacerise_core::changes::ChangeLog::open_default() {
        log.clear().map_err(err)?;
    }
    match spacerise_core::snapshot::SnapshotStore::open_default() {
        Some(store) => store.clear().map_err(err),
        None => Ok(()),
    }
}
