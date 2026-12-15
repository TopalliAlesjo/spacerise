//! User settings, stored as JSON in Spacerise's config folder.
//!
//! The main setting is the list of **protected folders**: folders the user never wants
//! cleaned. The safety guard refuses them, everything inside them, and any folder that
//! contains one, whatever proposes the deletion (rules, finders or the user by hand).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const FILE_NAME: &str = "settings.json";

/// Spacerise's settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Folders (or files) that are never cleaned.
    pub protected: Vec<PathBuf>,
    /// "Don't ask again" for Force: skip the confirmation when forced items go to the trash.
    /// Permanent deletion always asks.
    pub force_without_asking: bool,
    /// Keep folder sizes after each scan to show what changed since the previous one
    /// (see [`crate::snapshot`]).
    pub keep_scan_history: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            protected: Vec::new(),
            force_without_asking: false,
            keep_scan_history: true,
        }
    }
}

/// Where the settings file lives: `<config dir>/settings.json`.
pub fn settings_path() -> Option<PathBuf> {
    crate::paths::config_dir().map(|d| d.join(FILE_NAME))
}

impl Settings {
    /// Loads the settings, or defaults if there are none yet. A damaged file is reported,
    /// never silently replaced.
    pub fn load() -> Result<Settings> {
        match settings_path() {
            Some(path) => Settings::load_from(&path),
            None => Ok(Settings::default()),
        }
    }

    /// Loads settings from an explicit file (tests).
    pub fn load_from(path: &Path) -> Result<Settings> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(serde_json::from_str(&text)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(Error::io(path, e)),
        }
    }

    /// Saves the settings.
    pub fn save(&self) -> Result<()> {
        let path = settings_path().ok_or(Error::NoHome)?;
        self.save_to(&path)
    }

    /// Saves settings to an explicit file, atomically (write, then rename).
    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(&tmp, text).map_err(|e| Error::io(&tmp, e))?;
        std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
    }

    /// Adds a protected folder (absolute). Returns `false` if it was already there.
    pub fn protect(&mut self, path: &Path) -> Result<bool> {
        if !path.is_absolute() {
            return Err(Error::InvalidInput(format!(
                "{} is not an absolute path",
                path.display()
            )));
        }
        if self.protected.iter().any(|p| p == path) {
            return Ok(false);
        }
        self.protected.push(path.to_path_buf());
        self.protected.sort();
        Ok(true)
    }

    /// Removes a protected folder. Returns `false` if it was not there.
    pub fn unprotect(&mut self, path: &Path) -> bool {
        let before = self.protected.len();
        self.protected.retain(|p| p != path);
        self.protected.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_ignores_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("cfg/settings.json");
        let mut settings = Settings::load_from(&file).unwrap();
        assert!(settings.protected.is_empty());
        let target = dir.path().join("Photos");
        assert!(settings.protect(&target).unwrap());
        assert!(!settings.protect(&target).unwrap());
        settings.save_to(&file).unwrap();
        let loaded = Settings::load_from(&file).unwrap();
        assert_eq!(loaded.protected, vec![target.clone()]);
        let mut loaded = loaded;
        assert!(loaded.unprotect(&target));
        assert!(!loaded.unprotect(&target));
    }

    #[test]
    fn older_files_get_defaults_for_new_settings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{ "protected": [] }"#).unwrap();
        let settings = Settings::load_from(&file).unwrap();
        assert!(settings.keep_scan_history);
        assert!(!settings.force_without_asking);
    }

    #[test]
    fn rejects_relative_paths_and_reports_damaged_files() {
        let mut settings = Settings::default();
        assert!(settings.protect(Path::new("relative")).is_err());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, "{ not json").unwrap();
        assert!(Settings::load_from(&file).is_err());
    }
}
