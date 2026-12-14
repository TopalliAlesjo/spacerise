//! File types, by extension: what kind of files fill a folder.

use std::ffi::OsStr;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::scan::{NodeId, NodeKind, ScanTree};

/// A broad kind of file, recognised by extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileType {
    /// Movies and screen recordings.
    Video,
    /// Photos and pictures.
    Image,
    /// Music and recordings.
    Audio,
    /// Compressed archives.
    Archive,
    /// Disk images and virtual machines.
    DiskImage,
    /// Installers and packages.
    Installer,
    /// Documents, spreadsheets, presentations, e-books.
    Document,
    /// Everything else.
    Other,
}

impl FileType {
    /// Every type, in display order.
    pub const ALL: [FileType; 8] = [
        FileType::Video,
        FileType::Image,
        FileType::Audio,
        FileType::Archive,
        FileType::DiskImage,
        FileType::Installer,
        FileType::Document,
        FileType::Other,
    ];

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            FileType::Video => "Videos",
            FileType::Image => "Images",
            FileType::Audio => "Audio",
            FileType::Archive => "Archives",
            FileType::DiskImage => "Disk images",
            FileType::Installer => "Installers",
            FileType::Document => "Documents",
            FileType::Other => "Other",
        }
    }

    /// The kebab-case id used on the command line and in JSON.
    pub fn id(self) -> &'static str {
        match self {
            FileType::Video => "video",
            FileType::Image => "image",
            FileType::Audio => "audio",
            FileType::Archive => "archive",
            FileType::DiskImage => "disk-image",
            FileType::Installer => "installer",
            FileType::Document => "document",
            FileType::Other => "other",
        }
    }

    /// Parses an id such as `video` or `disk-image` (plural and `_` accepted).
    pub fn parse(text: &str) -> Option<FileType> {
        let wanted = text.trim().to_ascii_lowercase().replace('_', "-");
        let wanted = wanted.trim_end_matches('s');
        FileType::ALL.into_iter().find(|t| {
            t.id() == wanted || t.label().to_ascii_lowercase().trim_end_matches('s') == wanted
        })
    }
}

// Ambiguous extensions are left out on purpose: `.mts` is also a TypeScript module and
// `.key` also a private key, so they stay "Other" rather than being mislabelled.
const VIDEO: &[&str] = &[
    "mp4", "mov", "mkv", "avi", "wmv", "m4v", "webm", "flv", "mpg", "mpeg", "3gp", "m2ts", "vob",
];
const IMAGE: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "heic", "heif", "webp", "tif", "tiff", "bmp", "raw", "cr2", "cr3",
    "nef", "arw", "dng", "orf", "rw2", "psd", "svg", "ico",
];
const AUDIO: &[&str] = &[
    "mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "aif", "aiff", "wma", "alac", "mid", "midi",
];
const ARCHIVE: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz4", "lzma", "cab",
];
const DISK_IMAGE: &[&str] = &[
    "dmg",
    "iso",
    "img",
    "vhd",
    "vhdx",
    "vmdk",
    "qcow2",
    "vdi",
    "ova",
    "ovf",
    "ipsw",
    "sparseimage",
    "sparsebundle",
];
const INSTALLER: &[&str] = &[
    "pkg", "mpkg", "msi", "msix", "appx", "exe", "appimage", "deb", "rpm", "apk", "ipa", "xip",
    "snap", "flatpak",
];
const DOCUMENT: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "pages", "numbers",
    "rtf", "txt", "md", "csv", "epub", "mobi",
];

/// The type of a file, from its name's extension (case-insensitive).
pub fn file_type(name: &OsStr) -> FileType {
    let Some(ext) = Path::new(name).extension() else {
        return FileType::Other;
    };
    let ext = ext.to_string_lossy().to_ascii_lowercase();
    let tables: [(&[&str], FileType); 7] = [
        (VIDEO, FileType::Video),
        (IMAGE, FileType::Image),
        (AUDIO, FileType::Audio),
        (ARCHIVE, FileType::Archive),
        (DISK_IMAGE, FileType::DiskImage),
        (INSTALLER, FileType::Installer),
        (DOCUMENT, FileType::Document),
    ];
    tables
        .iter()
        .find(|(exts, _)| exts.contains(&ext.as_str()))
        .map_or(FileType::Other, |(_, t)| *t)
}

/// Bytes and file count of one type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeTotal {
    /// The type.
    pub file_type: FileType,
    /// Bytes on disk.
    pub size: u64,
    /// Number of files.
    pub files: u64,
}

/// What kinds of files fill the subtree under `id`, largest first. Cloud-only files and
/// extra hard links take no space and are left out.
pub fn type_summary(tree: &ScanTree, id: NodeId) -> Vec<TypeTotal> {
    let mut totals: Vec<TypeTotal> = FileType::ALL
        .iter()
        .map(|&file_type| TypeTotal {
            file_type,
            size: 0,
            files: 0,
        })
        .collect();
    let mut stack = vec![id];
    while let Some(current) = stack.pop() {
        let Some(node) = tree.get(current) else {
            continue;
        };
        match node.kind() {
            NodeKind::Dir => stack.extend(tree.children(current)),
            NodeKind::File if !node.is_cloud_only() && !node.is_hardlink_duplicate() => {
                let t = file_type(&tree.name(current));
                let slot = &mut totals[t as usize];
                slot.size += node.size();
                slot.files += 1;
            }
            _ => {}
        }
    }
    totals.retain(|t| t.files > 0);
    totals.sort_by(|a, b| {
        b.size
            .cmp(&a.size)
            .then_with(|| a.file_type.cmp(&b.file_type))
    });
    totals
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_extension_ignoring_case() {
        assert_eq!(file_type(OsStr::new("Holiday.MOV")), FileType::Video);
        assert_eq!(file_type(OsStr::new("IMG_0001.HEIC")), FileType::Image);
        assert_eq!(file_type(OsStr::new("song.flac")), FileType::Audio);
        assert_eq!(file_type(OsStr::new("backup.tar.gz")), FileType::Archive);
        assert_eq!(file_type(OsStr::new("ubuntu.iso")), FileType::DiskImage);
        assert_eq!(file_type(OsStr::new("Setup.exe")), FileType::Installer);
        assert_eq!(file_type(OsStr::new("report.pdf")), FileType::Document);
        assert_eq!(file_type(OsStr::new("Makefile")), FileType::Other);
        assert_eq!(file_type(OsStr::new(".bashrc")), FileType::Other);
        // Ambiguous: TypeScript modules and private keys are not videos or documents.
        assert_eq!(file_type(OsStr::new("index.d.mts")), FileType::Other);
        assert_eq!(file_type(OsStr::new("server.key")), FileType::Other);
    }

    #[test]
    fn parses_ids_labels_and_plurals() {
        assert_eq!(FileType::parse("video"), Some(FileType::Video));
        assert_eq!(FileType::parse("Videos"), Some(FileType::Video));
        assert_eq!(FileType::parse("disk_image"), Some(FileType::DiskImage));
        assert_eq!(FileType::parse("disk-images"), Some(FileType::DiskImage));
        assert_eq!(FileType::parse("nope"), None);
    }

    #[test]
    fn summarizes_a_scanned_folder() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, bytes: usize| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![b'x'; bytes]).unwrap();
        };
        write("movies/a.mp4", 300_000);
        write("movies/b.mkv", 200_000);
        write("docs/c.pdf", 10_000);
        write("misc/notes", 1_000);
        let tree = crate::scan::scan(
            &crate::scan::ScanOptions::new(dir.path()),
            &crate::scan::CancelToken::new(),
            |_| {},
        )
        .unwrap();
        let summary = type_summary(&tree, NodeId::ROOT);
        assert_eq!(summary[0].file_type, FileType::Video);
        assert_eq!(summary[0].files, 2);
        assert!(summary.iter().any(|t| t.file_type == FileType::Document));
        assert!(summary.iter().any(|t| t.file_type == FileType::Other));
        let movies = tree.find(&dir.path().join("movies")).unwrap();
        let only_movies = type_summary(&tree, movies);
        assert_eq!(only_movies.len(), 1);
    }
}
