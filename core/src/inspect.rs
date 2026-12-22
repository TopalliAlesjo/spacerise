//! One walk over a folder that both measures it and looks for contents that must not be
//! cleaned with it: DLLs and drivers, libraries and keychains, mounted disks, git
//! repositories, cloud-only files and folders that cannot be read.
//!
//! Links are never followed and only metadata is read. The safety guard decides what each
//! finding means (see [`crate::safety`]); this module only reports.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::scan::{
    CancelToken, IssueKind, Measure, NodeId, NodeKind, ScanOptions, fingerprint, platform, scan,
};
use crate::{Error, Result};

/// Files the user must verify by hand before they go: libraries and drivers that other
/// programs may load. Three letters each, compared ignoring case on every OS.
const VERIFY_EXTENSIONS: &[&[u8]] = &[b"dll", b"ocx", b"sys", b"drv", b"cpl"];

/// How many example paths are kept.
const MAX_EXAMPLES: usize = 3;

/// File-name endings that are always protected, wherever they are.
const PROTECTED_SUFFIXES: &[&str] = &[
    ".keychain",
    ".keychain-db",
    ".photoslibrary",
    ".musiclibrary",
    ".tvlibrary",
    ".photolibrary",
    ".aplibrary",
    ".fcpbundle",
];

/// Files found in a folder (or the file itself) that the user must verify by hand.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Verify {
    /// How many there are.
    pub count: u64,
    /// Up to three of their paths.
    pub examples: Vec<String>,
}

/// What an inspected path contains that matters for cleaning it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contents {
    /// DLLs, drivers and the like.
    pub verify: Verify,
    /// A nested photo, music or video library, or a keychain.
    pub protected: Option<PathBuf>,
    /// Another disk mounted inside.
    pub mount: Option<PathBuf>,
    /// A nested `.git` entry.
    pub repo: Option<PathBuf>,
    /// A nested cloud-only file.
    pub cloud_only: Option<PathBuf>,
    /// A folder that could not be listed, so nothing is known about what is in it.
    pub unreadable: Option<PathBuf>,
}

/// Size and contents of one path, from a single walk.
#[derive(Debug, Clone)]
pub struct Inspection {
    /// Size, file count and dates.
    pub measure: Measure,
    /// Contents that matter for cleaning.
    pub contents: Contents,
}

/// Whether a file name belongs to a DLL, driver or similar file. Trailing dots and spaces
/// are ignored, as Windows does.
pub fn needs_verification(name: &OsStr) -> bool {
    let bytes = name.as_encoded_bytes();
    let end = bytes
        .iter()
        .rposition(|b| !matches!(b, b'.' | b' '))
        .map_or(0, |i| i + 1);
    let Some((rest, extension)) = bytes[..end].split_last_chunk::<3>() else {
        return false;
    };
    rest.last() == Some(&b'.')
        && VERIFY_EXTENSIONS
            .iter()
            .any(|e| extension.eq_ignore_ascii_case(e))
}

/// Why a name is always protected, if it is.
pub(crate) fn protected_name(name: &OsStr) -> Option<String> {
    let bytes = name.as_encoded_bytes();
    let ends_with = |suffix: &str| {
        bytes
            .len()
            .checked_sub(suffix.len())
            .is_some_and(|at| bytes[at..].eq_ignore_ascii_case(suffix.as_bytes()))
    };
    if let Some(suffix) = PROTECTED_SUFFIXES.iter().find(|s| ends_with(s)) {
        return Some(format!("{suffix} library"));
    }
    bytes
        .eq_ignore_ascii_case(b"keychains")
        .then(|| "keychains".into())
}

/// Whether a link is really a disk mounted in a folder (Windows volume mount points look
/// like links to `\\?\Volume{...}\`).
pub(crate) fn is_volume_link(path: &Path) -> bool {
    cfg!(windows) && std::fs::read_link(path).is_ok_and(|t| t.to_string_lossy().contains("Volume{"))
}

/// Whether a folder must not be listed, because listing it could download it.
fn is_unlisted_cloud_folder(md: &std::fs::Metadata) -> bool {
    cfg!(target_os = "macos") && md.is_dir() && platform::is_cloud_only(md)
}

/// Measures `path` and inspects everything inside it, in one walk.
pub fn inspect(path: &Path, cancel: &CancelToken) -> Result<Inspection> {
    inspect_with(path, cancel, 0)
}

/// [`inspect`] with a number of threads (0: as many as the CPUs suggest), for callers that
/// inspect many paths side by side.
pub(crate) fn inspect_with(
    path: &Path,
    cancel: &CancelToken,
    threads: usize,
) -> Result<Inspection> {
    cancel.check()?;
    let own = fingerprint(path)?;
    let md = std::fs::symlink_metadata(path).map_err(|e| Error::io(path, e))?;
    if !md.is_dir() || is_unlisted_cloud_folder(&md) {
        return Ok(inspect_single(path, &md, own));
    }

    let options = ScanOptions {
        threads,
        ..ScanOptions::new(path)
    };
    let tree = scan(&options, cancel, |_| {})?;
    let root = tree.root().ok_or_else(|| {
        Error::io(
            path,
            std::io::Error::new(std::io::ErrorKind::NotFound, "empty"),
        )
    })?;
    let measure = Measure {
        size: root.size(),
        apparent: root.apparent_size(),
        files: root.file_count(),
        newest_mtime: root.newest_mtime(),
        fingerprint: own,
    };

    let mut contents = Contents::default();
    let mut verify: Vec<NodeId> = Vec::new();
    let note = |slot: &mut Option<PathBuf>, id: NodeId| {
        if slot.is_none() {
            *slot = Some(tree.path(id));
        }
    };
    for id in tree.ids().skip(1) {
        let Some(node) = tree.get(id) else { continue };
        let name = tree.name(id);
        if *name == *".git" {
            note(&mut contents.repo, id);
        }
        if node.kind() == NodeKind::Symlink {
            // Only the link would go, never what it points to.
            if is_volume_link_node(&tree, id) {
                note(&mut contents.mount, id);
            }
            continue;
        }
        if protected_name(&name).is_some() {
            note(&mut contents.protected, id);
        }
        if node.is_mount_point() {
            note(&mut contents.mount, id);
        }
        if node.is_dir() {
            // On macOS cloud-only folders are not listed: what they hold is unknown.
            if cfg!(target_os = "macos") && node.is_cloud_only() {
                note(&mut contents.unreadable, id);
            }
            continue;
        }
        if node.is_cloud_only() {
            note(&mut contents.cloud_only, id);
        }
        if needs_verification(&name) {
            verify.push(id);
        }
    }
    let mut examples: Vec<PathBuf> = verify.iter().map(|id| tree.path(*id)).collect();
    examples.sort();
    contents.verify = Verify {
        count: verify.len() as u64,
        examples: examples
            .iter()
            .take(MAX_EXAMPLES)
            .map(|p| p.display().to_string())
            .collect(),
    };

    // Entries that vanished during the walk are not a problem; anything else hides contents.
    let hidden = tree
        .issues()
        .iter()
        .find(|issue| issue.kind != IssueKind::NotFound);
    if let Some(issue) = hidden {
        contents.unreadable = Some(issue.path.clone().unwrap_or_else(|| path.to_path_buf()));
    } else if tree.stats().errors > tree.issues().len() as u64 {
        contents.unreadable = Some(path.to_path_buf());
    }
    if contents.mount.is_none() {
        contents.mount = mounted_inside(path);
    }
    Ok(Inspection { measure, contents })
}

fn is_volume_link_node(tree: &crate::scan::ScanTree, id: NodeId) -> bool {
    cfg!(windows) && is_volume_link(&tree.path(id))
}

/// Tests the name as given and the one on disk: `driver.ſyſ` opens `driver.sys` on file
/// systems that ignore case, and Windows has short names.
fn file_needs_verification(path: &Path) -> bool {
    let real = path.canonicalize().ok();
    [Some(path), real.as_deref()]
        .into_iter()
        .flatten()
        .filter_map(Path::file_name)
        .any(needs_verification)
}

/// A file, a link, or a cloud-only folder that must not be listed.
fn inspect_single(
    path: &Path,
    md: &std::fs::Metadata,
    fingerprint: crate::scan::Fingerprint,
) -> Inspection {
    let info = platform::meta_info(md);
    let is_dir = md.is_dir();
    let mut contents = Contents::default();
    if is_dir {
        contents.unreadable = Some(path.to_path_buf());
    } else if !md.file_type().is_symlink() && file_needs_verification(path) {
        contents.verify = Verify {
            count: 1,
            examples: vec![path.display().to_string()],
        };
    }
    Inspection {
        measure: Measure {
            size: if info.cloud_only { 0 } else { info.alloc },
            apparent: if is_dir { 0 } else { info.apparent },
            files: u64::from(!is_dir),
            newest_mtime: info.mtime,
            fingerprint,
        },
        contents,
    }
}

/// A mount point below `path` from the system's list. Device numbers miss Linux bind mounts
/// of the same disk, whose real files a deletion would reach.
fn mounted_inside(path: &Path) -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let real = path.canonicalize().ok()?;
    let table = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    mount_points(&table).find(|m| *m != real && m.starts_with(&real))
}

/// Every mount point of a Linux system: bind mounts have the device number of their disk, so
/// nothing else tells them apart. Empty on other systems.
pub(crate) fn all_mount_points() -> Vec<PathBuf> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let table = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    mount_points(&table).collect()
}

/// Mount points of a Linux `mountinfo` table (fifth field; spaces are written as `\040`).
fn mount_points(table: &str) -> impl Iterator<Item = PathBuf> + '_ {
    table.lines().filter_map(|line| {
        let field = line.split(' ').nth(4)?;
        Some(PathBuf::from(
            field
                .replace("\\040", " ")
                .replace("\\011", "\t")
                .replace("\\012", "\n")
                .replace("\\134", "\\"),
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dll_names_are_recognised_whatever_the_case() {
        for name in [
            "a.dll", "A.DLL", "x.Ocx", "d.SYS", "p.drv", "c.cpl", "a.b.dll", "a.dll.", "a.dll ",
        ] {
            assert!(needs_verification(OsStr::new(name)), "{name}");
        }
        for name in [
            "dll",
            "adll",
            "a.dylib",
            "a.so",
            "a.dll.config",
            "a.dlls",
            "sys",
            "",
            "...",
        ] {
            assert!(!needs_verification(OsStr::new(name)), "{name}");
        }
    }

    #[test]
    fn protected_names_ignore_case() {
        assert!(protected_name(OsStr::new("Photos.PhotosLibrary")).is_some());
        assert!(protected_name(OsStr::new("Keychains")).is_some());
        assert!(protected_name(OsStr::new("photos")).is_none());
    }

    #[test]
    fn mountinfo_fields_are_decoded() {
        let table = "36 35 98:0 /src /home/me/my\\040disk rw,noatime master:1 - ext4 /dev/x rw\n\
                     37 35 98:0 / / rw - ext4 /dev/x rw\n";
        let found: Vec<PathBuf> = mount_points(table).collect();
        assert_eq!(
            found,
            vec![PathBuf::from("/home/me/my disk"), PathBuf::from("/")]
        );
    }
}
