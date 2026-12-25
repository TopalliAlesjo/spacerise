//! Programs that start by themselves: list them, stop them now, and turn their automatic
//! start off (or back on).
//!
//! Turning a program off is always reversible and never uninstalls anything:
//! - **macOS**: LaunchAgents are disabled for this user with `launchctl disable` (no
//!   administrator rights needed; the plist is not touched) and stopped with `bootout`.
//! - **Windows**: "Run" entries and Startup-folder shortcuts are disabled the way Task
//!   Manager does it (the `StartupApproved` registry key); Store apps such as Xbox Game Bar
//!   lose their background permission (`BackgroundAccessApplications`).
//! - **Linux**: XDG autostart entries get a per-user copy with `Hidden=true`; systemd user
//!   services are disabled with `systemctl --user disable --now`.
//!
//! Items that belong to the system or the desktop are listed but cannot be changed, and
//! items installed for all users that need administrator rights say so.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod matching;
#[cfg(windows)]
mod windows;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use self::matching::{Launch, Running, in_store_package, plain_name};
use crate::rules::{Risk, glob};
use crate::{Error, Result};

/// How a program is started automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StartupKind {
    /// macOS LaunchAgent (runs in your session).
    LaunchAgent,
    /// Windows "Run" registry entry.
    RunEntry,
    /// Shortcut in the Windows Startup folder.
    StartupFolder,
    /// Windows Store app allowed to run in the background.
    BackgroundApp,
    /// Linux XDG autostart entry.
    Autostart,
    /// Linux systemd user service.
    SystemdService,
}

impl StartupKind {
    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            StartupKind::LaunchAgent => "Launch agent",
            StartupKind::RunEntry => "Starts at sign-in",
            StartupKind::StartupFolder => "Startup folder",
            StartupKind::BackgroundApp => "Background app",
            StartupKind::Autostart => "Autostart",
            StartupKind::SystemdService => "User service",
        }
    }
}

/// Why Spacerise suggests turning an item off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// Safe: not needed by most people. Review: useful to some.
    pub risk: Risk,
    /// Friendly name of the program.
    pub name: String,
    /// One sentence for the user.
    pub reason: String,
}

/// A program that starts by itself.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupItem {
    /// Stable id used to change it, `<kind>:<key>`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// How it starts.
    pub kind: StartupKind,
    /// What it runs (path or command), for display.
    pub command: String,
    /// Whether it starts automatically now.
    pub enabled: bool,
    /// Whether Spacerise can turn it off or on.
    pub can_change: bool,
    /// Why it cannot be changed, when it cannot.
    pub note: Option<String>,
    /// Whether it is running right now.
    pub running: bool,
    /// Memory used by its processes right now, in bytes.
    pub memory: u64,
    /// Process ids that certainly belong to it.
    pub pids: Vec<u32>,
    /// A program with the same name is running, but it may be another one (for example, a
    /// different Python script), so Spacerise does not stop it.
    pub uncertain: bool,
    /// Suggestion to turn it off, for programs most people do not need running.
    pub suggestion: Option<Suggestion>,
    /// Executable file name (lowercase, no `.exe`), for suggestions.
    #[serde(skip)]
    pub(crate) exe_name: Option<String>,
    /// The exact program it runs, used to find its processes.
    #[serde(skip)]
    pub(crate) launch: Option<Launch>,
    /// File the item comes from (plist, `.desktop` file, shortcut), when there is one.
    #[serde(skip)]
    pub(crate) source: Option<PathBuf>,
}

impl StartupItem {
    /// A new item with the fields every platform fills in.
    #[cfg_attr(
        not(any(target_os = "macos", windows, target_os = "linux")),
        allow(dead_code)
    )]
    pub(crate) fn new(
        id: String,
        name: String,
        kind: StartupKind,
        command: String,
        enabled: bool,
    ) -> Self {
        StartupItem {
            exe_name: exe_name(&command),
            launch: Launch::from_command(&command, cfg!(windows)),
            id,
            name,
            kind,
            command,
            enabled,
            can_change: true,
            note: None,
            running: false,
            memory: 0,
            pids: Vec::new(),
            uncertain: false,
            suggestion: None,
            source: None,
        }
    }

    /// Whether `process` certainly belongs to this item.
    fn owns(&self, process: &Running) -> bool {
        if self.kind == StartupKind::BackgroundApp {
            return self.exe_name.as_ref() == Some(&process.name)
                && process
                    .exe
                    .as_ref()
                    .is_some_and(|exe| in_store_package(exe, self.key()));
        }
        self.launch.as_ref().is_some_and(|l| l.runs(process))
    }

    /// Fills in what is running. Pids reported by the system's own service manager are kept.
    fn find_processes(&mut self, processes: &[Running]) {
        // systemd knows whether its own services run: names are never compared for them.
        if !self.running && self.kind != StartupKind::SystemdService {
            self.pids = processes
                .iter()
                .filter(|p| self.owns(p))
                .map(|p| p.pid)
                .collect();
            self.running = !self.pids.is_empty();
            self.uncertain = !self.running
                && self
                    .exe_name
                    .as_ref()
                    .is_some_and(|name| processes.iter().any(|p| &p.name == name));
        }
        self.memory = processes
            .iter()
            .filter(|p| self.pids.contains(&p.pid))
            .map(|p| p.memory)
            .sum();
    }

    /// The part of the id after `<kind>:`.
    pub(crate) fn key(&self) -> &str {
        self.id.split_once(':').map_or(self.id.as_str(), |(_, k)| k)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct KnownApp {
    os: String,
    name: String,
    #[serde(rename = "match")]
    patterns: Vec<String>,
    risk: Risk,
    reason: String,
}

#[derive(Debug, Deserialize)]
struct KnownFile {
    app: Vec<KnownApp>,
}

const KNOWN: &str = include_str!("../../rules/startup.toml");

fn this_os() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else {
        "linux"
    }
}

fn known_apps(os: &str) -> Vec<KnownApp> {
    toml::from_str::<KnownFile>(KNOWN)
        .map(|f| f.app)
        .unwrap_or_default()
        .into_iter()
        .filter(|a| a.os == os || a.os == "all")
        .collect()
}

/// Case-insensitive wildcard match on any of the item's names.
fn matches_any(pattern: &str, candidates: &[&str]) -> bool {
    let pattern = pattern.to_lowercase();
    candidates
        .iter()
        .any(|c| glob::matches(&pattern, &c.to_lowercase()))
}

/// The suggestion for an item, from the known list for `os`.
pub fn suggest(os: &str, candidates: &[&str]) -> Option<Suggestion> {
    known_apps(os)
        .into_iter()
        .find(|app| app.patterns.iter().any(|p| matches_any(p, candidates)))
        .map(|app| Suggestion {
            risk: app.risk,
            name: app.name,
            reason: app.reason,
        })
}

/// Desktop and system components: listed, never changed (case-insensitive patterns).
const PROTECTED: &[&str] = &[
    // macOS
    "com.apple.*",
    // Windows
    "SecurityHealth*",
    "Windows Defender*",
    "Microsoft.Windows.*",
    "Microsoft.SecHealthUI*",
    "Microsoft.WindowsStore*",
    "Microsoft.DesktopAppInstaller*",
    "ctfmon*",
    "RtkAudUService*",
    "IgfxTray*",
    // Linux desktops
    "gnome-keyring*",
    "org.gnome.SettingsDaemon*",
    "gsd-*",
    "at-spi*",
    "xdg-user-dirs*",
    "xdg-desktop-portal*",
    "pipewire*",
    "wireplumber*",
    "pulseaudio*",
    "dbus*",
    "polkit*",
    "gvfs*",
    "geoclue*",
    "snap-userd*",
    "kdeconnect*",
    "plasma*",
    "kwin*",
    "org.kde.*",
    "xfce4-*",
    "xfsettingsd*",
    "nm-applet*",
    "blueman*",
    "print-applet*",
    "spice-vdagent*",
    "gnome-shell*",
    "gnome-session*",
    "ibus*",
    "fcitx*",
];

/// Whether an item belongs to the system or the desktop.
pub fn is_protected(candidates: &[&str]) -> bool {
    PROTECTED.iter().any(|p| matches_any(p, candidates))
}

/// The file name of an executable or command, lowercase and without `.exe`.
pub fn exe_name(command: &str) -> Option<String> {
    let command = command.trim();
    // Quoted path: "C:\Program Files\App\app.exe" --flag
    let path = if let Some(rest) = command.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest)
    } else if let Some(end) = unquoted_exe_end(command) {
        // Windows also accepts unquoted paths with spaces: C:\Program Files\App\app.exe -s
        &command[..end]
    } else {
        command.split_whitespace().next().unwrap_or(command)
    };
    let name = path.rsplit(['/', '\\']).next()?.to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
    (!name.is_empty()).then_some(name)
}

/// End of an unquoted absolute Windows path to an `.exe` that may contain spaces.
fn unquoted_exe_end(command: &str) -> Option<usize> {
    let first = command.split_whitespace().next()?;
    let absolute = command.as_bytes().get(1) == Some(&b':') || command.starts_with(['\\', '%']);
    if !absolute || first.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    // ASCII lower-casing keeps byte offsets valid.
    command.to_ascii_lowercase().find(".exe").map(|i| i + 4)
}

/// Running processes that a startup item may own.
///
/// Only the current user's processes are listed, never system ones or Spacerise itself, so
/// "Stop now" can only reach what this user started.
fn running_processes() -> Vec<Running> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};
    let kind = ProcessRefreshKind::nothing()
        .with_memory()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_cmd(UpdateKind::OnlyIfNotSet)
        .with_user(UpdateKind::OnlyIfNotSet)
        .without_tasks();
    let Ok(mut sys) = System::new_with_specifics(RefreshKind::nothing().with_processes(kind))
    else {
        return Vec::new();
    };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    let me = sysinfo::get_current_pid()
        .ok()
        .and_then(|pid| sys.process(pid))
        .and_then(|p| p.user_id().cloned());
    let lineage = crate::memory::own_lineage(&sys);
    sys.processes()
        .iter()
        .filter(|(pid, process)| {
            let owned = matches!((&me, process.user_id()), (Some(me), Some(owner)) if me == owner);
            owned
                && !lineage.contains(pid)
                && !crate::memory::is_protected(&process.name().to_string_lossy())
        })
        .map(|(pid, process)| Running {
            pid: pid.as_u32(),
            memory: process.memory(),
            exe: process.exe().map(Path::to_path_buf),
            name: plain_name(process.exe().unwrap_or(Path::new(process.name()))),
            command: process
                .cmd()
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect(),
        })
        .collect()
}

/// Every program that starts by itself on this computer, suggested ones first.
pub fn list_startup_items() -> Vec<StartupItem> {
    #[cfg(target_os = "macos")]
    let mut items = macos::list();
    #[cfg(windows)]
    let mut items = windows::list();
    #[cfg(target_os = "linux")]
    let mut items = linux::list();
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    let mut items: Vec<StartupItem> = Vec::new();

    // Two files can describe the same service: the system uses one of them.
    let mut seen = std::collections::HashSet::new();
    items.retain(|item| seen.insert(item.id.clone()));

    let processes = running_processes();
    for item in &mut items {
        item.find_processes(&processes);
        let key = item.key().to_string();
        let exe = item.exe_name.clone().unwrap_or_default();
        let candidates = [key.as_str(), item.name.as_str(), exe.as_str()];
        if is_protected(&candidates) {
            item.can_change = false;
            item.note.get_or_insert_with(|| "Part of the system".into());
        } else {
            item.suggestion = suggest(this_os(), &candidates);
        }
    }
    items.sort_by(|a, b| {
        let rank = |i: &StartupItem| match (&i.suggestion, i.enabled) {
            (Some(s), true) if s.risk == Risk::Safe => 0,
            (Some(_), true) => 1,
            (None, true) => 2,
            _ => 3,
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| b.memory.cmp(&a.memory))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    items
}

fn find(id: &str) -> Result<StartupItem> {
    list_startup_items()
        .into_iter()
        .find(|i| i.id == id)
        .ok_or_else(|| Error::InvalidInput(format!("{id} is no longer a startup item")))
}

/// Turns an item's automatic start on or off. With `stop_now`, a disabled item is also
/// stopped if it is running, and a loaded launch agent is unloaded even if it is not.
pub fn set_enabled(id: &str, enabled: bool, stop_now: bool) -> Result<StartupItem> {
    let item = find(id)?;
    if !item.can_change {
        return Err(Error::InvalidInput(format!(
            "{} cannot be changed from Spacerise: {}",
            item.name,
            item.note.as_deref().unwrap_or("protected")
        )));
    }
    #[cfg(target_os = "macos")]
    macos::set_enabled(&item, enabled, stop_now)?;
    #[cfg(windows)]
    windows::set_enabled(&item, enabled)?;
    #[cfg(target_os = "linux")]
    linux::set_enabled(&item, enabled)?;
    if !enabled && stop_now && item.running {
        stop_item(&item)?;
    }
    find(id).or(Ok(StartupItem {
        enabled,
        running: false,
        ..item
    }))
}

/// Stops a startup item's processes now (it may start again at the next sign-in unless it
/// is also turned off).
pub fn stop(id: &str) -> Result<()> {
    let item = find(id)?;
    if !item.can_change {
        return Err(Error::InvalidInput(format!(
            "{} cannot be stopped from Spacerise",
            item.name
        )));
    }
    stop_item(&item)
}

fn stop_item(item: &StartupItem) -> Result<()> {
    #[cfg(target_os = "macos")]
    if item.kind == StartupKind::LaunchAgent && macos::stop(item).is_ok() {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    if item.kind == StartupKind::SystemdService {
        return linux::stop(item);
    }
    if item.uncertain {
        return Err(Error::InvalidInput(format!(
            "nothing was stopped: a program like {} is running, but Spacerise cannot tell for sure that it is this one",
            item.name
        )));
    }
    crate::memory::stop_processes(&item.pids, &item.name)
}

/// Spacerise's own per-user folder for autostart overrides and similar (Linux).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn xdg_config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| crate::paths::home_dir().map(|h| h.join(".config")))
}

/// Display name for a program from its path: the `.app` bundle on macOS, else the file name.
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
fn display_name(command: &str, fallback: &str) -> String {
    let path = Path::new(command);
    if let Some(app) = path
        .components()
        .filter_map(|c| c.as_os_str().to_str())
        .find_map(|c| c.strip_suffix(".app"))
    {
        return app.to_string();
    }
    fallback.to_string()
}

// ── Parsers shared with tests (platform independent) ───────────────────────────

/// Parses `launchctl print-disabled gui/<uid>`: label → disabled.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn parse_launchctl_disabled(output: &str) -> HashMap<String, bool> {
    output
        .lines()
        .filter_map(|line| {
            let (label, value) = line.trim().split_once("=>")?;
            let label = label.trim().trim_matches('"').to_string();
            let disabled = match value.trim() {
                "disabled" | "true" => true,
                "enabled" | "false" => false,
                _ => return None,
            };
            Some((label, disabled))
        })
        .collect()
}

/// Parses `launchctl list`: label → pid (only running ones).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn parse_launchctl_list(output: &str) -> HashMap<String, u32> {
    output
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let pid = parts.next()?.trim().parse::<u32>().ok()?;
            let _status = parts.next()?;
            let label = parts.next()?.trim().to_string();
            Some((label, pid))
        })
        .collect()
}

/// Parses `systemctl list-unit-files` (name and state): unit → enabled. Templates are left
/// out.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_unit_files(output: &str) -> Vec<(String, bool)> {
    output
        .lines()
        .filter_map(|line| {
            let mut columns = line.split_whitespace();
            let unit = columns.next().filter(|u| !u.contains('@'))?;
            let enabled = match columns.next()? {
                "enabled" => true,
                "disabled" => false,
                _ => return None,
            };
            Some((unit.to_string(), enabled))
        })
        .collect()
}

/// Parses `systemctl show --property=Id,MainPID` for several units: unit → main process.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_main_pids(output: &str) -> HashMap<String, u32> {
    output
        .split("\n\n")
        .filter_map(|block| {
            let value = |key: &str| {
                block
                    .lines()
                    .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            };
            let pid = value("MainPID")?.parse().ok().filter(|p| *p != 0)?;
            Some((value("Id")?.to_string(), pid))
        })
        .collect()
}

/// Whether a Windows `StartupApproved` value marks the entry disabled (odd first byte:
/// 0x03 / 0x07 disabled, 0x02 / 0x06 enabled).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn startup_approved_disabled(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|b| b & 1 == 1)
}

/// A parsed `.desktop` autostart entry.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) struct DesktopEntry {
    pub name: Option<String>,
    pub exec: Option<String>,
    pub hidden: bool,
    pub gnome_enabled: bool,
}

/// Parses the `[Desktop Entry]` group of a `.desktop` file.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn parse_desktop_entry(text: &str) -> DesktopEntry {
    let mut entry = DesktopEntry {
        name: None,
        exec: None,
        hidden: false,
        gnome_enabled: true,
    };
    let mut in_group = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
            continue;
        }
        if !in_group {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Name" => entry.name = Some(value.to_string()),
            "Exec" => entry.exec = Some(value.to_string()),
            "Hidden" => entry.hidden = value.eq_ignore_ascii_case("true"),
            "X-GNOME-Autostart-enabled" => {
                entry.gnome_enabled = !value.eq_ignore_ascii_case("false")
            }
            _ => {}
        }
    }
    entry
}

/// Returns `text` with `Hidden=<hidden>` set in its `[Desktop Entry]` group. An entry that is
/// shown again must not stay off for GNOME either.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn set_desktop_hidden(text: &str, hidden: bool) -> String {
    let value = if hidden { "true" } else { "false" };
    let mut out = Vec::new();
    let mut in_group = false;
    let mut done = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if in_group && !done {
                out.push(format!("Hidden={value}"));
                done = true;
            }
            in_group = trimmed == "[Desktop Entry]";
            out.push(line.to_string());
            continue;
        }
        match trimmed.split_once('=').map(|(k, _)| k.trim()) {
            Some("Hidden") if in_group => {
                out.push(format!("Hidden={value}"));
                done = true;
            }
            Some(key @ "X-GNOME-Autostart-enabled") if in_group && !hidden => {
                out.push(format!("{key}=true"));
            }
            _ => out.push(line.to_string()),
        }
    }
    if !done {
        if !text.contains("[Desktop Entry]") {
            out.insert(0, "[Desktop Entry]".to_string());
        }
        // The group ran to the end of the file.
        out.push(format!("Hidden={value}"));
    }
    let mut result = out.join("\n");
    result.push('\n');
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_list_parses_and_suggests_by_os() {
        assert!(toml::from_str::<KnownFile>(KNOWN).is_ok());
        let bar = suggest("windows", &["Microsoft.XboxGamingOverlay_8wekyb3d8bbwe"]).unwrap();
        assert_eq!(bar.name, "Xbox Game Bar");
        assert_eq!(bar.risk, Risk::Safe);
        assert_eq!(
            suggest("windows", &["Microsoft.WindowsCalculator_8wekyb3d8bbwe"])
                .unwrap()
                .name,
            "Calculator"
        );
        // Case-insensitive, and "all" entries apply everywhere.
        assert_eq!(
            suggest("macos", &["COM.SPOTIFY.WEBHELPER"]).unwrap().name,
            "Spotify"
        );
        assert_eq!(suggest("linux", &["steam"]).unwrap().name, "Steam");
        // OS-specific entries do not leak to other systems.
        assert!(suggest("macos", &["Microsoft.XboxGamingOverlay_8wekyb3d8bbwe"]).is_none());
        assert!(suggest("windows", &["some-random-tool"]).is_none());
    }

    #[test]
    fn system_components_are_protected() {
        assert!(is_protected(&["com.apple.Safari.SafeBrowsing"]));
        assert!(is_protected(&["SecurityHealth"]));
        assert!(is_protected(&["pipewire.service"]));
        assert!(is_protected(&["org.gnome.SettingsDaemon.Power.desktop"]));
        assert!(!is_protected(&["com.spotify.webhelper"]));
    }

    #[test]
    fn executable_names_from_commands() {
        assert_eq!(
            exe_name(r#""C:\Program Files\Spotify\Spotify.exe" --autostart"#).as_deref(),
            Some("spotify")
        );
        assert_eq!(
            exe_name("/usr/bin/discord --start-minimized").as_deref(),
            Some("discord")
        );
        assert_eq!(exe_name("steam").as_deref(), Some("steam"));
        // Unquoted paths with spaces, which Windows accepts.
        assert_eq!(
            exe_name(r"C:\Program Files\Foo App\foo.exe /min").as_deref(),
            Some("foo")
        );
        assert_eq!(exe_name(r"C:\Tools\bar.EXE -q").as_deref(), Some("bar"));
        // Not an absolute path: the first word is the program.
        assert_eq!(exe_name("cmd /c start foo.exe").as_deref(), Some("cmd"));
        assert_eq!(exe_name("").as_deref(), None);
    }

    #[test]
    fn parses_launchctl_output() {
        let disabled = parse_launchctl_disabled(
            "disabled services = {\n\t\"com.foo.agent\" => disabled\n\t\"com.bar.agent\" => enabled\n\t\"com.baz\" => true\n}\n",
        );
        assert_eq!(disabled.get("com.foo.agent"), Some(&true));
        assert_eq!(disabled.get("com.bar.agent"), Some(&false));
        assert_eq!(disabled.get("com.baz"), Some(&true));
        let list =
            parse_launchctl_list("PID\tStatus\tLabel\n123\t0\tcom.foo.agent\n-\t0\tcom.idle\n");
        assert_eq!(list.get("com.foo.agent"), Some(&123));
        assert!(!list.contains_key("com.idle"));
    }

    #[test]
    fn parses_systemctl_output() {
        // Older versions print two columns, newer ones add the vendor preset.
        let units = parse_unit_files(
            "syncthing.service enabled enabled\nmpd.service disabled enabled\nfoo.service disabled\nx@.service enabled enabled\ny.service static -\n",
        );
        assert_eq!(
            units,
            vec![
                ("syncthing.service".to_string(), true),
                ("mpd.service".to_string(), false),
                ("foo.service".to_string(), false),
            ]
        );
        let pids =
            parse_main_pids("MainPID=42\nId=syncthing.service\n\nMainPID=0\nId=mpd.service\n");
        assert_eq!(pids.get("syncthing.service"), Some(&42));
        assert_eq!(pids.len(), 1);
    }

    fn item(command: &str) -> StartupItem {
        StartupItem::new(
            "run-user:x".into(),
            "x".into(),
            StartupKind::RunEntry,
            command.into(),
            true,
        )
    }

    #[test]
    fn same_name_elsewhere_is_uncertain_and_never_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("python3");
        std::fs::write(&path, "").unwrap();
        let mut entry = item(&format!("\"{}\" sync.py", path.display()));
        let other = Running {
            pid: 4_000_000,
            memory: 7,
            exe: Some(path.clone()),
            name: "python3".into(),
            command: vec!["python3".into(), "work.py".into()],
        };
        entry.find_processes(std::slice::from_ref(&other));
        assert!(!entry.running && entry.pids.is_empty() && entry.uncertain);
        assert_eq!(entry.memory, 0);
        let err = stop_item(&entry).unwrap_err().to_string();
        assert!(err.contains("nothing was stopped"), "{err}");

        let mut mine = other;
        mine.command[1] = "sync.py".into();
        entry.find_processes(&[mine]);
        assert!(entry.running && !entry.uncertain);
        assert_eq!((entry.pids.as_slice(), entry.memory), (&[4_000_000][..], 7));
    }

    #[cfg(unix)]
    #[test]
    fn only_the_exact_command_is_found_among_real_processes() {
        // Two interpreters with the same name, running different things.
        let run = |seconds: &str| {
            std::process::Command::new("/bin/sleep")
                .arg(seconds)
                .spawn()
                .unwrap()
        };
        // The number of this process keeps apart two test runs at the same time.
        let unique = std::process::id();
        let (mut mine, mut other) = (run(&format!("61.{unique}")), run(&format!("62.{unique}")));
        let mut entry = item(&format!("/bin/sleep 61.{unique}"));
        // A process may need a moment to become the new program.
        for _ in 0..50 {
            entry.running = false;
            entry.find_processes(&running_processes());
            if entry.running {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let pids = entry.pids.clone();
        for child in [&mut mine, &mut other] {
            child.kill().unwrap();
            child.wait().unwrap();
        }
        assert_eq!(pids, vec![mine.id()]);
    }

    #[test]
    fn startup_approved_flags() {
        assert!(!startup_approved_disabled(&[2, 0, 0, 0]));
        assert!(!startup_approved_disabled(&[6, 0]));
        assert!(startup_approved_disabled(&[3, 0, 0, 0]));
        assert!(startup_approved_disabled(&[7]));
        assert!(!startup_approved_disabled(&[]));
    }

    #[test]
    fn desktop_entries_parse_and_hide() {
        let text = "[Desktop Entry]\nName=Discord\nExec=/usr/bin/discord\nX-GNOME-Autostart-enabled=true\n\n[Desktop Action New]\nName=Other\n";
        let entry = parse_desktop_entry(text);
        assert_eq!(entry.name.as_deref(), Some("Discord"));
        assert!(!entry.hidden && entry.gnome_enabled);
        let hidden = set_desktop_hidden(text, true);
        assert!(parse_desktop_entry(&hidden).hidden);
        // The other group is untouched and Hidden lands in the right group.
        assert!(hidden.contains("[Desktop Action New]\nName=Other"));
        let shown = set_desktop_hidden(&hidden, false);
        assert!(!parse_desktop_entry(&shown).hidden);
        assert_eq!(shown.matches("Hidden=").count(), 1);
        assert!(
            !parse_desktop_entry(
                "[Desktop Entry]
X-GNOME-Autostart-enabled=false
"
            )
            .gnome_enabled
        );
    }

    #[test]
    fn enabling_also_turns_the_gnome_switch_on() {
        let text = "[Desktop Entry]\nX-GNOME-Autostart-enabled=false\n\n[Other]\nX-GNOME-Autostart-enabled=false\n";
        let shown = set_desktop_hidden(text, false);
        let entry = parse_desktop_entry(&shown);
        assert!(entry.gnome_enabled && !entry.hidden, "{shown}");
        assert!(shown.ends_with("[Other]\nX-GNOME-Autostart-enabled=false\n"));
        // Turning it off leaves the key alone, and it is never added.
        assert!(!parse_desktop_entry(&set_desktop_hidden(text, true)).gnome_enabled);
        assert!(!set_desktop_hidden("[Desktop Entry]\nName=A\n", false).contains("GNOME"));
    }

    #[test]
    fn listing_does_not_panic() {
        let items = list_startup_items();
        for item in &items {
            assert!(item.id.contains(':'), "{}", item.id);
        }
    }
}
