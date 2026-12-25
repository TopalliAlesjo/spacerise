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
//! - is, or contains at any depth, a DLL, driver or similar file (`dll`, `ocx`, `sys`, `drv`,
//!   `cpl`): the user has to verify those by hand;
//! - is inside a git work tree and not ignored by `.gitignore`, or is a `.git` folder,
//!   or (for folders picked by hand) contains a git repository;
//! - is or contains a mount point, a cloud-only placeholder, a personal library or keychain,
//!   or a folder that cannot be read;
//! - changed since it was analysed (different kind, size or modification time).

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::Serialize;

use crate::apps::{AppFolders, Part, Scope, is_app_location, reasons, refusal};
use crate::inspect::{Contents, Verify, inspect, is_volume_link, protected_name};
use crate::scan::{CancelToken, Fingerprint, Measure, NodeKind};

/// Who proposed a path for cleaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    /// A cleaning rule (caches, build folders, ...). May touch app-data folders the rule targets.
    Rule,
    /// The user picked it (large files, old files, duplicates, the space map).
    User,
    /// An app the user chose to uninstall, or its data. Only accepted together with the
    /// [`Scope`] the engine worked out for that app; there is no "Force".
    Uninstall,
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
    /// A DLL, driver or similar file, or a folder that contains some: the user must verify
    /// them by hand. Never overridable.
    NeedsVerification {
        /// How many there are.
        count: u64,
        /// Up to three of their paths.
        #[serde(serialize_with = "crate::path_serde::serialize")]
        examples: Vec<PathBuf>,
    },
    /// The root of another file system.
    MountPoint,
    /// Another file system is mounted somewhere inside.
    ContainsMount {
        /// Where.
        folder: String,
    },
    /// A folder inside cannot be read, so what it holds cannot be checked.
    Unreadable {
        /// The folder.
        folder: String,
    },
    /// Only a cloud placeholder: deleting it would delete the file in the cloud.
    CloudOnly,
    /// Changed since it was analysed.
    Changed,
    /// What a search found is no longer true: the last copy of a file, a folder that is not
    /// empty any more. Never overridable: only another search can tell.
    Search {
        /// Why.
        reason: &'static str,
    },
    /// The user protected this folder (or one inside it) in Settings.
    UserProtected {
        /// The protected folder.
        #[serde(serialize_with = "crate::path_serde::serialize")]
        folder: PathBuf,
    },
    /// An app that cannot be uninstalled, or something that is not part of it.
    App {
        /// Why (one of [`crate::apps::reasons`]).
        reason: String,
    },
}

impl Refusal {
    /// Whether the user can override this refusal with "Force". Soft protections guard
    /// against likely mistakes (work in a git repository, app data, a file that changed, a
    /// cloud-only file). Hard ones (system folders, other users, key folders, credentials,
    /// DLLs and drivers, unreadable folders, folders the user protected, other disks, results
    /// of a search that are no longer true) can never be overridden.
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

    /// The files to verify by hand, when that is why the path was refused.
    pub fn verify(&self) -> Option<Verify> {
        match self {
            Refusal::NeedsVerification { count, examples } => Some(Verify {
                count: *count,
                examples: examples.clone(),
            }),
            _ => None,
        }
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
            Refusal::NeedsVerification { count: 1, .. } => {
                write!(f, "DLL or driver file to verify by hand")
            }
            Refusal::NeedsVerification { count, .. } => {
                write!(f, "{count} DLL or driver files to verify by hand")
            }
            Refusal::MountPoint => write!(f, "root of another disk"),
            Refusal::ContainsMount { folder } => {
                write!(f, "another disk is mounted inside: {folder}")
            }
            Refusal::Unreadable { folder } => {
                write!(f, "cannot be read, so it cannot be checked: {folder}")
            }
            Refusal::CloudOnly => write!(f, "cloud-only file (delete it in the cloud app)"),
            Refusal::Changed => write!(f, "changed since the analysis"),
            Refusal::Search { reason } => f.write_str(reason),
            Refusal::UserProtected { folder } => {
                write!(f, "you protected {} in Settings", folder.display())
            }
            Refusal::App { reason } => write!(f, "{reason}"),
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
    measure: Measure,
    /// The app being uninstalled, for [`Origin::Uninstall`].
    scope: Option<Arc<Scope>>,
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
    /// Size, file count and dates when approved.
    pub fn measure(&self) -> Measure {
        self.measure
    }
    /// The app being uninstalled, when this is part of one.
    pub(crate) fn scope(&self) -> Option<&Arc<Scope>> {
        self.scope.as_ref()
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
    /// Folders that make up the trash, checked before it is emptied (see
    /// [`crate::providers::trash_bin`]).
    pub trash: Vec<PathBuf>,
    /// Where the apps that can be uninstalled are.
    pub apps: AppFolders,
}

/// Credentials of command-line tools, relative to the home folder. The same on every OS.
const CREDENTIALS: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".azure",
    ".kube",
    ".docker",
    ".password-store",
    ".netrc",
    "_netrc",
    ".git-credentials",
    ".npmrc",
    ".pypirc",
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".config/gcloud",
    ".config/gh",
    ".config/op",
];

/// Shared temporary folders: key folders that may still be a rule root.
const SHARED_TEMP: &[&str] = &["/tmp", "/private/tmp", "/var/tmp", "/private/var/tmp"];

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
            trash: crate::providers::trash_bin::locations(),
            apps: AppFolders::detect(&home),
            ..GuardConfig::default()
        };
        let h = |p: &str| home.join(p);
        config.secrets.extend(CREDENTIALS.iter().map(|p| h(p)));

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
                    "AppData/Roaming/gnupg",
                    "AppData/Roaming/gcloud",
                    "AppData/Roaming/GitHub CLI",
                    // iPhone and iPad backups: often the only copy.
                    "Apple/MobileSync",
                    "AppData/Roaming/Apple Computer/MobileSync",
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

/// Like `canonicalize`, but what does not exist (yet) keeps its name below the deepest
/// folder that does.
pub(crate) fn canonical_deep(path: &Path) -> PathBuf {
    path.ancestors()
        .find_map(|above| Some((above, above.canonicalize().ok()?)))
        .and_then(|(above, real)| {
            let rest = path.strip_prefix(above).ok()?;
            Some(if rest.as_os_str().is_empty() {
                real
            } else {
                real.join(rest)
            })
        })
        .unwrap_or_else(|| path.to_path_buf())
}

/// Every location a protected folder may mean: as typed, with links followed, and by its
/// usual name on macOS. Only ever adds to what is protected.
fn protected_locations(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    let mut add = |path: PathBuf| {
        if !all.contains(&path) {
            all.push(path);
        }
    };
    for path in paths {
        for reading in crate::settings::readings(path) {
            let real = canonical_deep(&reading);
            for form in [reading, real] {
                if cfg!(target_os = "macos")
                    && let Ok(rest) = form.strip_prefix("/System/Volumes/Data")
                    && !rest.as_os_str().is_empty()
                {
                    add(Path::new("/").join(rest));
                }
                add(form);
            }
        }
    }
    all
}

/// macOS paths that name files in another way (`/.vol/<disk>/<file>`, `/.nofollow/...`,
/// `/.resolve/<n>/...`): nothing on the protected list would match them.
fn is_magic_path(path: &Path) -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let data = Path::new("/System/Volumes/Data");
    [Path::new("/"), data].iter().any(|top| {
        within(path, top)
            && path
                .components()
                .nth(top.components().count())
                .is_some_and(|c| {
                    [".vol", ".nofollow", ".resolve"]
                        .iter()
                        .any(|m| same_component(c.as_os_str(), m.as_ref()))
                })
    })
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
pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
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

/// [`data_volume_alias`] for a path that may not exist: decided by the folders above it that do.
fn usual_name(path: &Path) -> PathBuf {
    path.ancestors()
        .find_map(|above| {
            let usual = data_volume_alias(above)?;
            Some(usual.join(path.strip_prefix(above).ok()?))
        })
        .unwrap_or_else(|| path.to_path_buf())
}

/// Files and folders the system or a shell runs by itself, relative to the home folder.
/// Nothing is ever put back there: a damaged or forged clean log could plant a program.
const RUNS_BY_ITSELF: &[&str] = &[
    "Library/LaunchAgents",
    "Library/Application Scripts",
    ".config/autostart",
    ".config/systemd",
    ".local/share/systemd",
    ".config/fish",
    "AppData/Roaming/Microsoft/Windows/Start Menu",
    ".zshrc",
    ".zshenv",
    ".zprofile",
    ".zlogin",
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".profile",
    ".gitconfig",
];

/// The path to run the checks on: symlinks in parent folders resolved, the real letter case
/// of every existing component, and the usual name for macOS data-volume paths. A symlink
/// item itself is not followed: it is removed as a link and its target is never touched.
fn resolve_for_checks(path: &Path, is_symlink: bool) -> Option<PathBuf> {
    let file_name = path.file_name()?;
    let parent = path.parent()?;
    let real = if is_symlink {
        parent.canonicalize().map(|p| p.join(file_name))
    } else {
        path.canonicalize()
    };
    // An existing path without a real name cannot be checked. Some Windows drives cannot
    // give one: the name as written is all there is.
    let real = match real {
        Ok(real) => real,
        Err(_) if cfg!(windows) => canonical_or_same(parent).join(file_name),
        Err(_) => return None,
    };
    Some(data_volume_alias(&real).unwrap_or(real))
}

/// Whether a temporary folder may count as a place rules clean. A temp folder set to a drive,
/// to a key folder or to something above one would open far more than temporary files.
fn usable_rule_root(root: &Path, config: &GuardConfig) -> bool {
    let shared = cfg!(unix) && SHARED_TEMP.iter().any(|t| same_path(root, Path::new(t)));
    let holds = |list: &[PathBuf]| list.iter().any(|p| within(p, root));
    root.is_absolute()
        && root.parent().is_some()
        && !within(&config.home, root)
        && !config
            .key_folders
            .iter()
            .any(|k| within(k, root) && !(shared && same_path(k, root)))
        && !holds(&config.system)
        && !holds(&config.app_data)
}

/// Drops trailing separators and `.` components. `link/` names the target of a link, and
/// `link` the link itself: only the second form is ever checked and cleaned.
pub(crate) fn normalise(path: &Path) -> PathBuf {
    path.components().collect()
}

/// Contents that can never be cleaned, whoever asks.
fn hard_refusal(contents: &Contents) -> Option<Refusal> {
    if contents.verify.count > 0 {
        return Some(Refusal::NeedsVerification {
            count: contents.verify.count,
            examples: contents.verify.examples.clone(),
        });
    }
    if let Some(path) = &contents.protected {
        let what = path.file_name().and_then(protected_name);
        return Some(Refusal::Protected {
            what: format!("contains {} ({})", what.unwrap_or_default(), path.display()),
        });
    }
    if let Some(folder) = &contents.mount {
        return Some(Refusal::ContainsMount {
            folder: folder.display().to_string(),
        });
    }
    // Hard, because a folder nobody can list could hold any of the above.
    contents
        .unreadable
        .as_ref()
        .map(|folder| Refusal::Unreadable {
            folder: folder.display().to_string(),
        })
}

/// Contents that are likely a mistake to clean, but that "Force" accepts.
fn soft_refusal(contents: &Contents, origin: Origin) -> Option<Refusal> {
    if contents.cloud_only.is_some() {
        return Some(Refusal::CloudOnly);
    }
    (origin != Origin::Rule && contents.repo.is_some()).then(|| Refusal::Git {
        detail: "contains a git repository".into(),
    })
}

/// Checks what [`inspect`] found inside a path.
pub fn check_contents(contents: &Contents, origin: Origin) -> Result<(), Refusal> {
    match hard_refusal(contents).or_else(|| soft_refusal(contents, origin)) {
        Some(refusal) => Err(refusal),
        None => Ok(()),
    }
}

impl SafetyGuard {
    /// A guard for the current user.
    pub fn for_current_user() -> crate::Result<SafetyGuard> {
        GuardConfig::detect().map(SafetyGuard::new)
    }

    /// A guard with an explicit configuration (used by tests).
    pub fn new(mut config: GuardConfig) -> SafetyGuard {
        config.user_protected = protected_locations(&config.user_protected);
        let mut canon = GuardConfig {
            home: canonical_or_same(&config.home),
            rule_roots: canonical_all(&config.rule_roots),
            system: canonical_all(&config.system),
            key_folders: canonical_all(&config.key_folders),
            secrets: canonical_all(&config.secrets),
            app_data: canonical_all(&config.app_data),
            user_protected: config.user_protected.clone(),
            trash: config.trash.clone(),
            apps: AppFolders {
                folders: canonical_all(&config.apps.folders),
                ..config.apps.clone()
            },
        };
        // A root must be usable under both of its names.
        (config.rule_roots, canon.rule_roots) = config
            .rule_roots
            .iter()
            .zip(&canon.rule_roots)
            .filter(|(given, real)| {
                usable_rule_root(given, &config) && usable_rule_root(real, &canon)
            })
            .map(|(given, real)| (given.clone(), real.clone()))
            .unzip();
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

    /// Whether `folder` is safe to use as a temporary folder: not a drive, a key folder or
    /// anything above one.
    pub fn is_usable_temp(&self, folder: &Path) -> bool {
        usable_rule_root(folder, &self.config)
            && usable_rule_root(&canonical_or_same(folder), &self.canon)
    }

    /// Whether the trash may be emptied: not while it holds DLLs or drivers to verify.
    pub fn check_trash(&self) -> Result<(), Refusal> {
        crate::providers::trash_bin::check(&self.config.trash)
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

    /// Checks an approved path again right before it is cleaned, comparing its contents too
    /// (number of files, their size and the newest date).
    pub fn recheck(&self, approved: &Approved) -> Result<Approved, Refusal> {
        self.recheck_with(approved, true)
    }

    /// Like [`SafetyGuard::recheck`]. `compare_contents` is off for caches in use, whose
    /// files change all the time. Forced items keep their other soft overrides, but must not
    /// have changed since they were forced: "Force" accepts what the user saw then, not
    /// whatever is there later.
    pub(crate) fn recheck_with(
        &self,
        approved: &Approved,
        compare_contents: bool,
    ) -> Result<Approved, Refusal> {
        let fresh = self.approve_scoped(
            approved.path(),
            Some(&approved.fingerprint()),
            approved.origin(),
            approved.forced(),
            approved.scope(),
        )?;
        let changed = !same_fingerprint(&approved.fingerprint(), &fresh.fingerprint())
            || (compare_contents && !same_contents(&approved.measure, &fresh.measure));
        if changed {
            return Err(Refusal::Changed);
        }
        Ok(fresh)
    }

    /// Like [`SafetyGuard::approve`], but with `force` the soft protections are skipped
    /// (see [`Refusal::overridable`]). Hard protections always apply, and are reported first:
    /// a refusal is only called overridable when nothing else stands in the way.
    pub fn approve_with(
        &self,
        path: &Path,
        expected: Option<&Fingerprint>,
        origin: Origin,
        force: bool,
    ) -> Result<Approved, Refusal> {
        self.approve_scoped(path, expected, origin, force, None)
    }

    /// Approves an app, or data of it, for uninstalling. Every protection applies, soft ones
    /// included, except that the bundle may be in a system folder that holds the apps.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn approve_app(
        &self,
        path: &Path,
        expected: Option<&Fingerprint>,
        scope: &Arc<Scope>,
    ) -> Result<Approved, Refusal> {
        self.approve_scoped(path, expected, Origin::Uninstall, false, Some(scope))
    }

    fn approve_scoped(
        &self,
        path: &Path,
        expected: Option<&Fingerprint>,
        origin: Origin,
        force: bool,
        scope: Option<&Arc<Scope>>,
    ) -> Result<Approved, Refusal> {
        let force = force && origin != Origin::Uninstall;
        let path = normalise(path);
        let mut soft = self.check_location(&path, origin, scope.map(Arc::as_ref))?;
        let inspection = inspect(&path, &CancelToken::new()).map_err(|_| {
            if std::fs::symlink_metadata(&path).is_ok() {
                Refusal::Unreadable {
                    folder: path.display().to_string(),
                }
            } else {
                Refusal::Missing
            }
        })?;
        if let Some(refusal) = hard_refusal(&inspection.contents) {
            return Err(refusal);
        }
        soft = soft.or_else(|| soft_refusal(&inspection.contents, origin));
        let measure = inspection.measure;
        if expected.is_some_and(|e| !same_fingerprint(e, &measure.fingerprint)) {
            soft = soft.or(Some(Refusal::Changed));
        }
        match soft {
            Some(refusal) if !force => Err(refusal),
            _ => Ok(Approved {
                path,
                fingerprint: measure.fingerprint,
                origin,
                forced: force,
                measure,
                scope: scope.cloned(),
            }),
        }
    }

    /// Checks everything about a path except what is inside it. Fast (no walk), so it can
    /// filter candidates before they are measured; it never approves anything.
    pub fn precheck(&self, path: &Path, origin: Origin) -> Result<(), Refusal> {
        self.precheck_scoped(path, origin, None)
    }

    /// [`SafetyGuard::precheck`] for an app to uninstall.
    #[cfg(target_os = "macos")]
    pub(crate) fn precheck_app(&self, path: &Path, scope: &Scope) -> Result<(), Refusal> {
        self.precheck_scoped(path, Origin::Uninstall, Some(scope))
    }

    fn precheck_scoped(
        &self,
        path: &Path,
        origin: Origin,
        scope: Option<&Scope>,
    ) -> Result<(), Refusal> {
        match self.check_location(&normalise(path), origin, scope)? {
            Some(refusal) => Err(refusal),
            None => Ok(()),
        }
    }

    /// The checks on a normalised path itself. A hard refusal is an error; the first soft
    /// one is returned as a value.
    fn check_location(
        &self,
        path: &Path,
        origin: Origin,
        scope: Option<&Scope>,
    ) -> Result<Option<Refusal>, Refusal> {
        let invalid = |c: Component<'_>| match c {
            Component::ParentDir | Component::CurDir => true,
            // `file.dll::$DATA` names a stream of the file on Windows.
            Component::Normal(name) => cfg!(windows) && name.to_string_lossy().contains(':'),
            _ => false,
        };
        if !path.is_absolute() || path.components().any(invalid) {
            return Err(Refusal::InvalidPath);
        }
        let magic = || Refusal::Protected {
            what: "special system path".into(),
        };
        if is_magic_path(path) {
            return Err(magic());
        }
        let md = std::fs::symlink_metadata(path).map_err(|_| Refusal::Missing)?;
        let is_symlink = md.file_type().is_symlink();
        let real = resolve_for_checks(path, is_symlink).ok_or(Refusal::InvalidPath)?;
        // A link can lead there too.
        if is_magic_path(&real) {
            return Err(magic());
        }
        let given = data_volume_alias(path).unwrap_or_else(|| path.to_path_buf());

        // The path as given is compared with the list as configured, and the resolved
        // path with the resolved list (`/var` vs `/private/var` on macOS, for example).
        let part = match (origin, scope) {
            (Origin::Uninstall, Some(scope)) if !is_symlink => {
                let places = [&self.config, &self.canon].map(|c| (&c.apps, c.home.as_path()));
                let part = scope.part(&given, &real, places);
                Some(part.ok_or_else(|| refusal(reasons::NOT_PART))?)
            }
            (Origin::Uninstall, _) => return Err(refusal(reasons::NOT_PART)),
            _ => None,
        };
        let is_app = part == Some(Part::App);
        self.check_lists(&given, &self.config, is_app)?;
        self.check_lists(&real, &self.canon, is_app)?;
        self.check_owner(&md).map_err(|other| match part {
            Some(Part::App) => refusal(reasons::OTHER_OWNER),
            _ => other,
        })?;
        if (md.is_dir() && self.is_mount_point(&real, &md)) || (is_symlink && is_volume_link(path))
        {
            return Err(Refusal::MountPoint);
        }
        let cloud = || {
            if crate::scan::platform::is_cloud_only(&md) {
                Err(Refusal::CloudOnly)
            } else {
                Ok(())
            }
        };
        Ok(self
            .check_scope(&given, &self.config, origin)
            .and_then(|()| self.check_scope(&real, &self.canon, origin))
            .and_then(|()| cloud())
            .and_then(|()| self.check_git(&real, md.is_dir()))
            .err())
    }

    /// Whether something may be put back at `path`, which need not exist. `real` is the same
    /// place with links resolved. The hard protections apply as for cleaning; app data is
    /// allowed, because that is where most cleaned caches come from.
    pub(crate) fn check_destination(&self, path: &Path, real: &Path) -> Result<(), Refusal> {
        for (path, config) in [(path, &self.config), (real, &self.canon)] {
            let plain = |c: Component<'_>| match c {
                Component::ParentDir | Component::CurDir => false,
                Component::Normal(name) => !(cfg!(windows) && name.to_string_lossy().contains(':')),
                _ => true,
            };
            if !path.is_absolute() || !path.components().all(plain) || is_magic_path(path) {
                return Err(Refusal::InvalidPath);
            }
            let path = usual_name(path);
            if RUNS_BY_ITSELF.iter().any(|p| {
                let place = config.home.join(p);
                within(&path, &place) || within(&place, &path)
            }) {
                return Err(Refusal::Protected {
                    what: "programs there start by themselves".into(),
                });
            }
            // An app that was moved to the trash can go back to the folder that holds the apps.
            let is_app = is_app_location(&path, &config.apps.folders);
            self.check_lists(&path, config, is_app)?;
        }
        Ok(())
    }

    /// Hard protections: never overridden. `is_app` is only set for the bundle of an app being
    /// uninstalled, and lifts nothing but the folder that holds the apps.
    fn check_lists(&self, path: &Path, config: &GuardConfig, is_app: bool) -> Result<(), Refusal> {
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
            // The temporary folder itself stays; only what is in it can go.
            if config.rule_roots.iter().any(|r| within(r, path)) {
                return Err(Refusal::KeyFolder);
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
                    // Some systems keep the home folders in a system folder (`/var/home` on
                    // Fedora Silverblue): the user's own files are not system files.
                    let holds_home =
                        within(&config.home, system) && !same_path(&config.home, system);
                    if holds_home && within(path, &config.home) {
                        continue;
                    }
                    if is_app && config.apps.folders.iter().any(|f| same_path(f, system)) {
                        continue;
                    }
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
            if let Component::Normal(name) = component
                && let Some(what) = protected_name(name)
            {
                return Err(Refusal::Protected { what });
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

    /// Git rules: never `.git` itself, never tracked or un-ignored files. Repositories nested
    /// in a folder are found by the walk over its contents.
    fn check_git(&self, real: &Path, is_dir: bool) -> Result<(), Refusal> {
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

/// Whether a path holds the same files as when it was reviewed: as many, of the same total
/// length, and none newer. Lengths are compared, not disk blocks, because a file system can
/// change how it stores a file without the file changing.
fn same_contents(expected: &Measure, now: &Measure) -> bool {
    expected.files == now.files
        && expected.apparent == now.apparent
        && expected.newest_mtime == now.newest_mtime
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
