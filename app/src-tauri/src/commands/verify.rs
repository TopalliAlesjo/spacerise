//! Details of a DLL or driver, and empty folders. Both only report.

use spacerise_core::Error;
use spacerise_core::finders::empty::{EmptyFolders, EmptyOptions, find_empty};
use spacerise_core::library_info::{self, LibraryInfo};
use spacerise_core::path_serde::JsonPath;
use tauri::State;

use super::{CmdResult, err};
use crate::state::{AppState, lock};

/// Who a DLL belongs to and which programs near it use it. The file is only read.
#[tauri::command]
pub async fn inspect_library(path: JsonPath) -> CmdResult<LibraryInfo> {
    tauri::async_runtime::spawn_blocking(move || library_info::inspect_library(&path.0))
        .await
        .map_err(err)?
        .map_err(err)
}

/// Outermost empty folders below `path`, or below the home folder.
#[tauri::command]
pub async fn empty_folders(
    state: State<'_, AppState>,
    path: Option<JsonPath>,
) -> CmdResult<EmptyFolders> {
    let cancel = state.begin_operation()?;
    let worker_cancel = cancel.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        find_empty(
            &EmptyOptions::detect(path.map(|p| p.0))?,
            &worker_cancel,
            |_| {},
        )
    })
    .await
    .map_err(err)?
    .map_err(|e| match e {
        Error::Cancelled => "cancelled".into(),
        other => err(other),
    })?;
    state.finish(&cancel, || {
        lock(&state.found).empty = result.folders.as_slice().into();
    })?;
    Ok(result)
}
