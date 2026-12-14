//! Per-OS metadata extraction. Only metadata is read: file contents are never
//! opened, so cloud placeholders are never downloaded by a scan.

use std::fs::Metadata;
use std::time::UNIX_EPOCH;

/// Metadata the scanner needs, normalised across platforms.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct MetaInfo {
    /// Bytes allocated on disk.
    pub alloc: u64,
    /// Logical length.
    pub apparent: u64,
    /// Modification time, Unix seconds.
    pub mtime: Option<i64>,
    /// Content lives only in the cloud.
    pub cloud_only: bool,
    /// Device id (0 when unknown).
    pub dev: u64,
    /// Inode / file id (0 when unknown).
    pub ino: u64,
    /// Number of hard links (1 when unknown).
    pub nlink: u64,
}

/// `SF_DATALESS` from `<sys/stat.h>`: the file's data lives in the cloud (iCloud, File Provider).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) const MACOS_SF_DATALESS: u32 = 0x4000_0000;

/// Windows attributes that mark a cloud placeholder (OneDrive, Dropbox, ...):
/// `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS`, `FILE_ATTRIBUTE_RECALL_ON_OPEN`, `FILE_ATTRIBUTE_OFFLINE`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const WINDOWS_CLOUD_ATTRIBUTES: u32 = 0x0040_0000 | 0x0004_0000 | 0x0000_1000;

/// Whether macOS `st_flags` mark a dataless (cloud-only) file.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn macos_flags_are_dataless(st_flags: u32) -> bool {
    st_flags & MACOS_SF_DATALESS != 0
}

/// Whether Windows file attributes mark a cloud placeholder.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn windows_attributes_are_cloud(attributes: u32) -> bool {
    attributes & WINDOWS_CLOUD_ATTRIBUTES != 0
}

fn mtime_secs(md: &Metadata) -> Option<i64> {
    let modified = md.modified().ok()?;
    match modified.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).ok(),
        Err(e) => i64::try_from(e.duration().as_secs()).ok().map(|s| -s),
    }
}

/// Whether the metadata describes a cloud-only placeholder.
pub(crate) fn is_cloud_only(md: &Metadata) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        macos_flags_are_dataless(md.st_flags())
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        windows_attributes_are_cloud(md.file_attributes())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = md;
        false
    }
}

/// Extracts [`MetaInfo`] from `lstat`-style metadata.
pub(crate) fn meta_info(md: &Metadata) -> MetaInfo {
    let cloud_only = is_cloud_only(md);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        MetaInfo {
            alloc: md.blocks().saturating_mul(512),
            apparent: md.len(),
            mtime: mtime_secs(md),
            cloud_only,
            dev: md.dev(),
            ino: md.ino(),
            nlink: md.nlink(),
        }
    }
    #[cfg(not(unix))]
    {
        // Windows: stable Rust exposes no cheap file id or allocation size, so the
        // logical size is used and hard links are not de-duplicated (see DECISIONS.md).
        MetaInfo {
            alloc: if cloud_only { 0 } else { md.len() },
            apparent: md.len(),
            mtime: mtime_secs(md),
            cloud_only,
            dev: 0,
            ino: 0,
            nlink: 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dataless_flag_detection() {
        assert!(macos_flags_are_dataless(MACOS_SF_DATALESS));
        assert!(macos_flags_are_dataless(MACOS_SF_DATALESS | 0x20));
        assert!(!macos_flags_are_dataless(0x20));
    }

    #[test]
    fn windows_cloud_attribute_detection() {
        assert!(windows_attributes_are_cloud(0x0040_0000)); // recall on data access
        assert!(windows_attributes_are_cloud(0x0004_0000)); // recall on open
        assert!(windows_attributes_are_cloud(0x0000_1000)); // offline
        assert!(!windows_attributes_are_cloud(0x0000_0020)); // archive
    }

    #[test]
    fn regular_file_is_not_cloud_only() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f.txt");
        std::fs::write(&file, b"hello").unwrap();
        let md = std::fs::symlink_metadata(&file).unwrap();
        let info = meta_info(&md);
        assert!(!info.cloud_only);
        assert_eq!(info.apparent, 5);
        assert!(info.mtime.is_some());
    }
}
