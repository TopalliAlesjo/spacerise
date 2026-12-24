//! Undoing a clean, or making it final.

use serde::Serialize;
use spacerise_core::clean::journal::Journal;
use spacerise_core::clean::purge::{PurgeReport, purge};
use spacerise_core::clean::restore::{RestoreReport, RestoreStatus, restore};
use spacerise_core::safety::SafetyGuard;
use tauri::State;

use super::{CmdResult, err};
use crate::state::{AppState, lock};

/// The report, and whether the space map no longer matches the disk.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreView {
    #[serde(flatten)]
    report: RestoreReport,
    /// Something was put back inside the folder of the current scan, which does not show it.
    scan_outdated: bool,
}

/// Puts back what a past clean moved to the trash. Never replaces anything.
#[tauri::command]
pub async fn restore_clean(state: State<'_, AppState>, id: String) -> CmdResult<RestoreView> {
    let changing = state.begin_changes()?;
    let report = tauri::async_runtime::spawn_blocking(move || {
        let _changing = changing;
        let guard = SafetyGuard::for_current_user()?;
        restore(&Journal::default_location()?, &id, &guard)
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    let root = lock(&state.scan)
        .as_ref()
        .map(|tree| tree.root_path().to_path_buf());
    let scan_outdated = root.is_some_and(|root| {
        // A whole-disk scan on macOS starts at the data volume, which holds `/Users`, too.
        let whole_disk = root.starts_with("/System/Volumes/Data");
        report
            .results
            .iter()
            .filter(|r| r.status == RestoreStatus::Restored)
            .any(|r| whole_disk || r.path.starts_with(&root))
    });
    Ok(RestoreView {
        report,
        scan_outdated,
    })
}

/// Deletes for good what a past clean moved to the trash, and nothing else in there. The UI asks
/// the user first.
#[tauri::command]
pub async fn purge_clean(state: State<'_, AppState>, id: String) -> CmdResult<PurgeReport> {
    let changing = state.begin_changes()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _changing = changing;
        let guard = SafetyGuard::for_current_user()?;
        purge(&Journal::default_location()?, &id, &guard)
    })
    .await
    .map_err(err)?
    .map_err(err)
}
