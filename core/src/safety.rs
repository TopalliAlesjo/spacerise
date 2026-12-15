//! The safety guard: decides whether a path may be cleaned at all.
//!
//! Every deletion goes through [`SafetyGuard::approve`], which returns an [`Approved`]
//! path. `Approved` can only be created here, and the cleaner only accepts `Approved`
//! paths, so the type system makes it impossible to delete something the guard has not
//! checked. The guard runs again right before each deletion.
//!
//! A path is refused when it:
//! - is relative, contains `..`, or no longer exists;
//! - is (or is inside, or contains) a system folder: `/System`, `/usr`, `/etc`, `C:\Windows`,
//!   `Program Files`, ...;
//! - belongs to another user (other home folders, or files owned by someone else);
//! - is (or contains) credentials: keychains, `~/.ssh`, `~/.gnupg`, cloud CLI tokens, ...;
//! - is a key folder itself (home, Desktop, Documents, Downloads, ...);
//! - is app data (`~/Library`, `AppData`, `~/.config`, ...) and was not offered by a rule;
//! - is inside a git work tree and not ignored by `.gitignore`, or is a `.git` folder,
//!   or (for folders picked by hand) contains a git repository;
//! - is a mount point, or a cloud-only placeholder;
//! - changed since it was analysed (different kind, size or modification time).

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::Serialize;

use crate::scan::{Fingerprint, NodeKind, fingerprint};

/// Who proposed a path for cleaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    /// A cleaning rule (caches, build folders, ...). May touch app-data folders the rule targets.
    Rule,
    /// The user picked it (large files, old files, duplicates, the space map).
    User,
}

/// Why a path was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Refusal {
    /// Not an absolute, normalised path.
    InvalidPath,
    /// The path does not exist (any more).
    Missing,
    /// A system folder, credentials, or something else on the protected list.
    Protected {
        /// What is protected.
        what: String,
    },
    /// A key folder such as the home folder or Desktop (its contents may be cleaned).
    KeyFolder,
    /// Belongs to another user.
    OtherUser,
    /// App data that only a rule may clean.
    AppData,
    /// Outside the home and temporary folders (rules only clean there).
    OutsideHome,
    /// Inside a git work tree and not ignored, or contains a repository.
    Git {
        /// Details.
        detail: String,
    },
    /// The root of another file system.
    MountPoint,
    /// Only a cloud placeholder: deleting it would delete the file in the cloud.
    CloudOnly,
    /// Changed since it was analysed.
    Changed,
    /// The user protected this folder (or one inside it) in Settings.
    UserProtected {
        /// The protected folder.
        folder: PathBuf,
    },
}

impl Refusal {
    /// Whether the user can override this refusal with "Force". Soft protections guard
    /// against likely mistakes (work in a git repository, app data, a file that changed, a
    /// cloud-only file). Hard ones (system folders, other users, key folders, credentials,
    /// folders the user protected, other disks) can never be overridden.
    pub fn overridable(&self) -> bool {
        matches!(
            self,
            Refusal::Git { .. }
                | Refusal::AppData
                | Refusal::OutsideHome
                | Refusal::CloudOnly
                | Refusal::Changed
        )
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::InvalidPath => write!(f, "not an absolute path"),
            Refusal::Missing => write!(f, "no longer exists"),
            Refusal::Protected { what } => write!(f, "protected: {what}"),
            Refusal::KeyFolder => write!(f, "key folder (only its contents can be cleaned)"),
            Refusal::OtherUser => write!(f, "belongs to another user"),
            Refusal::AppData => write!(f, "app data folder (only cleaned by rules)"),
            Refusal::OutsideHome => write!(f, "outside your home and temporary folders"),
            Refusal::Git { detail } => write!(f, "git: {detail}"),
            Refusal::MountPoint => write!(f, "root of another disk"),
            Refusal::CloudOnly => write!(f, "cloud-only file (delete it in the cloud app)"),
            Refusal::Changed => write!(f, "changed since the analysis"),
            Refusal::UserProtected { folder } => {
                write!(f, "you protected {} in Settings", folder.display())
            }
        }
    }
}

/// A path the guard approved. Only [`SafetyGuard::approve`] can create one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approved {
    path: PathBuf,
    fingerprint: Fingerprint,
    origin: Origin,
    forced: bool,
}

impl Approved {
    /// The approved path.
    pub fn path(&self) -> &Path {
        &self.path
    }
    /// What the path looked like when approved.
    pub fn fingerprint(&self) -> Fingerprint {
        self.fingerprint
    }
    /// Who proposed it.
    pub fn origin(&self) -> Origin {
        self.origin
    }
    /// Whether soft protections were overridden ("Force").
    pub fn forced(&self) -> bool {
        self.forced
    }
}

/// Folders and files that make up the protected list. Built per user and OS.
#[derive(Debug, Clone, Default)]
pub struct GuardConfig {
    /// The user's home folder.
    pub home: PathBuf,
    /// Extra folders rules may clean outside the home folder (the temp folder).
    pub rule_roots: Vec<PathBuf>,
    /// System folders: never touched, nor anything inside them.
    pub system: Vec<PathBuf>,
    /// Folders that may never be deleted as a whole (their contents may be).
    pub key_folders: Vec<PathBuf>,
    /// Credentials and other always-protected paths.
    pub secrets: Vec<PathBuf>,
    /// App data: only rules may clean inside.
    pub app_data: Vec<PathBuf>,
    /// Folders the user protected in Settings: never cleaned, nor anything inside them.
    pub user_protected: Vec<PathBuf>,
}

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

impl GuardConfig {
    /// The protected list for the current user and OS, including the folders the user
    /// protected in Settings. A damaged settings file is an error: guessing could expose
    /// a folder the user asked to keep.
    pub fn detect() -> crate::Result<GuardConfig> {
        let base = directories::BaseDirs::new().ok_or(crate::Error::NoHome)?;
        let home = base.home_dir().to_path_buf();
        let mut config = GuardConfig {
            home: home.clone(),
            rule_roots: vec![std::env::temp_dir()],
            ..GuardConfig::default()
        };
        let h = |p: &str| home.join(p);

        if cfg!(windows) {
            let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
            let drive = env("SystemDrive").map_or_else(
                || PathBuf::from(r"C:\"),
                |d| {
                    let mut p = d.into_os_string();
                    p.push("\\");
                    PathBuf::from(p)
                },
            );
            config.system.extend(
                [
                    env("SystemRoot"),
                    env("ProgramFiles"),
                    env("ProgramFiles(x86)"),
                    env("ProgramW6432"),
                    env("ProgramData"),
                    Some(drive.join("System Volume Information")),
                    Some(drive.join("$Recycle.Bin")),
                    Some(drive.join("Recovery")),
                    Some(drive.join("Boot")),
                    Some(drive.join("PerfLogs")),
                ]
                .into_iter()
                .flatten(),
            );
            config.key_folders.push(drive.clone());
            config.key_folders.push(drive.join("Users"));
            config.secrets.extend(
                [
                    "AppData/Roaming/Microsoft/Credentials",
                    "AppData/Local/Microsoft/Credentials",
                    "AppData/Roaming/Microsoft/Protect",
                    "AppData/Roaming/Microsoft/Crypto",
                    "AppData/Local/Microsoft/Vault",
                    "AppData/Roaming/Microsoft/SystemCertificates",
                    "OneDrive",
                ]
                .map(h),
            );
            config.app_data.extend(["AppData"].map(h));
        } else {
            config.system.extend(
                [
                    "/System",
                    "/Library",
                    "/Applications",
                    "/bin",
                    "/sbin",
                    "/usr",
                    "/etc",
                    "/var",
                    "/private",
                    "/opt",
                    "/dev",
                    "/proc",
                    "/sys",
                    "/boot",
                    "/root",
                    "/lib",
                    "/lib32",
                    "/lib64",
                    "/libx32",
                    "/snap",
                    "/srv",
                    "/cores",
                    "/run",
                    "/nix",
                    "/gnu",
                ]
                .map(PathBuf::from),
            );
            config.key_folders.extend(
                ["/", "/Users", "/home", "/Volumes", "/mnt", "/media", "/tmp"].map(PathBuf::from),
            );
            config.secrets.extend(
                [
                    ".ssh",
                    ".gnupg",
                    ".aws",
                    ".azure",
                    ".kube",
                    ".docker",
                    ".password-store",
                    ".netrc",
                    ".git-credentials",
                    ".npmrc",
                    ".pypirc",
                    ".cargo/credentials",
                    ".cargo/credentials.toml",
                    ".config/gcloud",
                    ".config/gh",
                    ".config/op",
                    ".local/share/keyrings",
                    "Library/Keychains",
                    "Library/Mobile Documents",
                    "Library/CloudStorage",
                    "Library/Mail",
                    "Library/Messages",
                    "Library/Application Support/com.apple.TCC",
                    "Library/Application Support/AddressBook",
                    "Library/Application Support/MobileSync",
                ]
                .map(h),
            );
            // App data: browser and mail profiles, Snap and Flatpak app folders included.
            config.app_data.extend(
                [
                    "Library",
                    ".config",
                    ".local/share",
                    ".local/state",
                    ".mozilla",
                    ".thunderbird",
                    ".var/app",
                    "snap",
                ]
                .map(h),
            );
        }

        config.key_folders.push(home.clone());
        if let Some(user) = directories::UserDirs::new() {
            let dirs = [
                user.desktop_dir(),
                user.document_dir(),
                user.download_dir(),
                user.picture_dir(),
                user.audio_dir(),
                user.video_dir(),
                user.public_dir(),
            ];
            config
                .key_folders
                .extend(dirs.into_iter().flatten().map(Path::to_path_buf));
        }
        // Spacerise's own clean log and settings.
        config.secrets.extend(
            [crate::paths::data_dir(), crate::paths::config_dir()]
                .into_iter()
                .flatten(),
        );
        config.user_protected = crate::settings::Settings::load()?.protected;
        Ok(config)
    }
}

/// Checks paths against the protected list.
#[derive(Debug)]
pub struct SafetyGuard {
    config: GuardConfig,
    /// Canonical forms of the configured paths (e.g. `/var` → `/private/var` on macOS).
    canon: GuardConfig,
    #[cfg(unix)]
    home_owner: Option<u32>,
    gitignores: Mutex<HashMap<PathBuf, Arc<Gitignore>>>,
}

fn canonical_or_same(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn canonical_all(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths.iter().map(|p| canonical_or_same(p)).collect()
}

/// macOS and Windows file systems ignore letter case by default, so `~/.SSH` *is* `~/.ssh`.
const CASE_INSENSITIVE: bool = cfg!(any(target_os = "macos", windows));

/// Compares two path components the way the file system does.
fn same_component(a: &std::ffi::OsStr, b: &std::ffi::OsStr) -> bool {
    if CASE_INSENSITIVE {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// Whether `path` is `base` or inside it (ignoring case where the file system does).
fn within(path: &Path, base: &Path) -> bool {
    let mut path = path.components();
    for b in base.components() {
        match path.next() {
            Some(p) if same_component(p.as_os_str(), b.as_os_str()) => {}
            _ => return false,
        }
    }
    true
}

/// Whether two paths name the same location (ignoring case where the file system does).
fn same_path(a: &Path, b: &Path) -> bool {
    within(a, b) && within(b, a)
}

/// On macOS a whole-disk scan sees user data as `/System/Volumes/Data/Users/...`, which is
/// the same file as `/Users/...` through a firmlink. Returns the usual form when both names
/// point to the same file, so the protected list applies normally.
#[cfg(target_os = "macos")]
fn data_volume_alias(path: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let rest = path.strip_prefix("/System/Volumes/Data").ok()?;
    if rest.as_os_str().is_empty() {
        return None;
    }
    let alias = Path::new("/").join(rest);
    let a = std::fs::symlink_metadata(path).ok()?;
    let b = std::fs::symlink_metadata(&alias).ok()?;
    (a.dev() == b.dev() && a.ino() == b.ino()).then_some(alias)
}

#[cfg(not(target_os = "macos"))]
fn data_volume_alias(_path: &Path) -> Option<PathBuf> {
    None
}

/// The path to run the checks on: symlinks in parent folders resolved, the real letter case
/// of every existing component, and the usual name for macOS data-volume paths. A symlink
/// item itself is not followed: it is removed as a link and its target is never touched.
fn resolve_for_checks(path: &Path, is_symlink: bool) -> Option<PathBuf> {
    let file_name = path.file_name()?;
    let parent = path.parent()?;
    let real = if is_symlink {
        canonical_or_same(parent).join(file_name)
    } else {
        path.canonicalize()
            .unwrap_or_else(|_| canonical_or_same(parent).join(file_name))
    };
    Some(data_volume_alias(&real).unwrap_or(real))
}

impl SafetyGuard {
    /// A guard for the current user.
    pub fn for_current_user() -> crate::Result<SafetyGuard> {
        GuardConfig::detect().map(SafetyGuard::new)
    }

    /// A guard with an explicit configuration (used by tests).
    pub fn new(config: GuardConfig) -> SafetyGuard {
        let canon = GuardConfig {
            home: canonical_or_same(&config.home),
            rule_roots: canonical_all(&config.rule_roots),
            system: canonical_all(&config.system),
            key_folders: canonical_all(&config.key_folders),
            secrets: canonical_all(&config.secrets),
            app_data: canonical_all(&config.app_data),
            user_protected: canonical_all(&config.user_protected),
        };
        #[cfg(unix)]
        let home_owner = {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(&config.home).ok().map(|m| m.uid())
        };
        SafetyGuard {
            config,
            canon,
            #[cfg(unix)]
            home_owner,
            gitignores: Mutex::new(HashMap::new()),
        }
    }

    /// The configuration this guard checks against.
    pub fn config(&self) -> &GuardConfig {
        &self.config
    }

    /// Approves `path` for cleaning, or says why not. When `expected` is given, the path
    /// must still look the same (kind, length, modification time).
    pub fn approve(
        &self,
        path: &Path,
        expected: Option<&Fingerprint>,
        origin: Origin,
    ) -> Result<Approved, Refusal> {
        self.approve_with(path, expected, origin, false)
    }

    /// Checks an approved path again right before it is cleaned. Forced items keep their
    /// other soft overrides, but must not have changed since they were forced: "Force"
    /// accepts what the user saw then, not whatever is there later.
    pub fn recheck(&self, approved: &Approved) -> Result<Approved, Refusal> {
        let fresh = self.approve_with(
            approved.path(),
            Some(&approved.fingerprint()),
            approved.origin(),
            approved.forced(),
        )?;
        if approved.forced() && !same_fingerprint(&approved.fingerprint(), &fresh.fingerprint()) {
            return Err(Refusal::Changed);
        }
        Ok(fresh)
    }

    /// Like [`SafetyGuard::approve`], but with `force` the soft protections are skipped
    /// (see [`Refusal::overridable`]). Hard protections always apply.
    pub fn approve_with(
        &self,
        path: &Path,
        expected: Option<&Fingerprint>,
        origin: Origin,
        force: bool,
    ) -> Result<Approved, Refusal> {
        // A soft refusal is ignored when forcing; a hard one always stops here.
        let soft = |result: Result<(), Refusal>| match result {
            Err(refusal) if force && refusal.overridable() => Ok(()),
            other => other,
        };
        if !path.is_absolute()
            || path
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        {
            return Err(Refusal::InvalidPath);
        }
        let md = std::fs::symlink_metadata(path).map_err(|_| Refusal::Missing)?;
        let real =
            resolve_for_checks(path, md.file_type().is_symlink()).ok_or(Refusal::InvalidPath)?;
        let given = data_volume_alias(path).unwrap_or_else(|| path.to_path_buf());

        // The path as given is compared with the list as configured, and the resolved
        // path with the resolved list (`/var` vs `/private/var` on macOS, for example).
        self.check_lists(&given, &self.config)?;
        self.check_lists(&real, &self.canon)?;
        soft(self.check_scope(&given, &self.config, origin))?;
        soft(self.check_scope(&real, &self.canon, origin))?;
        self.check_owner(&md)?;
        if md.is_dir() && self.is_mount_point(&real, &md) {
            return Err(Refusal::MountPoint);
        }
        if crate::scan::platform::is_cloud_only(&md) {
            soft(Err(Refusal::CloudOnly))?;
        }
        soft(self.check_git(&real, md.is_dir(), origin))?;

        let now = fingerprint(path).map_err(|_| Refusal::Missing)?;
        if let Some(expected) = expected
            && !same_fingerprint(expected, &now)
        {
            soft(Err(Refusal::Changed))?;
        }
        Ok(Approved {
            path: path.to_path_buf(),
            fingerprint: now,
            origin,
            forced: force,
        })
    }

    /// Hard protections: never overridden.
    fn check_lists(&self, path: &Path, config: &GuardConfig) -> Result<(), Refusal> {
        {
            for key in &config.key_folders {
                if same_path(path, key) {
                    return Err(Refusal::KeyFolder);
                }
                // A folder that contains the home folder or Desktop is never deleted.
                if within(key, path) {
                    return Err(Refusal::KeyFolder);
                }
            }
            for folder in &config.user_protected {
                if within(path, folder) || within(folder, path) {
                    return Err(Refusal::UserProtected {
                        folder: folder.clone(),
                    });
                }
            }
            for secret in &config.secrets {
                if within(path, secret) || within(secret, path) {
                    return Err(Refusal::Protected {
                        what: format!("credentials or personal data ({})", secret.display()),
                    });
                }
            }
            let in_rule_root = config.rule_roots.iter().any(|r| within(path, r));
            if !in_rule_root {
                for system in &config.system {
                    if within(path, system) || within(system, path) {
                        return Err(Refusal::Protected {
                            what: format!("system folder ({})", system.display()),
                        });
                    }
                }
            }
            // Other users' home folders.
            if let Some(users) = config.home.parent()
                && within(path, users)
                && !within(path, &config.home)
                && !in_rule_root
            {
                return Err(Refusal::OtherUser);
            }
        }
        for component in path.components() {
            if let Component::Normal(name) = component {
                let name = name.to_string_lossy().to_ascii_lowercase();
                if let Some(suffix) = PROTECTED_SUFFIXES.iter().find(|s| name.ends_with(*s)) {
                    return Err(Refusal::Protected {
                        what: format!("{suffix} library"),
                    });
                }
                if name == "keychains" {
                    return Err(Refusal::Protected {
                        what: "keychains".into(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Soft protections on where an item lives: app data is only cleaned by rules, and rules
    /// only clean inside the home and temporary folders.
    fn check_scope(
        &self,
        path: &Path,
        config: &GuardConfig,
        origin: Origin,
    ) -> Result<(), Refusal> {
        let in_rule_root = config.rule_roots.iter().any(|r| within(path, r));
        // On Windows the temp folder lives inside AppData; temp files are not app data.
        if origin == Origin::User
            && !in_rule_root
            && config.app_data.iter().any(|a| within(path, a))
        {
            return Err(Refusal::AppData);
        }
        if origin == Origin::Rule && !within(path, &config.home) && !in_rule_root {
            return Err(Refusal::OutsideHome);
        }
        Ok(())
    }

    #[cfg(unix)]
    fn check_owner(&self, md: &std::fs::Metadata) -> Result<(), Refusal> {
        use std::os::unix::fs::MetadataExt;
        match self.home_owner {
            Some(uid) if md.uid() != uid => Err(Refusal::OtherUser),
            _ => Ok(()),
        }
    }

    #[cfg(not(unix))]
    fn check_owner(&self, _md: &std::fs::Metadata) -> Result<(), Refusal> {
        Ok(())
    }

    #[cfg(unix)]
    fn is_mount_point(&self, real: &Path, md: &std::fs::Metadata) -> bool {
        use std::os::unix::fs::MetadataExt;
        real.parent()
            .and_then(|p| std::fs::metadata(p).ok())
            .is_some_and(|parent| parent.dev() != md.dev())
    }

    #[cfg(not(unix))]
    fn is_mount_point(&self, real: &Path, _md: &std::fs::Metadata) -> bool {
        real.parent().is_none()
    }

    /// Git rules: never `.git` itself, never tracked or un-ignored files, never a folder
    /// that contains a repository (checked for folders the user picked by hand).
    fn check_git(&self, real: &Path, is_dir: bool, origin: Origin) -> Result<(), Refusal> {
        if real
            .components()
            .any(|c| matches!(c, Component::Normal(n) if same_component(n, std::ffi::OsStr::new(".git"))))
        {
            return Err(Refusal::Git {
                detail: "repository metadata (.git)".into(),
            });
        }
        if let Some(repo) = find_repo_root(real) {
            if same_path(real, &repo) {
                return Err(Refusal::Git {
                    detail: "this is a git repository".into(),
                });
            }
            if !self.is_git_ignored(&repo, real, is_dir) {
                return Err(Refusal::Git {
                    detail: format!("not ignored by .gitignore in {}", repo.display()),
                });
            }
        } else if is_dir && origin == Origin::User && contains_repo(real) {
            return Err(Refusal::Git {
                detail: "contains a git repository".into(),
            });
        }
        Ok(())
    }

    fn gitignore(&self, dir: &Path, repo: &Path) -> Arc<Gitignore> {
        let mut cache = self
            .gitignores
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(gi) = cache.get(dir) {
            return Arc::clone(gi);
        }
        let mut builder = GitignoreBuilder::new(dir);
        let _ = builder.add(dir.join(".gitignore"));
        if dir == repo {
            let _ = builder.add(repo.join(".git/info/exclude"));
        }
        let gi = Arc::new(builder.build().unwrap_or_else(|_| Gitignore::empty()));
        cache.insert(dir.to_path_buf(), Arc::clone(&gi));
        gi
    }

    /// Applies `.gitignore` files from the repository root down to the path's folder;
    /// deeper files override shallower ones, like git.
    fn is_git_ignored(&self, repo: &Path, path: &Path, is_dir: bool) -> bool {
        let Ok(relative_parent) = path.parent().unwrap_or(repo).strip_prefix(repo) else {
            return false;
        };
        let mut dirs = vec![repo.to_path_buf()];
        let mut current = repo.to_path_buf();
        for component in relative_parent.components() {
            current.push(component);
            dirs.push(current.clone());
        }
        let mut ignored = false;
        for dir in dirs {
            let gi = self.gitignore(&dir, repo);
            let m = gi.matched_path_or_any_parents(path, is_dir);
            if m.is_ignore() {
                ignored = true;
            } else if m.is_whitelist() {
                ignored = false;
            }
        }
        ignored
    }
}

fn same_fingerprint(expected: &Fingerprint, now: &Fingerprint) -> bool {
    if expected.kind != now.kind {
        return false;
    }
    if expected.kind == NodeKind::Dir {
        // A folder's own mtime changes when entries are added or removed directly inside.
        expected.mtime == now.mtime
    } else {
        expected.len == now.len && expected.mtime == now.mtime
    }
}

/// Nearest ancestor (or the path itself) that holds a `.git` entry.
fn find_repo_root(path: &Path) -> Option<PathBuf> {
    let mut current = Some(path);
    while let Some(dir) = current {
        if std::fs::symlink_metadata(dir.join(".git")).is_ok() {
            return Some(dir.to_path_buf());
        }
        current = dir.parent();
    }
    None
}

/// Whether a folder contains a git repository anywhere below it (stops at the first one).
fn contains_repo(dir: &Path) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    let found = AtomicBool::new(false);
    let mut builder = ignore::WalkBuilder::new(dir);
    builder
        .standard_filters(false)
        .hidden(false)
        .follow_links(false)
        .same_file_system(true);
    builder.build_parallel().run(|| {
        Box::new(|entry| {
            if found.load(Ordering::Relaxed) {
                return ignore::WalkState::Quit;
            }
            match entry {
                Ok(e) if e.file_name() == ".git" => {
                    found.store(true, Ordering::Relaxed);
                    ignore::WalkState::Quit
                }
                Ok(e) if e.file_name() == "node_modules" => ignore::WalkState::Skip,
                _ => ignore::WalkState::Continue,
            }
        })
    });
    found.load(Ordering::Relaxed)
}
