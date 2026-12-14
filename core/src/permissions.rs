//! OS permission checks.
//!
//! On macOS many folders (Mail, Safari, other apps' containers, the Trash) can
//! only be read with **Full Disk Access**. Without it the scan still works but
//! reports those folders as unreadable. Windows and Linux need no extra grant,
//! and Spacerise never asks for administrator rights or `sudo`.

use std::io::ErrorKind;
use std::path::Path;

use serde::Serialize;

/// Result of a permission check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AccessStatus {
    /// The permission is granted.
    Granted,
    /// The permission is missing.
    Denied,
    /// The check could not decide (no probe file exists).
    Unknown,
    /// This OS has no such permission.
    NotApplicable,
}

/// Deep link that opens System Settings › Privacy & Security › Full Disk Access.
pub const FULL_DISK_ACCESS_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

/// Probes, relative to the home folder, that are readable only with Full Disk Access.
const FDA_PROBES: &[&str] = &[
    "Library/Application Support/com.apple.TCC/TCC.db",
    "Library/Safari",
    "Library/Mail",
    ".Trash",
];

/// Decides the status from one probe path. `Ok(None)` means the probe does not exist.
fn probe(path: &Path) -> Option<AccessStatus> {
    let result = if path.is_dir() {
        std::fs::read_dir(path).map(|_| ())
    } else {
        std::fs::File::open(path).map(|_| ())
    };
    match result {
        Ok(()) => Some(AccessStatus::Granted),
        Err(e) if e.kind() == ErrorKind::PermissionDenied => Some(AccessStatus::Denied),
        // EPERM from TCC can surface as "Operation not permitted" with a raw OS code.
        Err(e) if e.raw_os_error() == Some(1) => Some(AccessStatus::Denied),
        Err(_) => None,
    }
}

/// Whether this process has Full Disk Access (macOS only).
pub fn full_disk_access() -> AccessStatus {
    if !cfg!(target_os = "macos") {
        return AccessStatus::NotApplicable;
    }
    let Some(home) = crate::paths::home_dir() else {
        return AccessStatus::Unknown;
    };
    full_disk_access_in(&home)
}

/// Same as [`full_disk_access`], with an explicit home folder (used by tests).
pub fn full_disk_access_in(home: &Path) -> AccessStatus {
    FDA_PROBES
        .iter()
        .find_map(|probe_path| probe(&home.join(probe_path)))
        .unwrap_or(AccessStatus::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_probe_means_granted() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join("Library/Safari")).unwrap();
        assert_eq!(full_disk_access_in(home.path()), AccessStatus::Granted);
    }

    #[test]
    fn no_probe_means_unknown() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(full_disk_access_in(home.path()), AccessStatus::Unknown);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_probe_means_denied() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let safari = home.path().join("Library/Safari");
        std::fs::create_dir_all(&safari).unwrap();
        std::fs::set_permissions(&safari, std::fs::Permissions::from_mode(0o000)).unwrap();
        let status = full_disk_access_in(home.path());
        std::fs::set_permissions(&safari, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Root can read anything, so only assert when not running as root.
        if std::fs::read_dir("/root").is_err() {
            assert_eq!(status, AccessStatus::Denied);
        }
    }

    #[test]
    fn not_applicable_off_macos() {
        if !cfg!(target_os = "macos") {
            assert_eq!(full_disk_access(), AccessStatus::NotApplicable);
        }
    }
}
