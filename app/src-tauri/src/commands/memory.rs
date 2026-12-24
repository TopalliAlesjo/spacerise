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

/// Stops a background process now (it may start again later unless its startup is off).
#[tauri::command]
pub async fn stop_application(request: QuitRequest) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || spacerise_core::memory::stop_app(&request))
        .await
        .map_err(err)?
        .map_err(err)
}

/// Programs that start by themselves, suggested ones first.
#[tauri::command]
pub async fn startup_items() -> CmdResult<Vec<spacerise_core::startup::StartupItem>> {
    tauri::async_runtime::spawn_blocking(|| {
        let items = spacerise_core::startup::list_startup_items();
        super::changes::note(|log, now| log.record_startup(&items, now));
        items
    })
    .await
    .map_err(err)
}

/// Turns a program's automatic start on or off (and optionally stops it now).
#[tauri::command]
pub async fn set_startup_enabled(
    id: String,
    enabled: bool,
    stop_now: bool,
) -> CmdResult<spacerise_core::startup::StartupItem> {
    tauri::async_runtime::spawn_blocking(move || {
        spacerise_core::startup::set_enabled(&id, enabled, stop_now)
    })
    .await
    .map_err(err)?
    .map_err(err)
}

/// Stops a startup program now, without changing whether it starts next time.
#[tauri::command]
pub async fn stop_startup_item(id: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || spacerise_core::startup::stop(&id))
        .await
        .map_err(err)?
        .map_err(err)
}
