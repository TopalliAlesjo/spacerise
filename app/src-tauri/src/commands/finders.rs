//! Large files, old files and duplicates. These only report; removing goes through
//! `preview_paths` and the usual review dialog.

use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use spacerise_core::Error;
use spacerise_core::analyze::now_secs;
use spacerise_core::finders::duplicates::{
    DuplicateOptions, DuplicateProgress, DuplicateReport, find_duplicates,
};
use spacerise_core::finders::screenshots::{default_roots, find_screenshots};
use spacerise_core::finders::types::{FileType, TypeTotal, type_summary};
use spacerise_core::finders::{FoundFile, default_old_roots, find_large, find_old};
use spacerise_core::path_serde::JsonPath;
use spacerise_core::scan::NodeId;
use spacerise_core::scan::{ScanOptions, ScanProgress, scan};
use tauri::State;
use tauri::ipc::Channel;

use super::{CmdResult, err};
use crate::state::{AppState, lock};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundFiles {
    /// Folders that were searched.
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    roots: Vec<PathBuf>,
    files: Vec<FoundFile>,
}

fn cancelled_or(e: Error) -> String {
    match e {
        Error::Cancelled => "cancelled".into(),
        other => err(other),
    }
}

/// Largest files of the last scan; scans the home folder first if there is no scan yet.
#[tauri::command]
pub async fn large_files(
    state: State<'_, AppState>,
    min_size: u64,
    limit: usize,
    file_type: Option<FileType>,
    on_progress: Channel<ScanProgress>,
) -> CmdResult<FoundFiles> {
    let existing = lock(&state.scan).clone();
    let tree = match existing {
        Some(tree) => tree,
        None => {
            let home = spacerise_core::paths::home_dir().ok_or("no home folder")?;
            let cancel = state.begin_operation()?;
            let worker_cancel = cancel.clone();
            let tree = tauri::async_runtime::spawn_blocking(move || {
                scan(&ScanOptions::new(home), &worker_cancel, |p| {
                    let _ = on_progress.send(p.clone());
                })
            })
            .await
            .map_err(err)?
            .map_err(cancelled_or)?;
            let tree = Arc::new(tree);
            state.finish(&cancel, || state.store_scan(Arc::clone(&tree), None))?;
            tree
        }
    };
    let roots = vec![tree.root_path().to_path_buf()];
    let files =
        tauri::async_runtime::spawn_blocking(move || find_large(&tree, min_size, limit, file_type))
            .await
            .map_err(err)?;
    lock(&state.found).large = files.as_slice().into();
    Ok(FoundFiles { roots, files })
}

/// Files in Downloads and Desktop not used for `months` months.
#[tauri::command]
pub async fn old_files(
    state: State<'_, AppState>,
    months: u32,
    min_size: u64,
) -> CmdResult<FoundFiles> {
    let cancel = state.begin_operation()?;
    let roots = default_old_roots();
    let (search, worker_cancel) = (roots.clone(), cancel.clone());
    let files = tauri::async_runtime::spawn_blocking(move || {
        find_old(
            &search,
            months.saturating_mul(30),
            min_size,
            now_secs(),
            &worker_cancel,
        )
    })
    .await
    .map_err(err)?
    .map_err(cancelled_or)?;
    state.finish(&cancel, || lock(&state.found).old = files.as_slice().into())?;
    Ok(FoundFiles { roots, files })
}

/// Screenshots on the Desktop, in Pictures and in Downloads that are at least `days` days old.
#[tauri::command]
pub async fn screenshots(state: State<'_, AppState>, days: u32) -> CmdResult<FoundFiles> {
    let cancel = state.begin_operation()?;
    let roots = default_roots();
    let (search, worker_cancel) = (roots.clone(), cancel.clone());
    let files = tauri::async_runtime::spawn_blocking(move || {
        find_screenshots(&search, days, now_secs(), &worker_cancel)
    })
    .await
    .map_err(err)?
    .map_err(cancelled_or)?;
    state.finish(&cancel, || {
        lock(&state.found).screenshots = files.as_slice().into();
    })?;
    Ok(FoundFiles { roots, files })
}

/// Files with identical content under `root`.
#[tauri::command]
pub async fn duplicates(
    state: State<'_, AppState>,
    root: JsonPath,
    min_size: u64,
    on_progress: Channel<DuplicateProgress>,
) -> CmdResult<DuplicateReport> {
    let cancel = state.begin_operation()?;
    let worker_cancel = cancel.clone();
    let report = tauri::async_runtime::spawn_blocking(move || {
        let options = DuplicateOptions {
            root: root.0,
            min_size,
        };
        find_duplicates(&options, &worker_cancel, |p| {
            let _ = on_progress.send(p.clone());
        })
    })
    .await
    .map_err(err)?
    .map_err(cancelled_or)?;
    state.finish(&cancel, || {
        lock(&state.found).duplicates = report.groups.as_slice().into();
    })?;
    Ok(report)
}

/// What kinds of files fill a folder of the last scan, largest first.
#[tauri::command]
pub async fn file_types(state: State<'_, AppState>, id: NodeId) -> CmdResult<Vec<TypeTotal>> {
    let tree = state.tree()?;
    tauri::async_runtime::spawn_blocking(move || type_summary(&tree, id))
        .await
        .map_err(err)
}
