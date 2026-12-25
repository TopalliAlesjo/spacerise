//! Details of a DLL or driver, to help the user find out which program it belongs to.
//!
//! Spacerise never removes these files (D48): it shows who made them, what they are for,
//! which programs next to them load them, and what their folder says about their owner.
//!
//! The file is only read, in small bounded pieces (see [`pe`]): it is never loaded or run. A
//! cloud-only file is not opened, because reading it would download it. A signature is only
//! reported as *present*: checking that it is valid needs the system's certificates.

mod owner;
mod pe;

use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::scan::platform;
use crate::{Error, Result};

/// Most programs named in [`LibraryInfo::used_by`].
const MAX_USED_BY: usize = 5;
/// Limits of the search for programs that use a library.
const MAX_ENTRIES: usize = 5_000;
const MAX_PROGRAMS: usize = 300;
const MAX_DEPTH: usize = 4;

/// Whether a file carries a signature. Nothing here says that a signature is valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Signed {
    /// A signature block is present in the file. It was not checked.
    Embedded,
    /// No signature in the file. Windows signs many of its own files elsewhere (catalogs).
    None,
    /// The file could not be read as a Windows program.
    Unknown,
}

/// What the location of a file says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Hint {
    /// Inside the Windows folder.
    System,
    /// Inside an installed app or game.
    InstalledApp,
    /// Part of a software project or of a developer tool.
    Development,
    /// The location says nothing certain.
    Unknown,
}

/// Everything found out about one library.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryInfo {
    /// The file.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub path: PathBuf,
    /// Bytes on disk.
    pub size: u64,
    /// Modification time, Unix seconds.
    pub modified: Option<i64>,
    /// What the file says it is.
    pub description: Option<String>,
    /// Who the file says made it.
    pub company: Option<String>,
    /// Product the file says it is part of.
    pub product: Option<String>,
    /// File version.
    pub version: Option<String>,
    /// Name it was built with, when it says so.
    pub original_name: Option<String>,
    /// `x86`, `x64`, `arm`, `arm64`, or `any` for .NET code that runs on all of them. `None`
    /// when the file is not a Windows program.
    pub architecture: Option<String>,
    /// Whether a signature is present.
    pub signed: Signed,
    /// Up to five programs or libraries near it that load it by name.
    pub used_by: Vec<String>,
    /// Whether they were looked for: not for a system file, one that is only in the cloud or one
    /// that is not a Windows program.
    pub used_by_checked: bool,
    /// App, tool or project that owns the folder it is in, as far as the path tells.
    pub owner_app: Option<String>,
    /// What the location says.
    pub hint: Hint,
}

/// Reads the details of a library. Files that are not Windows programs, or are damaged, give
/// what can be known without their contents.
pub fn inspect_library(path: &Path) -> Result<LibraryInfo> {
    let path = std::path::absolute(path).map_err(|e| Error::io(path, e))?;
    let md = std::fs::symlink_metadata(&path).map_err(|e| Error::io(&path, e))?;
    if !md.is_file() {
        return Err(Error::InvalidInput(format!(
            "{} is not a file",
            path.display()
        )));
    }
    let meta = platform::meta_info(&md);
    let owner = owner::owner(&path);
    let mut info = LibraryInfo {
        size: if meta.cloud_only { 0 } else { meta.alloc },
        modified: meta.mtime,
        description: None,
        company: None,
        product: None,
        version: None,
        original_name: None,
        architecture: None,
        signed: Signed::Unknown,
        used_by: Vec::new(),
        used_by_checked: false,
        owner_app: owner.app,
        hint: owner.hint,
        path,
    };
    if meta.cloud_only {
        return Ok(info);
    }
    let file = File::open(&info.path).map_err(|e| Error::io(&info.path, e))?;
    let Some(mut pe) = pe::Pe::open(file, md.len()) else {
        return Ok(info);
    };
    info.architecture = pe.architecture().map(str::to_string);
    info.signed = pe.signed();
    if let Some(version) = pe.version_info() {
        info.description = version.get("FileDescription");
        info.company = version.get("CompanyName");
        info.product = version.get("ProductName");
        info.version = version.get("FileVersion").or(version.file_version.clone());
        info.original_name = version.get("OriginalFilename");
    }
    // Every program uses the system's libraries: a list of five would say nothing.
    if info.hint != Hint::System {
        info.used_by = used_by(&info.path, owner.root.as_deref());
        info.used_by_checked = true;
    }
    Ok(info)
}

/// Names of programs, then of other libraries, whose import tables name this file. Looks in
/// the app's folder when it is known, and otherwise in the file's own folder.
fn used_by(library: &Path, app_root: Option<&Path>) -> Vec<String> {
    let (Some(name), Some(folder)) = (library.file_name(), library.parent()) else {
        return Vec::new();
    };
    let name = name.to_string_lossy().to_lowercase();
    // The file's own folder first: it is where Windows looks for libraries first.
    let mut programs = nearby_programs(folder);
    if let Some(root) = app_root.filter(|r| *r != folder) {
        let seen: BTreeSet<PathBuf> = programs.iter().cloned().collect();
        programs.extend(
            nearby_programs(root)
                .into_iter()
                .filter(|p| !seen.contains(p)),
        );
    }
    programs.retain(|p| p != library);
    programs.sort_by_key(|p| !has_extension(p, &["exe"]));
    let mut names: Vec<String> = Vec::new();
    for program in programs.iter().take(MAX_PROGRAMS) {
        let Some(shown) = program
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
        else {
            continue;
        };
        if names.contains(&shown) {
            continue;
        }
        let uses = File::open(program)
            .ok()
            .and_then(|f| {
                let len = f.metadata().ok()?.len();
                pe::Pe::open(f, len)
            })
            .is_some_and(|mut pe| pe.imports(&name));
        if uses {
            names.push(shown);
            if names.len() == MAX_USED_BY {
                break;
            }
        }
    }
    names
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .is_some_and(|x| extensions.iter().any(|e| x.eq_ignore_ascii_case(e)))
}

/// Programs and libraries in a folder and a few levels below, nearest first, by name. Links
/// are not followed and cloud-only files and folders are left alone.
fn nearby_programs(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut level = vec![folder.to_path_buf()];
    let mut entries_left = MAX_ENTRIES;
    for _ in 0..MAX_DEPTH {
        let mut next = Vec::new();
        for dir in &level {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            let mut here = Vec::new();
            for entry in entries.flatten() {
                if entries_left == 0 {
                    break;
                }
                entries_left -= 1;
                let path = entry.path();
                let Ok(md) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if platform::is_cloud_only(&md) {
                    continue;
                }
                if md.is_dir() {
                    next.push(path);
                } else if md.is_file() && has_extension(&path, &["exe", "dll", "ocx", "cpl"]) {
                    here.push(path);
                }
            }
            here.sort();
            found.append(&mut here);
        }
        next.sort();
        level = next;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_info::pe::build::{Spec, build};

    #[test]
    fn describes_a_library_and_who_uses_it() {
        // On Windows the temporary folder is in AppData, which says "no known owner".
        let dir = if cfg!(windows) {
            tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap()
        } else {
            tempfile::tempdir().unwrap()
        };
        let app = dir.path().join("Program Files/Paint Studio");
        std::fs::create_dir_all(app.join("bin/plugins")).unwrap();
        let write = |name: &str, spec: &Spec| {
            std::fs::write(app.join(name), build(spec)).unwrap();
        };
        let dll = Spec {
            strings: vec![
                ("CompanyName", "Example S.r.l."),
                ("FileDescription", "Colour engine"),
                ("FileVersion", "1.2.3"),
                ("OriginalFilename", "color.dll"),
                ("ProductName", "Paint Studio"),
            ],
            signed: true,
            ..Spec::default()
        };
        write("bin/plugins/Color.dll", &dll);
        let importing = |names: &[&'static str]| Spec {
            imports: names.to_vec(),
            ..Spec::default()
        };
        write("Paint.exe", &importing(&["KERNEL32.dll", "COLOR.DLL"]));
        write("bin/helper.dll", &importing(&["color.dll"]));
        write("bin/other.exe", &importing(&["KERNEL32.dll"]));

        let info = inspect_library(&app.join("bin/plugins/Color.dll")).unwrap();
        assert_eq!(info.company.as_deref(), Some("Example S.r.l."));
        assert_eq!(info.description.as_deref(), Some("Colour engine"));
        assert_eq!(info.product.as_deref(), Some("Paint Studio"));
        assert_eq!(info.version.as_deref(), Some("1.2.3"));
        assert_eq!(info.original_name.as_deref(), Some("color.dll"));
        assert_eq!(info.architecture.as_deref(), Some("x64"));
        assert_eq!(info.signed, Signed::Embedded);
        assert_eq!(info.used_by, ["Paint.exe", "helper.dll"]);
        assert!(info.used_by_checked);
        assert_eq!(info.owner_app.as_deref(), Some("Paint Studio"));
        assert_eq!(info.hint, Hint::InstalledApp);
        assert!(info.size > 0 && info.modified.is_some());

        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["signed"], "embedded");
        assert_eq!(json["hint"], "installedApp");
        assert_eq!(json["usedBy"][0], "Paint.exe");
        assert_eq!(json["ownerApp"], "Paint Studio");
        assert!(json["originalName"].is_string());
    }

    #[test]
    fn at_most_five_programs_are_named() {
        let dir = tempfile::tempdir().unwrap();
        let spec = Spec {
            imports: vec!["a.dll"],
            ..Spec::default()
        };
        for i in 0..8 {
            std::fs::write(dir.path().join(format!("p{i}.exe")), build(&spec)).unwrap();
        }
        std::fs::write(dir.path().join("a.dll"), build(&Spec::default())).unwrap();
        let info = inspect_library(&dir.path().join("a.dll")).unwrap();
        assert_eq!(info.used_by.len(), MAX_USED_BY);
    }

    #[test]
    fn other_files_give_what_can_be_known() {
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in [("text.dll", &b"just text"[..]), ("empty.dll", b"")] {
            let file = dir.path().join(name);
            std::fs::write(&file, bytes).unwrap();
            let info = inspect_library(&file).unwrap();
            assert_eq!(info.architecture, None);
            assert_eq!(info.signed, Signed::Unknown);
            assert!(info.description.is_none() && info.used_by.is_empty());
            assert!(!info.used_by_checked);
        }
        assert!(inspect_library(dir.path()).is_err());
        assert!(inspect_library(&dir.path().join("missing.dll")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("real.dll"), build(&Spec::default())).unwrap();
        let link = dir.path().join("link.dll");
        std::os::unix::fs::symlink(dir.path().join("real.dll"), &link).unwrap();
        assert!(inspect_library(&link).is_err());
    }
}
