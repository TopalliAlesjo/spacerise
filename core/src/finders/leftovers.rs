//! Leftovers of uninstalled apps: data folders whose app is no longer on this computer.
//!
//! Uninstalling an app (dragging it to the Trash on macOS, most uninstallers on Windows)
//! usually leaves its data behind. This finder lists those folders, conservatively: when
//! there is any sign that the app, or another app of the same vendor, is still installed, the
//! folder is left out. Everything it finds is offered as Review and goes through the safety
//! guard like any other item.
//!
//! - **macOS**: folders named after a bundle id (`com.vendor.App`) in `~/Library/Containers`,
//!   `Application Support`, `HTTPStorages`, `WebKit` and `Saved Application State`, compared
//!   with the bundle ids of every installed app (Spotlight, the usual app folders and running
//!   apps); none when Spotlight does not answer. Application Support folders named after an app (`Slack`) count only when nothing
//!   installed has a similar name and they were not used for 180 days.
//! - **Windows**: folders in `%APPDATA%` and `%LOCALAPPDATA%` that match no installed program
//!   (uninstall list, Program Files, Start menu, running programs, `PATH`) and were not used
//!   for 180 days.
//! - **Linux**: Flatpak data in `~/.var/app` and Snap data in `~/snap` of apps that are no
//!   longer installed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// A folder left behind by an app that is no longer installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    /// The folder (or file).
    pub path: PathBuf,
    /// The app it belonged to, as far as it can be told (bundle id or name).
    pub app: String,
    /// Only offered if nothing inside changed for this many days (0: no limit).
    pub min_age_days: u32,
}

/// Days a folder matched only by name must be unused before it is offered.
pub const NAME_MATCH_AGE_DAYS: u32 = 180;

/// Leftovers on this computer. Never deletes anything.
pub fn find() -> Vec<Leftover> {
    #[cfg(target_os = "macos")]
    let found = macos::find();
    #[cfg(windows)]
    let found = windows::find();
    #[cfg(target_os = "linux")]
    let found = linux::find();
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    let found = Vec::new();
    found
}

/// What an app that was just uninstalled left behind, on Windows, where most uninstallers keep the
/// user's data. Elsewhere the data of an app is known before it goes. Never deletes anything.
pub fn of_app(name: &str, publisher: Option<&str>) -> Vec<PathBuf> {
    #[cfg(windows)]
    return windows::of_app(name, publisher);
    #[cfg(not(windows))]
    {
        let _ = (name, publisher);
        Vec::new()
    }
}

/// Lower-case letters and digits only: `"Google Chrome"` → `"googlechrome"`.
pub fn normalize(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Whether a name looks like a bundle id or other reverse-DNS id (`com.vendor.App`).
pub fn is_reverse_dns(name: &str) -> bool {
    let parts: Vec<&str> = name.split('.').collect();
    parts.len() >= 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
        && (2..=6).contains(&parts[0].len())
        && parts[0].chars().all(|c| c.is_ascii_lowercase())
}

/// Words too common to tell apps apart.
const GENERIC: &[&str] = &[
    "app",
    "apps",
    "com",
    "org",
    "net",
    "mac",
    "macos",
    "osx",
    "client",
    "desktop",
    "helper",
    "agent",
    "launcher",
    "update",
    "updater",
    "inc",
    "llc",
    "ltd",
    "gmbh",
    "software",
    "the",
    "and",
    "for",
    "corporation",
    "corp",
    "company",
    "x64",
    "x86",
    "bin",
    "program",
    "files",
    "programs",
    "data",
    "local",
    "roaming",
    "application",
    "support",
];

/// What is installed: app ids, vendors and names.
#[derive(Debug, Clone, Default)]
pub struct Installed {
    ids: HashSet<String>,
    vendors: HashSet<String>,
    names: HashSet<String>,
}

fn vendor_of(id: &str) -> Option<String> {
    let mut parts = id.split('.');
    let first = parts.next()?;
    let second = parts.next()?;
    Some(format!("{first}.{second}").to_ascii_lowercase())
}

impl Installed {
    /// Records an installed app's bundle id (or other reverse-DNS id).
    pub fn add_id(&mut self, id: &str) {
        let id = id.trim().to_ascii_lowercase();
        if !is_reverse_dns(&id) && id.split('.').count() < 2 {
            return;
        }
        if let Some(vendor) = vendor_of(&id) {
            self.vendors.insert(vendor);
        }
        for part in id.split('.').skip(1) {
            self.add_name(part);
        }
        self.ids.insert(id);
    }

    /// Records a name of something installed: app name, executable, folder, publisher.
    pub fn add_name(&mut self, name: &str) {
        let n = normalize(name);
        if n.len() >= 3 && !GENERIC.contains(&n.as_str()) {
            self.names.insert(n);
        }
        // "Visual Studio Code" also stands for "Code"; "Google LLC" for "Google".
        for word in name.split(|c: char| !c.is_ascii_alphanumeric()) {
            let w = word.to_ascii_lowercase();
            if w.len() >= 4 && !GENERIC.contains(&w.as_str()) {
                self.names.insert(w);
            }
        }
    }

    /// Whether an app with this bundle id, an app it belongs to (or that belongs to it), or
    /// another app of the same vendor is installed.
    pub fn has_id(&self, id: &str) -> bool {
        let id = id.to_ascii_lowercase();
        if vendor_of(&id).is_some_and(|v| self.vendors.contains(&v)) {
            return true;
        }
        self.ids.iter().any(|known| {
            known == &id
                || id.starts_with(&format!("{known}."))
                || known.starts_with(&format!("{id}."))
        })
    }

    /// Whether something installed has a name like this one. Short names always count as
    /// installed: they are too ambiguous to judge.
    pub fn has_name(&self, name: &str) -> bool {
        let n = normalize(name);
        if n.len() < 3 {
            return true;
        }
        self.names.iter().any(|known| {
            known == &n
                || (known.len() >= n.len() && known.contains(&n))
                || (known.len() >= 4 && n.contains(known.as_str()))
        })
    }
}

/// Newest modification time of a folder's direct entries (and the folder itself), as a
/// cheap "last used" signal before measuring. Unix seconds.
fn recently_touched(path: &Path, now: i64, days: u32) -> bool {
    let cutoff = now - i64::from(days) * 86_400;
    let mtime = |p: &Path| {
        std::fs::symlink_metadata(p)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
    };
    if mtime(path).is_some_and(|t| t > cutoff) {
        return true;
    }
    std::fs::read_dir(path).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| mtime(&e.path()).is_some_and(|t| t > cutoff))
    })
}

/// Names and executable paths of running processes.
#[cfg(any(target_os = "macos", windows))]
pub(crate) fn running_programs() -> Vec<(String, Option<PathBuf>)> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};
    let kind = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet);
    let Ok(mut sys) = System::new_with_specifics(RefreshKind::nothing().with_processes(kind))
    else {
        return Vec::new();
    };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    sys.processes()
        .values()
        .map(|p| {
            (
                p.name().to_string_lossy().into_owned(),
                p.exe().map(Path::to_path_buf),
            )
        })
        .collect()
}

fn entries(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(String, PathBuf)> = read
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            let md = std::fs::symlink_metadata(e.path()).ok()?;
            (!name.starts_with('.') && !md.file_type().is_symlink()).then(|| (name, e.path()))
        })
        .collect();
    out.sort();
    out
}

// ── macOS ─────────────────────────────────────────────────────────────────────

/// Application Support folders of Apple and macOS components, never offered.
const MACOS_SYSTEM_NAMES: &[&str] = &[
    "AddressBook",
    "Animoji",
    "App Store",
    "CallHistoryDB",
    "CallHistoryTransactions",
    "CloudDocs",
    "CrashReporter",
    "Dock",
    "DiskImages",
    "FaceTime",
    "FileProvider",
    "Google",
    "iCloud",
    "JetBrains",
    "Knowledge",
    "MobileSync",
    "Quick Look",
    "Safari",
    "SyncServices",
    "Spacerise",
    "Wallpaper",
    "Xcode",
];

/// Bundle-id folders of a `~/Library` whose app is not installed.
///
/// Folders named after a bundle id are checked in Containers, Application Support,
/// HTTPStorages, WebKit and Saved Application State; Application Support folders named after
/// an app need [`NAME_MATCH_AGE_DAYS`] without use. `ids_known` is false when the ids in
/// `installed` may not be all: then no folder is offered for its bundle id.
pub fn macos_leftovers(
    library: &Path,
    installed: &Installed,
    ids_known: bool,
    now: i64,
) -> Vec<Leftover> {
    let mut found = Vec::new();
    let skip_id = |id: &str| {
        let lower = id.to_ascii_lowercase();
        !ids_known
            || lower.starts_with("com.apple.")
            || lower.starts_with("group.")
            || lower.starts_with("dev.spacerise.")
            || !is_reverse_dns(id)
            || installed.has_id(id)
    };
    for folder in [
        "Containers",
        "Application Support",
        "HTTPStorages",
        "WebKit",
        "Saved Application State",
    ] {
        for (name, path) in entries(&library.join(folder)) {
            let id = name.strip_suffix(".savedState").unwrap_or(&name);
            if is_reverse_dns(id) {
                if !skip_id(id) {
                    found.push(Leftover {
                        path,
                        app: id.to_string(),
                        min_age_days: 0,
                    });
                }
                continue;
            }
            // Folders named after an app: only in Application Support, only names that
            // look like an app (not the lower-case names of system services), and only after
            // a long time without use.
            let app_like = name.chars().any(|c| c.is_ascii_uppercase() || c == ' ');
            if folder == "Application Support"
                && app_like
                && !MACOS_SYSTEM_NAMES
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(&name))
                && !installed.has_name(&name)
                && !recently_touched(&path, now, NAME_MATCH_AGE_DAYS)
            {
                found.push(Leftover {
                    path,
                    app: name.clone(),
                    min_age_days: NAME_MATCH_AGE_DAYS,
                });
            }
        }
    }
    found
}

#[cfg(target_os = "macos")]
mod macos {
    use std::path::{Path, PathBuf};

    use super::{Installed, Leftover, macos_leftovers};
    use crate::apps::macos::{Listed, spotlight};
    use crate::property_list::read_dictionary;

    /// Reads an app bundle's ids and names into `installed`.
    fn add_bundle(installed: &mut Installed, app: &Path) {
        if let Some(stem) = app.file_stem().and_then(|s| s.to_str()) {
            installed.add_name(stem);
        }
        let Some(info) = read_dictionary(&app.join("Contents/Info.plist")) else {
            return;
        };
        if let Some(id) = info.get("CFBundleIdentifier").and_then(|v| v.as_string()) {
            installed.add_id(id);
        }
        for key in ["CFBundleName", "CFBundleDisplayName", "CFBundleExecutable"] {
            if let Some(name) = info.get(key).and_then(|v| v.as_string()) {
                installed.add_name(name);
            }
        }
    }

    /// `.app` bundles in a folder, a few levels down (not inside other bundles).
    fn walk_apps(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|x| x == "app") {
                out.push(path);
            } else if depth > 0 && entry.file_type().is_ok_and(|t| t.is_dir()) {
                walk_apps(&path, depth - 1, out);
            }
        }
    }

    /// Every app Spotlight knows, plus the usual folders (in case it does not know them all).
    fn installed_apps(home: &Path, listed: &[Listed]) -> Vec<PathBuf> {
        let mut apps: Vec<PathBuf> = listed.iter().map(|(path, ..)| path.clone()).collect();
        for dir in [
            PathBuf::from("/Applications"),
            home.join("Applications"),
            PathBuf::from("/System/Applications"),
            PathBuf::from("/Library/Application Support"),
            PathBuf::from("/opt/homebrew/Caskroom"),
            PathBuf::from("/usr/local/Caskroom"),
            home.join("Library/Application Support/Setapp"),
        ] {
            walk_apps(&dir, 3, &mut apps);
        }
        apps.sort();
        apps.dedup();
        apps
    }

    pub(super) fn find() -> Vec<Leftover> {
        crate::paths::home_dir().map_or_else(Vec::new, |home| find_in(&home, spotlight()))
    }

    /// `index` is what Spotlight lists. Without it an app outside the usual folders would not be
    /// seen, and its data would look left behind.
    fn find_in(home: &Path, index: Option<Vec<Listed>>) -> Vec<Leftover> {
        let ids_known = index.is_some();
        let listed = index.unwrap_or_default();
        let mut installed = Installed::default();
        for app in installed_apps(home, &listed) {
            add_bundle(&mut installed, &app);
        }
        for id in listed.iter().filter_map(|(_, id, _)| id.as_deref()) {
            installed.add_id(id);
        }
        // Running programs, wherever they live, and their app bundles.
        for (name, exe) in super::running_programs() {
            installed.add_name(&name);
            if let Some(app) = exe.as_deref().and_then(|exe| {
                exe.ancestors()
                    .find(|a| a.extension().is_some_and(|x| x == "app"))
            }) {
                add_bundle(&mut installed, app);
            }
        }
        // Background services still installed (their labels are bundle-like ids).
        for dir in [
            home.join("Library/LaunchAgents"),
            PathBuf::from("/Library/LaunchAgents"),
            PathBuf::from("/Library/LaunchDaemons"),
            PathBuf::from("/Library/PrivilegedHelperTools"),
        ] {
            for (name, _) in super::entries(&dir) {
                installed.add_id(name.strip_suffix(".plist").unwrap_or(&name));
            }
        }
        // Command-line tools: their data folders are often named after them.
        add_path_programs(&mut installed);
        macos_leftovers(
            &home.join("Library"),
            &installed,
            ids_known,
            crate::analyze::now_secs(),
        )
    }

    fn add_path_programs(installed: &mut Installed) {
        let Some(path) = std::env::var_os("PATH") else {
            return;
        };
        for dir in std::env::split_paths(&path) {
            for (name, _) in super::entries(&dir) {
                installed.add_name(&name);
            }
        }
    }

    #[cfg(test)]
    #[test]
    fn without_an_answer_from_spotlight_no_id_is_judged() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        for id in ["zz.spacerise-gone.App", "zz.spacerise-kept.App"] {
            std::fs::create_dir_all(home.join("Library/Containers").join(id)).unwrap();
        }
        let app = |id: &str| (home.join("Elsewhere/A.app"), Some(id.to_string()), None);
        let index = vec![app("zz.spacerise-kept.App")];
        let found = find_in(home, Some(index));
        let names: Vec<&str> = found.iter().map(|l| l.app.as_str()).collect();
        assert_eq!(names, ["zz.spacerise-gone.App"]);
        assert!(find_in(home, None).is_empty());
    }

    #[cfg(test)]
    #[test]
    fn a_damaged_app_still_counts_by_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("Photo Editor.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        let (open, close) = ("<array>".repeat(300_000), "</array>".repeat(300_000));
        let text = format!("<plist version=\"1.0\"><dict><key>x</key>{open}{close}</dict></plist>");
        std::fs::write(app.join("Contents/Info.plist"), text).unwrap();
        let mut installed = Installed::default();
        add_bundle(&mut installed, &app);
        assert!(installed.has_name("Photo Editor"));
    }
}

// ── Windows ───────────────────────────────────────────────────────────────────

/// AppData folders of Windows and common shared components, never offered.
const WINDOWS_SYSTEM_NAMES: &[&str] = &[
    "Adobe",
    "AMD",
    "Apple",
    "Apple Computer",
    "Comms",
    "Composer",
    "deno",
    "ConnectedDevicesPlatform",
    "CrashDumps",
    "D3DSCache",
    "Diagnostics",
    "go-build",
    "Google",
    "JetBrains",
    "IconCache",
    "Intel",
    "Microsoft",
    "Microsoft Help",
    "MicrosoftEdge",
    "NVIDIA",
    "npm",
    "npm-cache",
    "NuGet",
    "NVIDIA Corporation",
    "Packages",
    "pip",
    "pnpm",
    "pnpm-cache",
    "pypoetry",
    "PeerDistRepub",
    "PlaceholderTileLogoFolder",
    "Programs",
    "Publishers",
    "Spacerise",
    "spacerise",
    "Sun",
    "Temp",
    "uv",
    "VirtualStore",
    "Windows",
    "Yarn",
];

/// Folders of `%APPDATA%` / `%LOCALAPPDATA%` (`roots`) that match nothing installed and were
/// not used for [`NAME_MATCH_AGE_DAYS`]. Folders on `PATH` (or containing a `PATH` folder) are
/// always kept: command-line tools live there.
pub fn windows_leftovers(
    roots: &[PathBuf],
    installed: &Installed,
    path_dirs: &[PathBuf],
    now: i64,
) -> Vec<Leftover> {
    let mut found = Vec::new();
    for root in roots {
        for (name, path) in entries(root) {
            let on_path = path_dirs.iter().any(|p| {
                p.to_string_lossy()
                    .to_ascii_lowercase()
                    .starts_with(&path.to_string_lossy().to_ascii_lowercase())
            });
            if on_path
                || WINDOWS_SYSTEM_NAMES
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(&name))
                || installed.has_name(&name)
                || !std::fs::metadata(&path).is_ok_and(|m| m.is_dir())
                || recently_touched(&path, now, NAME_MATCH_AGE_DAYS)
            {
                continue;
            }
            found.push(Leftover {
                path,
                app: name,
                min_age_days: NAME_MATCH_AGE_DAYS,
            });
        }
    }
    found
}

/// An app's name without what installers add to it: `"Photo Editor 2.1 (x64 it)"` →
/// `"Photo Editor"`.
#[cfg(any(windows, test))]
fn plain_app_name(name: &str) -> String {
    let name = name.split(" (").next().unwrap_or(name);
    let mut words: Vec<&str> = name.split_whitespace().collect();
    while words.len() > 1 {
        let last = words[words.len() - 1].to_ascii_lowercase();
        let number = last.strip_prefix('v').unwrap_or(&last);
        let version = number.contains('.')
            && number.starts_with(|c: char| c.is_ascii_digit())
            && number
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.');
        let extra = ["version", "x64", "x86", "64-bit", "32-bit", "-"].contains(&last.as_str());
        if !version && !extra {
            break;
        }
        words.pop();
    }
    words.join(" ")
}

/// A publisher's name without its legal form: `"Contoso, Inc."` → `"Contoso"`.
#[cfg(any(windows, test))]
fn plain_publisher(publisher: &str) -> String {
    const FORMS: &[&str] = &[
        "ab",
        "ag",
        "as",
        "bv",
        "co",
        "corp",
        "corporation",
        "gmbh",
        "inc",
        "limited",
        "llc",
        "ltd",
        "oy",
        "sa",
        "sas",
        "sl",
        "spa",
        "srl",
    ];
    let mut words: Vec<&str> = publisher.split_whitespace().collect();
    while words.len() > 1 && FORMS.contains(&normalize(words[words.len() - 1]).as_str()) {
        words.pop();
    }
    words.join(" ").trim_end_matches([',', ' ']).to_string()
}

/// Folders of `%APPDATA%` / `%LOCALAPPDATA%` (`roots`) named exactly after an app that was just
/// uninstalled: `<App>`, or `<Publisher>\<App>`. The user just used it, so age says nothing; the
/// whole name has to match instead, and nothing installed may have a similar one. A folder with
/// the publisher's name alone is left out: it can hold the data of other apps.
#[cfg(any(windows, test))]
fn windows_app_leftovers(
    roots: &[PathBuf],
    app: &str,
    publisher: Option<&str>,
    installed: &Installed,
    path_dirs: &[PathBuf],
) -> Vec<PathBuf> {
    let app = plain_app_name(app);
    let publisher = publisher.map(plain_publisher).unwrap_or_default();
    let vendor = normalize(&publisher);
    let full = normalize(&app);
    // Letters outside ASCII are dropped by `normalize`: such a name would match another one.
    if !app.is_ascii() {
        return Vec::new();
    }
    // "Mozilla Firefox" by Mozilla keeps its data in `Mozilla\Firefox`.
    let short = match app.split_at_checked(publisher.len()) {
        Some((start, rest)) if start.eq_ignore_ascii_case(&publisher) => normalize(rest),
        _ => full.clone(),
    };
    let ours = |name: &str, path: &Path| {
        let n = normalize(name);
        name.is_ascii()
            && n.len() >= 3
            && !GENERIC.contains(&n.as_str())
            && !installed.has_name(name)
            && path.is_dir()
            && !path_dirs.iter().any(|dir| {
                let dir = dir.to_string_lossy().to_ascii_lowercase();
                dir.starts_with(&path.to_string_lossy().to_ascii_lowercase())
            })
    };
    let mut found = Vec::new();
    for root in roots {
        for (name, path) in entries(root) {
            let known = normalize(&name);
            let system = WINDOWS_SYSTEM_NAMES
                .iter()
                .any(|s| s.eq_ignore_ascii_case(&name));
            if known == full && !system && ours(&name, &path) {
                found.push(path);
            } else if !vendor.is_empty() && known == vendor && vendor != "microsoft" {
                found.extend(
                    entries(&path)
                        .into_iter()
                        .filter(|(name, path)| {
                            let n = normalize(name);
                            (n == full || n == short) && ours(name, path)
                        })
                        .map(|(_, path)| path),
                );
            }
        }
    }
    found
}

#[cfg(windows)]
mod windows {
    use std::path::{Path, PathBuf};

    use winreg::{HKCU, HKLM};

    use super::{Installed, Leftover, windows_app_leftovers, windows_leftovers};

    const UNINSTALL: &[&str] = &[
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ];

    fn add_path_words(installed: &mut Installed, path: &str) {
        for part in Path::new(path.trim_matches('"')).components() {
            if let std::path::Component::Normal(name) = part {
                let name = name.to_string_lossy();
                installed.add_name(name.strip_suffix(".exe").unwrap_or(&name));
            }
        }
    }

    fn add_uninstall_entries(installed: &mut Installed) {
        for root in [HKLM, HKCU] {
            for key in UNINSTALL {
                let Ok(list) = root.open_subkey(key) else {
                    continue;
                };
                for sub in list.enum_keys().flatten() {
                    let Ok(app) = list.open_subkey(&sub) else {
                        continue;
                    };
                    installed.add_name(&sub);
                    for value in ["DisplayName", "Publisher"] {
                        if let Ok(text) = app.get_value::<String, _>(value) {
                            installed.add_name(&text);
                        }
                    }
                    for value in ["InstallLocation", "DisplayIcon", "UninstallString"] {
                        if let Ok(text) = app.get_value::<String, _>(value) {
                            let path = text.split(',').next().unwrap_or(&text);
                            add_path_words(installed, path);
                        }
                    }
                }
            }
        }
    }

    fn add_folder_names(installed: &mut Installed, dir: &Path, depth: usize) {
        for (name, path) in super::entries(dir) {
            installed.add_name(name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s));
            if depth > 0 && path.is_dir() {
                add_folder_names(installed, &path, depth - 1);
            }
        }
    }

    /// Where apps keep their data, what is installed, and the folders on `PATH`.
    fn look_around() -> (Vec<PathBuf>, Installed, Vec<PathBuf>) {
        let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let mut installed = Installed::default();
        add_uninstall_entries(&mut installed);
        for dir in [
            env("ProgramFiles"),
            env("ProgramFiles(x86)"),
            env("ProgramW6432"),
            env("LOCALAPPDATA").map(|d| d.join("Programs")),
        ]
        .into_iter()
        .flatten()
        {
            add_folder_names(&mut installed, &dir, 1);
        }
        for dir in [
            env("APPDATA").map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs")),
            env("ProgramData").map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs")),
        ]
        .into_iter()
        .flatten()
        {
            add_folder_names(&mut installed, &dir, 2);
        }
        for (_, exe) in super::running_programs() {
            if let Some(exe) = exe {
                add_path_words(&mut installed, &exe.to_string_lossy());
            }
        }
        let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        for dir in &path_dirs {
            add_path_words(&mut installed, &dir.to_string_lossy());
        }
        let roots: Vec<PathBuf> = [env("APPDATA"), env("LOCALAPPDATA")]
            .into_iter()
            .flatten()
            .collect();
        (roots, installed, path_dirs)
    }

    pub(super) fn find() -> Vec<Leftover> {
        let (roots, installed, path_dirs) = look_around();
        windows_leftovers(&roots, &installed, &path_dirs, crate::analyze::now_secs())
    }

    pub(super) fn of_app(name: &str, publisher: Option<&str>) -> Vec<PathBuf> {
        let (roots, installed, path_dirs) = look_around();
        windows_app_leftovers(&roots, name, publisher, &installed, &path_dirs)
    }
}

// ── Linux ─────────────────────────────────────────────────────────────────────

/// Flatpak (`~/.var/app/<id>`) and Snap (`~/snap/<name>`) data of apps that are no longer
/// installed. `flatpak_installs` are the folders that hold installed Flatpak apps
/// (`/var/lib/flatpak/app`, `~/.local/share/flatpak/app`, ...), all of them; when none exists,
/// Flatpak itself is not installed and nothing is offered. The same goes for `snap_root` (`/snap`).
pub fn linux_leftovers(
    var_app: &Path,
    flatpak_installs: &[PathBuf],
    snap_data: &Path,
    snap_root: &Path,
) -> Vec<Leftover> {
    let mut found = Vec::new();
    if flatpak_installs.iter().any(|d| d.is_dir()) {
        for (id, path) in entries(var_app) {
            if !flatpak_installs.iter().any(|d| d.join(&id).exists()) {
                found.push(Leftover {
                    path,
                    app: id,
                    min_age_days: 0,
                });
            }
        }
    }
    if snap_root.is_dir() {
        for (name, path) in entries(snap_data) {
            if !snap_root.join(&name).exists() {
                found.push(Leftover {
                    path,
                    app: name,
                    min_age_days: 0,
                });
            }
        }
    }
    found
}

#[cfg(target_os = "linux")]
mod linux {
    use std::path::{Path, PathBuf};

    use super::{Leftover, linux_leftovers};
    use crate::apps::linux::{FLATPAK_CUSTOM, flatpak_installations};

    pub(super) fn find() -> Vec<Leftover> {
        let Some(home) = crate::paths::home_dir() else {
            return Vec::new();
        };
        let flatpak =
            flatpak_installations(&home, |v| std::env::var_os(v), Path::new(FLATPAK_CUSTOM));
        let installs: Vec<PathBuf> = flatpak.folders.iter().map(|f| f.join("app")).collect();
        linux_leftovers(
            &home.join(".var/app"),
            // An app can be in an installation that is not known: nothing can be judged.
            if flatpak.complete { &installs } else { &[] },
            &home.join("snap"),
            Path::new("/snap"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(path: &Path) {
        std::fs::create_dir_all(path).unwrap();
        std::fs::write(path.join("data.bin"), b"x").unwrap();
    }

    /// Makes a folder and its file look unused for `days` days.
    fn age(path: &Path, days: u64) {
        let when = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        for p in [path.join("data.bin"), path.to_path_buf()] {
            let mut options = std::fs::File::options();
            options.write(!p.is_dir()).read(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                // Folders can only be opened with FILE_FLAG_BACKUP_SEMANTICS, and setting
                // times needs write access.
                options.write(true).custom_flags(0x0200_0000);
            }
            options.open(&p).unwrap().set_modified(when).unwrap();
        }
    }

    fn names(found: &[Leftover]) -> Vec<String> {
        found.iter().map(|l| l.app.clone()).collect()
    }

    #[test]
    fn reverse_dns_ids() {
        assert!(is_reverse_dns("com.tinyspeck.slackmacgap"));
        assert!(is_reverse_dns("org.mozilla.firefox"));
        assert!(!is_reverse_dns("Slack"));
        assert!(!is_reverse_dns("com.vendor"));
        assert!(!is_reverse_dns("Some.Folder.Name"));
        assert!(!is_reverse_dns("com..app"));
    }

    #[test]
    fn installed_ids_cover_helpers_and_vendors() {
        let mut installed = Installed::default();
        installed.add_id("com.vendor.Editor");
        assert!(installed.has_id("com.vendor.editor"));
        assert!(installed.has_id("com.vendor.Editor.ShareExtension"));
        // Same vendor: kept, it may share data with the installed app.
        assert!(installed.has_id("com.vendor.OtherTool"));
        assert!(!installed.has_id("com.other.Editor"));
    }

    #[test]
    fn installed_names_match_loosely() {
        let mut installed = Installed::default();
        installed.add_name("Visual Studio Code");
        installed.add_name("Google LLC");
        assert!(installed.has_name("Code"));
        assert!(installed.has_name("Google"));
        assert!(installed.has_name("visual-studio-code"));
        assert!(!installed.has_name("Slack"));
        // Too short to tell.
        assert!(installed.has_name("QQ"));
    }

    #[test]
    fn macos_finds_only_folders_of_missing_apps() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path();
        let mut installed = Installed::default();
        installed.add_id("com.installed.App");
        installed.add_name("Installed");
        let now = crate::analyze::now_secs();

        dir(&lib.join("Containers/com.gone.Player"));
        dir(&lib.join("Containers/com.installed.App"));
        dir(&lib.join("Containers/com.installed.App.Widget"));
        dir(&lib.join("Containers/com.apple.Notes"));
        dir(&lib.join("Application Support/com.gone.Player"));
        dir(&lib.join("Saved Application State/com.gone.Player.savedState"));
        // Named after an app: only when unused for long.
        dir(&lib.join("Application Support/Old Game"));
        age(&lib.join("Application Support/Old Game"), 400);
        dir(&lib.join("Application Support/Fresh Thing"));
        dir(&lib.join("Application Support/Installed"));
        age(&lib.join("Application Support/Installed"), 400);
        // System services and Apple folders are never offered.
        dir(&lib.join("Application Support/knowledge-agent"));
        age(&lib.join("Application Support/knowledge-agent"), 400);
        dir(&lib.join("Application Support/CrashReporter"));
        age(&lib.join("Application Support/CrashReporter"), 400);

        let found = macos_leftovers(lib, &installed, true, now);
        let mut apps = names(&found);
        apps.sort();
        assert_eq!(
            apps,
            [
                "Old Game",
                "com.gone.Player",
                "com.gone.Player",
                "com.gone.Player"
            ]
        );
        let old_game = found.iter().find(|l| l.app == "Old Game").unwrap();
        assert_eq!(old_game.min_age_days, NAME_MATCH_AGE_DAYS);
        let unsure = macos_leftovers(lib, &installed, false, now);
        assert_eq!(names(&unsure), ["Old Game"]);
    }

    #[test]
    fn windows_keeps_installed_recent_and_path_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let roaming = tmp.path().join("Roaming");
        let mut installed = Installed::default();
        installed.add_name("Mozilla Firefox");
        let now = crate::analyze::now_secs();
        for (name, days) in [
            ("OldTool", 400),
            ("Mozilla", 400),
            ("npm", 400),
            ("Microsoft", 400),
            ("NewTool", 1),
        ] {
            dir(&roaming.join(name));
            age(&roaming.join(name), days);
        }
        let path_dirs = vec![roaming.join("npm")];
        let found = windows_leftovers(&[roaming], &installed, &path_dirs, now);
        assert_eq!(names(&found), ["OldTool"]);
    }

    #[test]
    fn names_from_installers_are_made_plain() {
        for (name, plain) in [
            ("Photo Editor 2.1 (x64 it)", "Photo Editor"),
            ("Tool version v1.0.3", "Tool"),
            ("Office 365", "Office 365"),
            ("7-Zip 24.08 (x64)", "7-Zip"),
            ("3.5", "3.5"),
        ] {
            assert_eq!(plain_app_name(name), plain);
        }
        assert_eq!(plain_publisher("Contoso, Inc."), "Contoso");
        assert_eq!(plain_publisher("Spotify AB"), "Spotify");
        assert_eq!(plain_publisher("AB"), "AB");
    }

    #[test]
    fn windows_finds_what_an_app_left_and_nothing_of_others() {
        let tmp = tempfile::tempdir().unwrap();
        let roots = vec![tmp.path().join("Roaming"), tmp.path().join("Local")];
        for name in [
            "Roaming/Photo Editor",
            "Roaming/Photo Editor Pro",
            "Roaming/Contoso/PhotoEditor",
            "Roaming/Contoso/Mail",
            "Local/photo-editor",
            "Roaming/Mozilla/Firefox",
            "Roaming/Mozilla/Thunderbird",
            "Roaming/Microsoft/Teams",
            "Roaming/Google",
            "Local/Acme",
        ] {
            dir(&tmp.path().join(name));
        }
        let look = |app: &str, publisher: Option<&str>, installed: &[&str], path: &[PathBuf]| {
            let mut all = Installed::default();
            installed.iter().for_each(|name| all.add_name(name));
            let found = windows_app_leftovers(&roots, app, publisher, &all, path);
            let mut found: Vec<String> = found
                .iter()
                .map(|p| {
                    let path = p.strip_prefix(tmp.path()).unwrap();
                    path.to_string_lossy().replace('\\', "/")
                })
                .collect();
            found.sort();
            found
        };
        let editor = "Photo Editor 2.1 (x64)";
        let contoso = Some("Contoso, Inc.");
        assert_eq!(
            look(editor, contoso, &[], &[]),
            [
                "Local/photo-editor",
                "Roaming/Contoso/PhotoEditor",
                "Roaming/Photo Editor"
            ]
        );
        // Another app with a similar name is still there.
        assert!(look(editor, contoso, &["Photo Editor Pro"], &[]).is_empty());
        // Command-line tools live there.
        let on_path = [roots[1].join("photo-editor/bin")];
        assert!(!look(editor, None, &[], &on_path).contains(&"Local/photo-editor".into()));
        // The publisher's folder keeps its other apps, and is never taken whole.
        assert_eq!(
            look("Mozilla Firefox (x64 it)", Some("Mozilla"), &[], &[]),
            ["Roaming/Mozilla/Firefox"]
        );
        assert!(look("Microsoft Teams", Some("Microsoft Corporation"), &[], &[]).is_empty());
        assert!(look("Google", Some("Google LLC"), &[], &[]).is_empty());
        assert!(look("Acme Writer", Some("Acme"), &[], &[]).is_empty());
        assert!(look("App", None, &[], &[]).is_empty());
        assert!(look("Фото Photo Editor", None, &[], &[]).is_empty());
    }

    #[test]
    fn linux_finds_flatpak_and_snap_data_of_removed_apps() {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path();
        let installs = vec![t.join("flatpak/app")];
        std::fs::create_dir_all(t.join("flatpak/app/org.kept.App")).unwrap();
        dir(&t.join("var-app/org.kept.App"));
        dir(&t.join("var-app/org.gone.App"));
        std::fs::create_dir_all(t.join("snap-root/kept")).unwrap();
        dir(&t.join("snap-data/kept"));
        dir(&t.join("snap-data/gone"));
        let found = linux_leftovers(
            &t.join("var-app"),
            &installs,
            &t.join("snap-data"),
            &t.join("snap-root"),
        );
        assert_eq!(names(&found), ["org.gone.App", "gone"]);
        // Without Flatpak or Snap installed, nothing can be judged.
        let none = linux_leftovers(
            &t.join("var-app"),
            &[t.join("missing")],
            &t.join("snap-data"),
            &t.join("no-snap"),
        );
        assert!(none.is_empty());
    }
}
