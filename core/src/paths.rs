//! Well-known user folders, resolved per OS (XDG on Linux).

use std::path::PathBuf;

/// The current user's home folder.
pub fn home_dir() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf())
}

/// Folder where Spacerise keeps its own data (the clean log).
///
/// macOS: `~/Library/Application Support/dev.spacerise.Spacerise`,
/// Windows: `%APPDATA%\spacerise\Spacerise\data`, Linux: `$XDG_DATA_HOME/spacerise`.
///
/// The `SPACERISE_DATA_DIR` environment variable overrides it (portable installs, tests).
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("SPACERISE_DATA_DIR") {
        return Some(PathBuf::from(dir));
    }
    directories::ProjectDirs::from("dev", "spacerise", "Spacerise")
        .map(|d| d.data_dir().to_path_buf())
}

/// Folder for user-provided configuration such as extra rule files and settings.
///
/// The `SPACERISE_CONFIG_DIR` environment variable overrides it (portable installs, tests).
pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("SPACERISE_CONFIG_DIR") {
        return Some(PathBuf::from(dir));
    }
    directories::ProjectDirs::from("dev", "spacerise", "Spacerise")
        .map(|d| d.config_dir().to_path_buf())
}

/// The user's Downloads folder.
pub fn downloads_dir() -> Option<PathBuf> {
    directories::UserDirs::new().and_then(|d| d.download_dir().map(PathBuf::from))
}

/// The user's Desktop folder.
pub fn desktop_dir() -> Option<PathBuf> {
    directories::UserDirs::new().and_then(|d| d.desktop_dir().map(PathBuf::from))
}

/// The user's Pictures folder.
pub fn pictures_dir() -> Option<PathBuf> {
    directories::UserDirs::new().and_then(|d| d.picture_dir().map(PathBuf::from))
}
