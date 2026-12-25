//! Installed apps: list them with their size and data, and remove one.
//!
//! What "remove" means depends on the system:
//!
//! - **macOS**: an app is a bundle the user drags to the trash, so Spacerise can do it, and take
//!   the app's own data along. That goes through a [`CleanPlan`] and the safety guard with
//!   [`Origin::Uninstall`](crate::safety::Origin), which only accepts the paths in a [`Scope`]:
//!   the bundle and the folders named after its bundle id. The engine works a scope out from
//!   the disk, twice (for the preview and right before the app goes); nothing outside this
//!   module can make one.
//! - **Windows**: apps come with an uninstaller that knows what else to undo. Spacerise starts
//!   it, or has Windows remove a Store app; it deletes nothing itself.
//! - **Linux**: the package manager knows. Spacerise opens the software centre.

#[cfg(any(target_os = "linux", test))]
pub(crate) mod linux;
#[cfg(target_os = "macos")]
pub(crate) mod macos;
#[cfg(any(windows, test))]
mod windows;

use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::clean::CleanPlan;
use crate::finders::leftovers::is_reverse_dns;
use crate::safety::{Refusal, SafetyGuard, same_path};
use crate::scan::CancelToken;
use crate::{Error, Result};

/// Why an app, or part of it, stays. The desktop app translates these by exact match.
pub mod reasons {
    /// Never itself.
    pub const SPACERISE: &str = "this is Spacerise itself";
    /// Apps from Apple.
    pub const APPLE: &str = "made by Apple: remove it in Finder, if macOS allows it";
    /// Without its id nothing about the app is certain.
    pub const NO_INFO: &str = "its information file (Info.plist) is missing or damaged";
    /// The bundle does not belong to the user.
    pub const OTHER_OWNER: &str =
        "installed for all users or from the App Store: remove it in Finder";
    /// In use.
    pub const RUNNING: &str = "it is running: quit it first";
    /// The path is not in the scope of the uninstall.
    pub const NOT_PART: &str = "not part of the app being uninstalled";
    /// The app stays, so its data does too.
    pub const DATA_KEPT: &str = "the app was not removed, so its data stays";
    /// macOS: other copies of the app may exist that Spacerise cannot see.
    pub const DATA_UNSURE: &str = "Spotlight is off, incomplete or did not answer, so another app could be using this data: it stays";
    /// Permanent deletion was asked for.
    pub const TRASH_ONLY: &str = "apps are only moved to the trash, never deleted permanently";
    /// Windows: the installer marked it so.
    pub const NO_REMOVE: &str = "Windows does not allow removing this app";
    /// Linux: no graphical software centre.
    pub const NO_SOFTWARE_CENTRE: &str =
        "no software centre found: remove it with your package manager";
    /// Linux: a program copied by hand or installed by its own script.
    pub const NO_PACKAGE: &str = "not installed from a package: remove it the way it was installed";
}

/// Who can remove an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Removal {
    /// Spacerise can move it to the trash (macOS).
    Trash,
    /// Its own uninstaller, which [`start_uninstall`] starts (Windows).
    Uninstaller,
    /// Windows, at once and with its data, through [`start_uninstall`] (Store apps).
    Store,
    /// The user, in a page of the system that [`start_uninstall`] opens.
    System,
    /// Not from here; [`AppEntry::reason`] says why.
    None,
}

/// What [`start_uninstall`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UninstallStart {
    /// The app is gone.
    Removed,
    /// Its uninstaller is running; [`is_installed`] tells when it is done.
    Started,
    /// The system's page for uninstalling is open: the user has to go on there.
    SystemPage,
}

/// A folder or file with an app's data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppData {
    /// Where it is.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub path: PathBuf,
    /// Bytes on disk.
    pub size: u64,
}

/// An installed app.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    /// Names the app in this module. Only ever compared with a fresh list, never used as a path.
    pub id: String,
    /// Name, as the system shows it.
    pub name: String,
    /// Version, when known.
    pub version: Option<String>,
    /// Who made it, when known.
    pub publisher: Option<String>,
    /// The bundle or install folder, when known.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub path: Option<PathBuf>,
    /// Bytes of the app itself.
    pub size: u64,
    /// Bytes of `data`.
    pub data_size: u64,
    /// Data that certainly belongs to this app only.
    pub data: Vec<AppData>,
    /// Why data named after this app is not in `data`, when that is only a matter of doubt.
    pub data_reason: Option<String>,
    /// Last opened, Unix seconds, when known.
    pub last_used: Option<i64>,
    /// Whether it is running now.
    pub running: bool,
    /// Who can remove it.
    pub removal: Removal,
    /// Why nobody can from here, when `removal` is [`Removal::None`].
    pub reason: Option<String>,
    /// Background services that start this app's programs. Only reported: they live outside
    /// the app and are left as they are.
    pub startup_items: Vec<String>,
}

impl AppEntry {
    /// The app and its data together, in bytes.
    pub fn total_size(&self) -> u64 {
        self.size.saturating_add(self.data_size)
    }
}

/// Where the apps Spacerise may uninstall are. Part of the guard's configuration.
#[derive(Debug, Clone, Default)]
pub struct AppFolders {
    /// `/Applications` and `~/Applications`. Empty: nothing can be uninstalled.
    pub folders: Vec<PathBuf>,
    /// Also ask the system about apps and services elsewhere on this computer.
    pub whole_system: bool,
}

impl AppFolders {
    pub(crate) fn detect(home: &Path) -> AppFolders {
        if !cfg!(target_os = "macos") {
            return AppFolders::default();
        }
        AppFolders {
            folders: vec![PathBuf::from("/Applications"), home.join("Applications")],
            whole_system: true,
        }
    }
}

/// What uninstalling one app may touch: its bundle and the data found for its id. Only the
/// engine can make one, from what is on the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    app: PathBuf,
    id: String,
    data: Vec<PathBuf>,
    /// Data that stays because it may not be only this app's.
    unsure: Vec<PathBuf>,
}

/// Which part of an app a path is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    App,
    Data,
}

impl Scope {
    pub(crate) fn app(&self) -> &Path {
        &self.app
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn data(&self) -> &[PathBuf] {
        &self.data
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn unsure(&self) -> &[PathBuf] {
        &self.unsure
    }

    /// Leaves the data out: only the bundle may go.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn without_data(mut self) -> Scope {
        self.data.clear();
        self.unsure.clear();
        self
    }

    /// What `path` is in this scope, if anything. The location is tested too, so a scope could
    /// not open anything else even if it were wrong: `given` must be under the folders as
    /// configured and `real` (links followed) under the resolved ones.
    pub(crate) fn part(
        &self,
        given: &Path,
        real: &Path,
        config: [(&AppFolders, &Path); 2],
    ) -> Option<Part> {
        let everywhere = |test: &dyn Fn(&Path, &AppFolders, &Path) -> bool| {
            test(given, config[0].0, config[0].1) && test(real, config[1].0, config[1].1)
        };
        if same_path(given, &self.app) {
            return everywhere(&|path, apps, _| is_app_location(path, &apps.folders))
                .then_some(Part::App);
        }
        let listed = self.data.iter().any(|d| same_path(given, d));
        (listed && everywhere(&|path, _, home| is_data_location(path, home, &self.id)))
            .then_some(Part::Data)
    }

    /// Right before the app goes: it is still the same app, not running, and all of the data
    /// in this scope is still only its own.
    pub(crate) fn recheck(&self, guard: &SafetyGuard) -> std::result::Result<(), Refusal> {
        #[cfg(target_os = "macos")]
        return macos::recheck(self, guard);
        #[cfg(not(target_os = "macos"))]
        {
            let _ = guard;
            Err(refusal(reasons::NOT_PART))
        }
    }
}

pub(crate) fn refusal(reason: &str) -> Refusal {
    Refusal::App {
        reason: reason.to_string(),
    }
}

/// Whether `path` is an app bundle directly in one of `folders`, or one folder below.
pub(crate) fn is_app_location(path: &Path, folders: &[PathBuf]) -> bool {
    let is_bundle = |name: &std::ffi::OsStr| {
        Path::new(name)
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("app"))
    };
    folders.iter().any(|folder| {
        let Some(above) = path
            .ancestors()
            .skip(1)
            .take(2)
            .position(|a| same_path(a, folder))
        else {
            return false;
        };
        path.file_name().is_some_and(is_bundle)
            && (above == 0
                || path
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|n| !is_bundle(n)))
    })
}

/// Whether an app with this id can own data named after it. Ids are letters, digits, `-`, `_`
/// and dots, in at least three parts, so one can never lead out of a folder.
fn owns_data(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    is_reverse_dns(id) && !is_apple(&lower) && !is_spacerise(&lower) && !lower.starts_with("group.")
}

fn is_apple(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    id == "com.apple" || id.starts_with("com.apple.")
}

fn is_spacerise(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    id == "dev.spacerise" || id.starts_with("dev.spacerise.")
}

/// Where macOS and an app itself keep data under exactly its bundle id. Folders named after
/// the app or its vendor, and group containers, are left out: other apps may use them.
fn data_locations(home: &Path, id: &str) -> Vec<PathBuf> {
    if !owns_data(id) {
        return Vec::new();
    }
    let library = home.join("Library");
    [
        ("Containers", ""),
        ("Application Support", ""),
        ("Caches", ""),
        ("HTTPStorages", ""),
        ("HTTPStorages", ".binarycookies"),
        ("WebKit", ""),
        ("Saved Application State", ".savedState"),
        ("Preferences", ".plist"),
        ("Logs", ""),
    ]
    .iter()
    .map(|(folder, suffix)| library.join(folder).join(format!("{id}{suffix}")))
    .collect()
}

/// `~/Library/Preferences/ByHost`: preferences of this Mac only, `<id>.<UUID>.plist`.
fn by_host(home: &Path) -> PathBuf {
    home.join("Library/Preferences/ByHost")
}

fn is_by_host_name(name: &str, id: &str) -> bool {
    let uuid = name
        .get(..id.len())
        .filter(|start| start.eq_ignore_ascii_case(id))
        .and_then(|_| name[id.len()..].strip_prefix('.'))
        .and_then(|rest| rest.strip_suffix(".plist"));
    uuid.is_some_and(|u| {
        u.len() == 36
            && u.char_indices().all(|(i, c)| match i {
                8 | 13 | 18 | 23 => c == '-',
                _ => c.is_ascii_hexdigit(),
            })
    })
}

/// Whether `path` is one of the places for the data of the app with this id.
fn is_data_location(path: &Path, home: &Path, id: &str) -> bool {
    if path
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return false;
    }
    data_locations(home, id).iter().any(|d| same_path(path, d))
        || (owns_data(id)
            && path.parent().is_some_and(|p| same_path(p, &by_host(home)))
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| is_by_host_name(n, id)))
}

/// Installed apps with their sizes, largest first. Deletes nothing.
pub fn list_apps(guard: &SafetyGuard, cancel: &CancelToken) -> Result<Vec<AppEntry>> {
    let mut apps = look(guard, Some(cancel))?;
    cancel.check()?;
    keep_unique_ids(&mut apps);
    apps.sort_by(|a, b| {
        b.total_size()
            .cmp(&a.total_size())
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(apps)
}

/// Installed apps without measuring them: sizes are 0 and what only a look inside can tell
/// (DLLs) is not known yet. Much faster than [`list_apps`].
pub fn find_apps(guard: &SafetyGuard) -> Result<Vec<AppEntry>> {
    look(guard, None)
}

/// Keeps the first app with each id. An id is how the app is found again, and the interface
/// cannot show a list where two rows have the same one.
fn keep_unique_ids(apps: &mut Vec<AppEntry>) {
    let mut seen = std::collections::HashSet::new();
    apps.retain(|app| seen.insert(app.id.clone()));
}

/// Lists the apps, measuring them when there is a token to stop it with.
fn look(guard: &SafetyGuard, measure: Option<&CancelToken>) -> Result<Vec<AppEntry>> {
    #[cfg(target_os = "macos")]
    return macos::look(guard, measure);
    #[cfg(windows)]
    {
        let _ = guard;
        windows::look(measure)
    }
    #[cfg(target_os = "linux")]
    {
        let _ = guard;
        linux::look(measure)
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        let _ = (guard, measure);
        Ok(Vec::new())
    }
}

fn unknown_app(id: &str) -> Error {
    Error::InvalidInput(format!(
        "no installed app has the id {id:?}: list them again"
    ))
}

/// The plan that moves an app, and its data if asked, to the trash. macOS only. When the app
/// cannot be removed the plan is empty and says why.
pub fn plan_uninstall(id: &str, include_data: bool, guard: &SafetyGuard) -> Result<CleanPlan> {
    #[cfg(target_os = "macos")]
    {
        let (path, scope) = macos::scope_for(id, guard)?;
        let scope = scope.map(|s| if include_data { s } else { s.without_data() });
        Ok(CleanPlan::uninstall(&path, scope, guard))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (id, include_data, guard);
        Err(Error::InvalidInput(
            "Spacerise only moves apps to the trash on macOS: use the system's own uninstaller"
                .into(),
        ))
    }
}

/// Uninstalls an app that Spacerise does not move to the trash itself, as its
/// [`Removal`] says, and returns the app as it was, for [`left_behind`]. There is no preview and no undo: ask the user first. The app is looked up
/// again, so only its id has to be right. [`Error::Cancelled`] when the user refuses the
/// administrator rights that Windows asks for.
pub fn start_uninstall(id: &str, guard: &SafetyGuard) -> Result<(UninstallStart, AppEntry)> {
    let app = find_apps(guard)?
        .into_iter()
        .find(|a| a.id == id)
        .ok_or_else(|| unknown_app(id))?;
    if matches!(app.removal, Removal::None | Removal::Trash) {
        return Err(Error::InvalidInput(app.reason.unwrap_or_else(|| {
            "this app has no uninstaller of the system".into()
        })));
    }
    #[cfg(windows)]
    return windows::remove(&app).map(|start| (start, app));
    #[cfg(target_os = "linux")]
    return linux::open_software_centre().map(|()| (UninstallStart::SystemPage, app));
    #[cfg(not(any(windows, target_os = "linux")))]
    Err(unknown_app(id))
}

/// The folders with data that `app` left behind, once it is gone. Empty while it is installed.
pub fn left_behind(app: &AppEntry, guard: &SafetyGuard) -> Result<Vec<PathBuf>> {
    if is_installed(&app.id, guard)? {
        return Ok(Vec::new());
    }
    let known = app.data.iter().map(|data| data.path.clone());
    let mut found: Vec<PathBuf> = known
        .filter(|path| std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()))
        .collect();
    found.extend(crate::finders::leftovers::of_app(
        &app.name,
        app.publisher.as_deref(),
    ));
    Ok(found)
}

/// Whether the app with this id is still there.
pub fn is_installed(id: &str, guard: &SafetyGuard) -> Result<bool> {
    #[cfg(windows)]
    {
        let _ = guard;
        Ok(windows::is_installed(id))
    }
    #[cfg(not(windows))]
    Ok(find_apps(guard)?.iter().any(|a| a.id == id))
}

/// Text written by an installer, made fit to show: one line, without control or
/// direction-changing characters, and not endless. `None` when nothing is left.
#[cfg(any(windows, target_os = "linux", test))]
fn clean_text(text: &str) -> Option<String> {
    let cleaned: String = text
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{61c}'
                        | '\u{200b}'
                        | '\u{200e}'
                        | '\u{200f}'
                        | '\u{2028}'..='\u{202e}'
                        | '\u{2060}'..='\u{2069}'
                        | '\u{feff}'
                )
        })
        .take(200)
        .collect();
    let cleaned = cleaned.trim();
    (!cleaned.is_empty()).then(|| cleaned.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "com.vendor.Editor";

    #[test]
    fn data_locations_never_leave_the_library() {
        let home = Path::new("/home/me");
        for id in [
            "../../Documents",
            "com.vendor/../../x",
            "com.vendor.a/b",
            "com..Editor",
            "com.vendor.",
            "..",
            "",
            "com.vendor",
            "Editor",
            "com.apple.Notes",
            "com.Apple.Notes",
            "group.com.vendor",
            "dev.spacerise.desktop",
            "com.vendor.Ed\u{2024}itor",
        ] {
            assert!(data_locations(home, id).is_empty(), "{id:?}");
        }
        let found = data_locations(home, ID);
        assert!(!found.is_empty());
        for path in found {
            assert!(path.starts_with("/home/me/Library"), "{path:?}");
            assert_eq!(path.strip_prefix(home).unwrap().components().count(), 3);
        }
    }

    #[test]
    fn only_exact_names_are_data_of_an_app() {
        let home = Path::new("/home/me");
        let is = |p: &str| is_data_location(&home.join(p), home, ID);
        assert!(is("Library/Caches/com.vendor.Editor"));
        assert!(is("Library/Preferences/com.vendor.Editor.plist"));
        let uuid = "01234567-89AB-CDEF-0123-456789ABCDEF";
        assert!(is(&format!(
            "Library/Preferences/ByHost/com.vendor.Editor.{uuid}.plist"
        )));
        for no in [
            "Library/Caches",
            "Library/Caches/com.vendor.EditorPro",
            "Library/Caches/com.vendor.Editor.Helper",
            "Library/Caches/com.vendor.Editor/inside",
            "Library/Caches/../Caches/com.vendor.Editor",
            "Library/Application Support/Editor",
            "Library/Application Support/Vendor",
            "Library/Group Containers/com.vendor.Editor",
            "Library/Group Containers/group.com.vendor.Editor",
            "Library/Preferences/ByHost/com.vendor.Editor.plist",
            "Library/Preferences/ByHost/com.vendor.Editor.Pro.plist",
            "Documents/com.vendor.Editor",
        ] {
            assert!(!is(no), "{no}");
        }
    }

    #[test]
    fn bundles_are_only_apps_in_the_app_folders() {
        let folders = [PathBuf::from("/Applications")];
        let is = |p: &str| is_app_location(Path::new(p), &folders);
        assert!(is("/Applications/Editor.app"));
        assert!(is("/Applications/Vendor/Editor.app"));
        for no in [
            "/Applications",
            "/Applications/Vendor",
            "/Applications/a/b/Editor.app",
            "/Applications/Editor.app/Contents",
            "/Applications/Editor.app/Helper.app",
            "/Users/me/Editor.app",
        ] {
            assert!(!is(no), "{no}");
        }
    }

    #[test]
    fn hostile_text_is_cleaned() {
        assert_eq!(clean_text(" Tool\r\n\u{1b}[2J "), Some("Tool[2J".into()));
        assert_eq!(clean_text("txt.\u{202e}exe"), Some("txt.exe".into()));
        assert_eq!(clean_text("\0\n \u{200b}"), None);
        assert_eq!(clean_text(&"x".repeat(5_000)).unwrap().len(), 200);
    }
}
