//! Settings: folders the user protected, and where Spacerise keeps its files.

use std::path::PathBuf;

use serde::Serialize;
use spacerise_core::settings::{Settings, settings_path};

use super::{CmdResult, err};

/// Settings plus the locations shown on the Settings page.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    protected: Vec<PathBuf>,
    settings_file: Option<PathBuf>,
    log_file: Option<PathBuf>,
}

fn view(settings: Settings) -> SettingsView {
    SettingsView {
        protected: settings.protected,
        settings_file: settings_path(),
        log_file: spacerise_core::clean::journal::Journal::default_location()
            .ok()
            .map(|j| j.path().to_path_buf()),
    }
}

#[tauri::command]
pub fn get_settings() -> CmdResult<SettingsView> {
    Settings::load().map(view).map_err(err)
}

/// Never clean `path` again (nor anything inside it).
#[tauri::command]
pub fn protect_folder(path: PathBuf) -> CmdResult<SettingsView> {
    let mut settings = Settings::load().map_err(err)?;
    settings.protect(&path).map_err(err)?;
    settings.save().map_err(err)?;
    Ok(view(settings))
}

#[tauri::command]
pub fn unprotect_folder(path: PathBuf) -> CmdResult<SettingsView> {
    let mut settings = Settings::load().map_err(err)?;
    settings.unprotect(&path);
    settings.save().map_err(err)?;
    Ok(view(settings))
}
