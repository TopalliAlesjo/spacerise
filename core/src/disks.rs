//! Mounted disks with total, used and free space.

use std::path::{Path, PathBuf};

use serde::Serialize;

/// A mounted disk or volume.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskInfo {
    /// Human-friendly title: the volume name, or the mount point when the OS only gives a
    /// device path (Linux `/dev/...`). On Windows the drive letter is added: `Data (D:)`.
    pub label: String,
    /// Volume name as reported by the OS (may be empty, or a device path on Linux).
    pub name: String,
    /// Where the volume is mounted.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub mount_point: PathBuf,
    /// Path to scan to see this volume's content. Differs from `mount_point` on macOS,
    /// where user data lives on the separate `/System/Volumes/Data` volume.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub scan_root: PathBuf,
    /// File system type (apfs, ntfs, ext4, ...).
    pub file_system: String,
    /// Total capacity in bytes.
    pub total: u64,
    /// Bytes available to the user.
    pub available: u64,
    /// Bytes in use (`total - available`).
    pub used: u64,
    /// Whether the disk is removable (USB stick, SD card, ...).
    pub removable: bool,
}

/// File systems that are never shown: virtual, in-memory or read-only images.
const HIDDEN_FILE_SYSTEMS: &[&str] = &[
    "tmpfs", "devtmpfs", "squashfs", "overlay", "ramfs", "autofs", "proc", "sysfs", "devfs",
    "efivarfs", "nullfs",
];

/// Title for a disk, from the name the OS reports and its mount point.
pub fn disk_label(name: &str, mount_point: &Path, windows: bool) -> String {
    let mount = mount_point.display().to_string();
    let useful_name = !name.trim().is_empty() && !name.starts_with("/dev/");
    if windows {
        let drive = mount.trim_end_matches('\\');
        let name = if useful_name { name } else { "Local Disk" };
        format!("{name} ({drive})")
    } else if useful_name {
        name.to_string()
    } else {
        mount
    }
}

/// Whether a mount should appear in the list of disks.
pub fn is_user_visible(mount_point: &Path, file_system: &str) -> bool {
    if HIDDEN_FILE_SYSTEMS.contains(&file_system.to_ascii_lowercase().as_str()) {
        return false;
    }
    let mount = mount_point.to_string_lossy();
    if cfg!(target_os = "macos") || mount.starts_with("/System/Volumes/") {
        // The sealed system volume's helpers (VM, Preboot, Update, ...) are not
        // user-facing; `/System/Volumes/Data` is reached through "/".
        if mount.starts_with("/System/Volumes/") || mount.starts_with("/private/var/vm") {
            return false;
        }
    }
    const HIDDEN_PREFIXES: &[&str] = &["/snap/", "/run/", "/sys/", "/proc/", "/dev/", "/boot/efi"];
    !HIDDEN_PREFIXES
        .iter()
        .any(|prefix| mount.starts_with(prefix))
}

/// The path to scan for a mount point.
pub fn scan_root_for(mount_point: &Path) -> PathBuf {
    if cfg!(target_os = "macos") && mount_point == Path::new("/") {
        let data = Path::new("/System/Volumes/Data");
        if data.is_dir() {
            return data.to_path_buf();
        }
    }
    mount_point.to_path_buf()
}

/// Lists user-visible mounted disks, largest first.
pub fn list_disks() -> Vec<DiskInfo> {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let mut list: Vec<DiskInfo> = Vec::new();
    for disk in disks.iter() {
        let mount_point = disk.mount_point().to_path_buf();
        let file_system = disk.file_system().to_string_lossy().into_owned();
        if !is_user_visible(&mount_point, &file_system) {
            continue;
        }
        if list.iter().any(|d| d.mount_point == mount_point) {
            continue;
        }
        let total = disk.total_space();
        let available = disk.available_space().min(total);
        let name = disk.name().to_string_lossy().into_owned();
        list.push(DiskInfo {
            label: disk_label(&name, &mount_point, cfg!(windows)),
            name,
            scan_root: scan_root_for(&mount_point),
            mount_point,
            file_system,
            total,
            available,
            used: total - available,
            removable: disk.is_removable(),
        });
    }
    list.sort_by_key(|d| std::cmp::Reverse(d.total));
    list
}

/// Total and available bytes of the disk holding `path`, picked by longest mount-point prefix.
pub fn disk_for_path(path: &Path) -> Option<DiskInfo> {
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    let disk = disks
        .iter()
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())?;
    let total = disk.total_space();
    let available = disk.available_space().min(total);
    let mount_point = disk.mount_point().to_path_buf();
    let name = disk.name().to_string_lossy().into_owned();
    Some(DiskInfo {
        label: disk_label(&name, disk.mount_point(), cfg!(windows)),
        name,
        scan_root: scan_root_for(&mount_point),
        mount_point,
        file_system: disk.file_system().to_string_lossy().into_owned(),
        total,
        available,
        used: total - available,
        removable: disk.is_removable(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_virtual_file_systems() {
        assert!(!is_user_visible(Path::new("/dev/shm"), "tmpfs"));
        assert!(!is_user_visible(Path::new("/snap/core/1"), "squashfs"));
        assert!(!is_user_visible(Path::new("/run/user/1000"), "ext4"));
    }

    #[test]
    fn hides_macos_system_helper_volumes() {
        assert!(!is_user_visible(Path::new("/System/Volumes/VM"), "apfs"));
        assert!(!is_user_visible(Path::new("/System/Volumes/Data"), "apfs"));
    }

    #[test]
    fn shows_regular_disks() {
        assert!(is_user_visible(Path::new("/"), "apfs"));
        assert!(is_user_visible(Path::new("/home"), "ext4"));
        assert!(is_user_visible(Path::new("D:\\"), "NTFS"));
        assert!(is_user_visible(Path::new("/Volumes/Backup"), "apfs"));
    }

    #[test]
    fn labels_are_human_friendly_on_every_os() {
        assert_eq!(
            disk_label("Macintosh HD", Path::new("/"), false),
            "Macintosh HD"
        );
        assert_eq!(disk_label("/dev/nvme0n1p2", Path::new("/"), false), "/");
        assert_eq!(
            disk_label("/dev/sdb1", Path::new("/media/usb"), false),
            "/media/usb"
        );
        assert_eq!(disk_label("", Path::new("C:\\"), true), "Local Disk (C:)");
        assert_eq!(disk_label("Data", Path::new("D:\\"), true), "Data (D:)");
    }

    #[test]
    fn listing_disks_does_not_panic() {
        for disk in list_disks() {
            assert!(disk.used <= disk.total);
        }
    }
}
