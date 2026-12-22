//! System information and OS integration commands.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use spacerise_core::disks::DiskInfo;
use spacerise_core::permissions::{AccessStatus, FULL_DISK_ACCESS_SETTINGS_URL};
use spacerise_core::{EngineInfo, paths};

use super::{CmdResult, err};

/// Returns the engine version and target OS.
#[tauri::command]
pub fn engine_info() -> EngineInfo {
    spacerise_core::engine_info()
}

/// Mounted disks with total, used and free space.
#[tauri::command]
pub async fn list_disks() -> CmdResult<Vec<DiskInfo>> {
    tauri::async_runtime::spawn_blocking(spacerise_core::disks::list_disks)
        .await
        .map_err(err)
}

/// Well-known folders the UI offers as quick scan targets.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserFolders {
    home: Option<PathBuf>,
    downloads: Option<PathBuf>,
    desktop: Option<PathBuf>,
}

#[tauri::command]
pub fn user_folders() -> UserFolders {
    UserFolders {
        home: paths::home_dir(),
        downloads: paths::downloads_dir(),
        desktop: paths::desktop_dir(),
    }
}

/// Whether the app has Full Disk Access (macOS) or `notApplicable`.
#[tauri::command]
pub fn full_disk_access() -> AccessStatus {
    spacerise_core::permissions::full_disk_access()
}

/// Opens System Settings at the Full Disk Access pane (macOS only).
#[tauri::command]
pub fn open_full_disk_access_settings() -> CmdResult<()> {
    if !cfg!(target_os = "macos") {
        return Err("Full Disk Access only exists on macOS".into());
    }
    Command::new("/usr/bin/open")
        .arg(FULL_DISK_ACCESS_SETTINGS_URL)
        .status()
        .map_err(err)
        .and_then(|status| {
            status
                .success()
                .then_some(())
                .ok_or_else(|| "could not open System Settings".to_string())
        })
}

/// Shows a file or folder in Finder / Explorer / the file manager.
#[tauri::command]
pub fn reveal_path(path: PathBuf) -> CmdResult<()> {
    if !path.exists() && std::fs::symlink_metadata(&path).is_err() {
        return Err(format!("{} no longer exists", path.display()));
    }
    reveal(&path).map_err(err)
}

/// Shows the item selected in Finder. Arguments are passed directly: no shell is involved.
#[cfg(target_os = "macos")]
fn reveal(path: &Path) -> std::io::Result<()> {
    Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .spawn()
        .map(|_| ())
}

/// `explorer /select,"<path>"`. Explorer does not understand the whole argument in quotes
/// (which is how Rust quotes an argument with spaces), so it is passed verbatim. Quotes
/// cannot appear in Windows file names, so the path needs no further escaping.
#[cfg(windows)]
fn reveal(path: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    Command::new("explorer")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(|_| ())
}

/// Opens the containing folder in the default file manager.
#[cfg(not(any(target_os = "macos", windows)))]
fn reveal(path: &Path) -> std::io::Result<()> {
    Command::new("xdg-open")
        .arg(path.parent().unwrap_or(path))
        .spawn()
        .map(|_| ())
}

/// Opens the system trash in Finder / Explorer / the file manager.
#[tauri::command]
pub fn open_trash() -> CmdResult<()> {
    show_trash().map_err(err)
}

#[cfg(target_os = "macos")]
fn show_trash() -> std::io::Result<()> {
    let home = paths::home_dir().ok_or(std::io::ErrorKind::NotFound)?;
    Command::new("/usr/bin/open")
        .arg(home.join(".Trash"))
        .spawn()
        .map(|_| ())
}

#[cfg(windows)]
fn show_trash() -> std::io::Result<()> {
    Command::new("explorer")
        .arg("shell:RecycleBinFolder")
        .spawn()
        .map(|_| ())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn show_trash() -> std::io::Result<()> {
    Command::new("xdg-open")
        .arg("trash:///")
        .spawn()
        .map(|_| ())
}
