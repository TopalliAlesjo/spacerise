//! What changed on this computer since Spacerise last looked.

use spacerise_core::analyze::now_secs;
use spacerise_core::changes::{ChangeLog, RecentChanges};
use spacerise_core::settings::Settings;

use super::{CmdResult, err};

/// Notes a new list of apps or startup programs, unless the user turned the history off. A
/// failure must not cost the user the list itself.
pub(super) fn note(record: impl FnOnce(&ChangeLog, i64) -> spacerise_core::Result<()>) {
    if Settings::load().map_or(true, |s| s.keep_scan_history)
        && let Some(log) = ChangeLog::open_default()
        && let Err(e) = record(&log, now_secs())
    {
        eprintln!("could not write what changed: {e}");
    }
}

/// Apps installed, updated, removed or grown, and new startup programs, newest first.
#[tauri::command]
pub async fn recent_changes() -> CmdResult<RecentChanges> {
    tauri::async_runtime::spawn_blocking(|| {
        ChangeLog::open_default().map_or_else(RecentChanges::default, |log| log.load(now_secs()))
    })
    .await
    .map_err(err)
}
