//! Memory view: RAM use, the apps using it, and quitting an app gracefully.

use spacerise_core::memory::{MemoryReport, QuitRequest, memory_report, quit_app};

use super::{CmdResult, err};

/// RAM and swap totals and the apps using the most memory.
#[tauri::command]
pub async fn memory_status(limit: usize) -> CmdResult<MemoryReport> {
    tauri::async_runtime::spawn_blocking(move || memory_report(limit))
        .await
        .map_err(err)
}

/// Asks an app to quit, like choosing Quit in its menu. It can still ask to save work.
#[tauri::command]
pub async fn quit_application(request: QuitRequest) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || quit_app(&request))
        .await
        .map_err(err)?
        .map_err(err)
}
