//! Spacerise core: scanning, analysis and safe-cleaning engine.
//!
//! This crate has no UI dependencies. It is shared by the `spacerise` CLI and
//! the Tauri desktop app. Everything here works fully offline.

pub mod analyze;
pub mod apps;
mod atomic_file;
pub mod changes;
pub mod clean;
mod delete;
pub mod disk_history;
pub mod disks;
pub mod error;
pub mod export;
pub mod finders;
pub mod inspect;
pub mod library_info;
pub mod memory;
pub mod path_serde;
pub mod paths;
pub mod permissions;
pub mod process;
#[cfg(target_os = "macos")]
mod property_list;
pub mod providers;
pub mod rules;
pub mod safety;
pub mod scan;
pub mod settings;
pub mod size;
pub mod snapshot;
pub mod startup;

pub use error::{Error, Result};

use serde::Serialize;

/// Version of the core library, taken from `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Basic information about the engine, shown in `--version` output and in the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EngineInfo {
    /// Semantic version of the core library.
    pub version: &'static str,
    /// Operating system the engine was compiled for (`macos`, `windows`, `linux`, ...).
    pub os: &'static str,
}

/// Returns information about this build of the engine.
pub fn engine_info() -> EngineInfo {
    EngineInfo {
        version: VERSION,
        os: std::env::consts::OS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_info_reports_crate_version_and_os() {
        let info = engine_info();
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(info.os, std::env::consts::OS);
    }
}
