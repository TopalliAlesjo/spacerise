//! Empty folders: folders that hold nothing, or only other empty folders.
//!
//! An empty folder frees no space, so there is never a reason to take a risk with one. Many
//! programs stop working when a folder they made is gone, even an empty one: git does not
//! recognise a repository without `refs`, and PostgreSQL does not start without `pg_notify`. The
//! search leaves out every place where a program may expect its folder to exist (hidden folders,
//! app data, installed programs, bundles, repositories, databases, projects, virtual machines,
//! game libraries) and whatever the safety guard would refuse. Only names and dates are read, links are never followed, and cloud-only
//! folders are not listed. Cleaning goes through the usual preview and guard.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::Metadata;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rayon::prelude::*;
use serde::Serialize;

use crate::analyze::{is_installed_app, now_secs, search_prune_list};
use crate::inspect::{needs_verification, protected_name};
use crate::rules::PathVars;
use crate::safety::{Origin, SafetyGuard};
use crate::scan::{CancelToken, platform};
use crate::{Error, Result};

/// Most folders reported.
const MAX_FOLDERS: usize = 5_000;
/// Folders nested deeper than this are left alone.
const MAX_DEPTH: usize = 100;
/// Levels searched in parallel; below them each thread goes on alone.
const PARALLEL_DEPTH: usize = 4;
/// Folders changed more recently than this may be about to be used.
const RECENT_SECS: i64 = 86_400;

/// Files that systems add by themselves to folders that were only looked at.
const JUNK: &[&str] = &[".DS_Store", "Thumbs.db", "desktop.ini"];

/// Folders of the home folder that are never offered, even when empty (their contents are
/// searched). The guard knows them too, but not under every name on every system.
const USER_FOLDERS: &[&str] = &[
    "3D Objects",
    "Applications",
    "Contacts",
    "Desktop",
    "Documents",
    "Downloads",
    "Dropbox",
    "Favorites",
    "Google Drive",
    "Links",
    "Movies",
    "Music",
    "OneDrive",
    "Pictures",
    "Public",
    "Saved Games",
    "Searches",
    "Sites",
    "Templates",
    "Videos",
];

/// Folders that look like one document or program: what is inside is their own business.
const PACKAGES: &[&str] = &[
    "app",
    "appex",
    "backupdb",
    "band",
    "bundle",
    "component",
    "docc",
    "download",
    "dsym",
    "framework",
    "git",
    "imovielibrary",
    "kext",
    "key",
    "localized",
    "logicx",
    "lrdata",
    "lrlibrary",
    "mdimporter",
    "musiclibrary",
    "numbers",
    "pages",
    "playground",
    "plugin",
    "prefpane",
    "pvm",
    "qlgenerator",
    "rtfd",
    "saver",
    "scptd",
    "sparsebundle",
    "tvlibrary",
    "utm",
    "vmwarevm",
    "vst",
    "vst3",
    "workflow",
    "xcarchive",
    "xcassets",
    "xcdatamodeld",
    "xcframework",
    "xcodeproj",
    "xcworkspace",
    "xpc",
];

/// Names that tell what a folder is for. A folder with one of them is kept with everything below
/// it. Compared without letter case, whether they name a file or a folder.
const MARKERS: &[&str] = &[
    // Folders managed by a tool.
    "CACHEDIR.TAG",
    "conda-meta",
    "pyvenv.cfg",
    // Working copies of version control.
    ".git",
    ".hg",
    ".svn",
    ".bzr",
    ".jj",
    ".fslckout",
    "_FOSSIL_",
    "_darcs",
    "CVS",
    // Databases: PostgreSQL, MySQL and MariaDB, MongoDB, Redis, CouchDB, Kafka, Prometheus,
    // ClickHouse, SQL Server.
    "PG_VERSION",
    "ibdata1",
    "ib_logfile0",
    "#innodb_redo",
    "mysql.ibd",
    "aria_log_control",
    "WiredTiger",
    "WiredTiger.wt",
    "storage.bson",
    "mongod.lock",
    "dump.rdb",
    "appendonlydir",
    "_dbs.couch",
    "meta.properties",
    "chunks_head",
    "preprocessed_configs",
    "master.mdf",
    // Game libraries and stores.
    "steamapps",
    "libraryfolder.vdf",
    ".egstore",
    // App bundles under another name.
    "Info.plist",
    // Projects.
    ".editorconfig",
    ".gitattributes",
    ".gitignore",
    ".gitkeep",
    ".gitmodules",
    ".idea",
    ".keep",
    ".project",
    ".vscode",
    "angular.json",
    "ansible.cfg",
    "BUILD.bazel",
    "build.gradle",
    "build.gradle.kts",
    "build.ninja",
    "build.sbt",
    "build.xml",
    "build.zig",
    "bower.json",
    "Cargo.toml",
    "Cartfile",
    "CMakeCache.txt",
    "CMakeLists.txt",
    "compose.yaml",
    "compose.yml",
    "composer.json",
    "config.status",
    "configure.ac",
    "cookiecutter.json",
    "copier.yml",
    "deno.json",
    "deno.jsonc",
    "docker-compose.yaml",
    "docker-compose.yml",
    "Dockerfile",
    "dune-project",
    "elm.json",
    "Gemfile",
    "go.mod",
    "go.work",
    "gradlew",
    "hugo.toml",
    "Justfile",
    "lerna.json",
    "Makefile",
    "GNUmakefile",
    "manage.py",
    "meson.build",
    "mix.exs",
    "MODULE.bazel",
    "nx.json",
    "package.json",
    "Package.swift",
    "Pipfile",
    "platformio.ini",
    "pnpm-workspace.yaml",
    "Podfile",
    "pom.xml",
    "project.clj",
    "project.godot",
    "ProjectSettings",
    "pubspec.yaml",
    "pyproject.toml",
    "Rakefile",
    "rebar.config",
    "requirements.txt",
    "SConstruct",
    "settings.gradle",
    "settings.gradle.kts",
    "setup.cfg",
    "setup.py",
    "stack.yaml",
    "tsconfig.json",
    "turbo.json",
    "Vagrantfile",
    "WORKSPACE",
    "WORKSPACE.bazel",
];

/// Names that tell the same when they are all there.
const MARKER_SETS: &[&[&str]] = &[
    // Bare git repository, whatever its name.
    &["HEAD", "objects"],
    // Subversion repository.
    &["format", "db", "hooks"],
    // LevelDB and RocksDB.
    &["CURRENT", "LOCK"],
    // MySQL without its own system files.
    &["mysql", "performance_schema"],
    // Cassandra, InfluxDB, Neo4j.
    &["commitlog", "data"],
    &["meta", "wal"],
    &["databases", "transactions"],
    // Mail kept as one file per message: `new` and `tmp` are often empty.
    &["cur", "new", "tmp"],
    // restic and Borg backups.
    &["config", "keys", "snapshots"],
    &["config", "data", "README"],
    // Programs installed by hand, and the Android SDK.
    &["bin", "lib"],
    &["platform-tools", "licenses"],
];

/// Files that tell the same by their extension.
const MARKER_EXTENSIONS: &[&str] = &[
    // Projects of programmers.
    "cabal",
    "csproj",
    "fsproj",
    "gemspec",
    "iml",
    "nimble",
    "rockspec",
    "sln",
    "slnx",
    "tf",
    "uproject",
    "vbproj",
    "vcxproj",
    "xcodeproj",
    "xcworkspace",
    // Projects of audio and video programs.
    "aep",
    "als",
    "cpr",
    "flp",
    "prproj",
    "ptx",
    "rpp",
    // Virtual machines.
    "hdd",
    "qcow2",
    "vbox",
    "vdi",
    "vhd",
    "vhdx",
    "vmdk",
    "vmx",
    // Libraries of music and photos.
    "itl",
    "lrcat",
];

/// A folder with nothing in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmptyFolder {
    /// The outermost empty folder.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub path: PathBuf,
    /// Empty folders inside it, at any depth.
    pub folders: u64,
    /// Newest modification time of the folder and those inside it, Unix seconds.
    pub modified: Option<i64>,
}

/// Result of [`find_empty`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmptyFolders {
    /// Folder that was searched.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub root: PathBuf,
    /// Empty folders, by path.
    pub folders: Vec<EmptyFolder>,
    /// Whether there were more than are listed.
    pub truncated: bool,
}

/// Options for [`find_empty`].
#[derive(Debug, Clone)]
pub struct EmptyOptions {
    /// Folder to search.
    pub root: PathBuf,
    /// Locations of app data and of the home folder.
    pub vars: PathVars,
    /// Decides what may be offered.
    pub guard: Arc<SafetyGuard>,
    /// "Now", in Unix seconds (fixed in tests).
    pub now: i64,
}

impl EmptyOptions {
    /// Options for the current user. Searches the home folder when there is no `root`.
    pub fn detect(root: Option<PathBuf>) -> Result<Self> {
        let root = match root {
            Some(root) => root,
            None => crate::paths::home_dir().ok_or(Error::NoHome)?,
        };
        Ok(Self {
            root: std::path::absolute(&root).map_err(|e| Error::io(&root, e))?,
            vars: PathVars::detect(),
            guard: Arc::new(SafetyGuard::for_current_user()?),
            now: now_secs(),
        })
    }
}

/// Finds the outermost empty folders below a folder. Never deletes anything.
/// `on_folders` is told now and then how many folders were searched.
pub fn find_empty<F>(
    options: &EmptyOptions,
    cancel: &CancelToken,
    on_folders: F,
) -> Result<EmptyFolders>
where
    F: Fn(u64) + Sync,
{
    super::check_root(&options.root)?;
    cancel.check()?;
    let mut result = EmptyFolders {
        root: options.root.clone(),
        folders: Vec::new(),
        truncated: false,
    };
    // Asked to look inside something this search never enters: nothing to offer.
    let home = options.vars.get("home");
    // The home folder and those above it hold many things: their names and files prove nothing.
    let below_home = |a: &&Path| !home.is_some_and(|h| h.starts_with(a));
    let mut above = options.root.ancestors().filter(below_home);
    let inside_kept = above.any(|a| {
        a.file_name().is_some_and(is_kept_name) || is_installed_app(a) || is_marked_folder(a)
    });
    let Ok(md) = std::fs::symlink_metadata(&options.root) else {
        return Ok(result);
    };
    if inside_kept || platform::is_cloud_only(&md) {
        return Ok(result);
    }

    let config = options.guard.config();
    let mut prune = search_prune_list(&options.vars);
    for list in [
        &config.system,
        &config.secrets,
        &config.app_data,
        &config.user_protected,
        &config.trash,
    ] {
        prune.extend(list.iter().cloned());
    }
    prune.extend(crate::inspect::all_mount_points());
    prune.remove(&options.root);

    let search = Search {
        options,
        cancel,
        prune,
        device: platform::meta_info(&std::fs::metadata(&options.root).unwrap_or(md)).dev,
        found: Mutex::default(),
        visited: AtomicU64::new(0),
        on_folders: &on_folders,
    };
    // The folder that was asked for stays, even when it is empty.
    let _ = search.visit(&options.root, 0);
    cancel.check()?;
    let mut folders = search
        .found
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    folders.sort_by(|a, b| a.path.cmp(&b.path));
    result.truncated = folders.len() > MAX_FOLDERS;
    folders.truncate(MAX_FOLDERS);
    result.folders = folders;
    Ok(result)
}

/// Hidden folders, `node_modules`, `repo.git`, libraries, keychains and folders that are really
/// one document.
fn is_kept_name(name: &OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
        || name == "node_modules"
        || protected_name(name).is_some()
        || has_extension(name, PACKAGES)
}

fn has_extension(name: &OsStr, list: &[&str]) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|x| list.iter().any(|known| x.eq_ignore_ascii_case(known)))
}

/// Whether the names in a folder say that a program needs it as it is.
fn is_marked(names: &[OsString]) -> bool {
    let has = |wanted: &&str| names.iter().any(|n| n.eq_ignore_ascii_case(wanted));
    names.iter().any(|name| {
        MARKERS.iter().any(|m| name.eq_ignore_ascii_case(m))
            || has_extension(name, MARKER_EXTENSIONS)
            || needs_verification(name)
            || is_uninstaller(name)
    }) || MARKER_SETS.iter().any(|set| set.iter().all(has))
}

fn is_marked_folder(dir: &Path) -> bool {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    is_marked(&entries.map(|e| e.file_name()).collect::<Vec<_>>())
}

/// What one folder turned out to be.
enum Visit {
    /// Nothing in it, except other empty folders.
    Empty(EmptyFolder),
    /// It holds something, or must be treated as if it did.
    Kept,
}

struct Search<'a> {
    options: &'a EmptyOptions,
    cancel: &'a CancelToken,
    prune: HashSet<PathBuf>,
    device: u64,
    found: Mutex<Vec<EmptyFolder>>,
    visited: AtomicU64,
    on_folders: &'a (dyn Fn(u64) + Sync),
}

impl Search<'_> {
    /// Looks at a folder and everything below it. Empty folders inside one that is kept are
    /// recorded; an empty one is returned, for the folder above to decide.
    fn visit(&self, dir: &Path, depth: usize) -> Visit {
        if self.cancel.is_cancelled() || depth > MAX_DEPTH {
            return Visit::Kept;
        }
        let visited = self.visited.fetch_add(1, Ordering::Relaxed) + 1;
        if visited.is_multiple_of(500) {
            (self.on_folders)(visited);
        }
        let Ok(md) = std::fs::symlink_metadata(dir) else {
            return Visit::Kept;
        };
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Visit::Kept;
        };
        let entries: Vec<_> = entries.collect();
        let names: Vec<OsString> = entries.iter().flatten().map(|e| e.file_name()).collect();
        // Something here says that a program needs this folder as it is, with all it holds. In the
        // home folder a stray `package.json` or `.vscode` says nothing about the rest.
        let is_home = self.options.vars.get("home").is_some_and(|h| h == dir);
        if !is_home && is_marked(&names) {
            return Visit::Kept;
        }
        let mut kept = false;
        let mut subfolders: Vec<PathBuf> = Vec::new();
        for entry in entries {
            // An entry that cannot be read could be anything.
            let Ok(entry) = entry else {
                kept = true;
                continue;
            };
            let (name, path) = (entry.file_name(), entry.path());
            let Ok(md) = std::fs::symlink_metadata(&path) else {
                kept = true;
                continue;
            };
            if md.is_dir() {
                if self.may_enter(&path, &name, &md, depth) {
                    subfolders.push(path);
                } else {
                    kept = true;
                }
                continue;
            }
            kept |= !is_junk(&name, &md);
        }

        let look = |sub: &PathBuf| self.visit(sub, depth + 1);
        let visits: Vec<Visit> = if depth < PARALLEL_DEPTH {
            subfolders.par_iter().map(look).collect()
        } else {
            subfolders.iter().map(look).collect()
        };
        kept |= visits.iter().any(|v| matches!(v, Visit::Kept));
        let inside: Vec<EmptyFolder> = visits
            .into_iter()
            .filter_map(|v| match v {
                Visit::Empty(folder) => Some(folder),
                Visit::Kept => None,
            })
            .collect();
        let modified = platform::meta_info(&md).mtime;
        if !kept && depth > 0 && self.may_offer(dir, modified) {
            return Visit::Empty(EmptyFolder {
                path: dir.to_path_buf(),
                folders: inside.iter().map(|f| f.folders + 1).sum(),
                modified: inside
                    .iter()
                    .map(|f| f.modified)
                    .max()
                    .max(Some(modified))
                    .flatten(),
            });
        }
        self.found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(inside);
        Visit::Kept
    }

    /// Whether a folder is searched at all.
    fn may_enter(&self, path: &Path, name: &OsStr, md: &Metadata, depth: usize) -> bool {
        !(self.prune.contains(path)
            || is_kept_name(name)
            || is_installed_app(path)
            || is_hidden(md)
            || platform::is_cloud_only(md)
            || platform::meta_info(md).dev != self.device
            || depth >= MAX_DEPTH)
    }

    /// Path below the home folder, when it is there.
    fn below_home<'p>(&self, path: &'p Path) -> Option<&'p Path> {
        path.strip_prefix(self.options.vars.get("home")?).ok()
    }

    fn may_offer(&self, dir: &Path, modified: Option<i64>) -> bool {
        // An unknown date, or one in the future, is as good as today.
        let settled = modified.is_some_and(|t| t < self.options.now - RECENT_SECS);
        let user_folder = self.below_home(dir).is_some_and(|rest| {
            let mut parts = rest.components();
            matches!(
                (parts.next(), parts.next()),
                (Some(Component::Normal(name)), None)
                    if USER_FOLDERS.iter().any(|f| name.eq_ignore_ascii_case(f))
            )
        });
        settled && !user_folder && self.options.guard.precheck(dir, Origin::User).is_ok()
    }
}

/// Whether a folder that was found empty still holds nothing but empty folders.
pub(crate) fn is_still_empty(dir: &Path) -> bool {
    fn holds_nothing(dir: &Path, depth: usize) -> bool {
        let folder = std::fs::symlink_metadata(dir).is_ok_and(|md| md.is_dir());
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        let Ok(entries) = entries.collect::<std::io::Result<Vec<_>>>() else {
            return false;
        };
        let names: Vec<OsString> = entries.iter().map(|e| e.file_name()).collect();
        folder
            && depth <= MAX_DEPTH
            && !is_marked(&names)
            && entries.iter().zip(&names).all(|(entry, name)| {
                let path = entry.path();
                std::fs::symlink_metadata(&path).is_ok_and(|md| {
                    is_junk(name, &md)
                        || (md.is_dir() && !is_kept_name(name) && holds_nothing(&path, depth + 1))
                })
            })
    }
    holds_nothing(dir, 0)
}

/// Whether Windows hides a folder. Elsewhere hidden folders are told by their name.
#[cfg(windows)]
fn is_hidden(md: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
    md.file_attributes() & HIDDEN_OR_SYSTEM != 0
}

#[cfg(not(windows))]
fn is_hidden(_md: &Metadata) -> bool {
    false
}

/// A file that does not make a folder worth keeping. A link with such a name is not one.
fn is_junk(name: &OsStr, md: &Metadata) -> bool {
    md.is_file()
        && !platform::is_cloud_only(md)
        && JUNK.iter().any(|j| name.eq_ignore_ascii_case(j))
}

/// `unins000.exe`, `Uninstall.exe`: the mark of an installed Windows program.
fn is_uninstaller(name: &OsStr) -> bool {
    let name = name.to_string_lossy().to_ascii_lowercase();
    name.starts_with("unins") && name.ends_with(".exe")
}
