//! Memory (RAM): how much is used, which apps use it, and quitting an app gracefully.
//!
//! Spacerise does not "clean" RAM: operating systems deliberately use free memory as a
//! cache, and tools that "purge" it either need administrator rights or just make the next
//! seconds slower. What really frees memory is quitting apps you are not using, so that is
//! what this module offers. Quitting is always *graceful*: the app is asked to quit, just as
//! if you chose Quit in its menu, so it can ask to save your work. Spacerise never
//! force-quits, never touches system processes and never touches other users' processes.

use std::collections::HashMap;
use std::path::{Component, Path};
#[cfg(any(target_os = "macos", windows))]
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sysinfo::{
    MemoryRefreshKind, Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind,
};

use crate::{Error, Result};

/// RAM and swap totals, in bytes.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStatus {
    /// Installed RAM.
    pub total: u64,
    /// RAM in use.
    pub used: u64,
    /// RAM available to apps without swapping.
    pub available: u64,
    /// Swap space.
    pub swap_total: u64,
    /// Swap in use.
    pub swap_used: u64,
}

/// Memory used by one app (all its processes together).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMemory {
    /// Display name ("Google Chrome", "code", "firefox").
    pub name: String,
    /// Resident memory of all its processes, in bytes (shared pages may be counted more
    /// than once, so this is an upper bound).
    pub memory: u64,
    /// Process ids.
    pub pids: Vec<u32>,
    /// A background process rather than an app with windows (macOS: not inside a `.app`).
    pub background: bool,
    /// Whether Spacerise can ask this app to quit (like choosing Quit in its menu).
    pub can_quit: bool,
    /// Whether Spacerise can stop its processes (SIGTERM; on Windows a close request, then
    /// a forced stop for processes without a window). Used for background processes.
    pub can_stop: bool,
    /// Why it cannot be quit from here, when it cannot.
    pub note: Option<String>,
}

/// Result of [`memory_report`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryReport {
    /// RAM and swap totals.
    pub status: MemoryStatus,
    /// Apps using the most memory, largest first.
    pub apps: Vec<AppMemory>,
    /// Memory of all the apps not listed.
    pub other_memory: u64,
    /// Whether quitting apps is supported on this OS.
    pub quit_supported: bool,
}

/// What the user asked to quit. Checked again against the live process list.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuitRequest {
    /// App name, as shown in the report.
    pub name: String,
    /// Process ids, as shown in the report.
    pub pids: Vec<u32>,
}

/// Processes that keep the desktop running. Never offered for quitting.
const PROTECTED: &[&str] = &[
    // macOS
    "kernel_task",
    "launchd",
    "WindowServer",
    "loginwindow",
    "Dock",
    "Finder",
    "SystemUIServer",
    "ControlCenter",
    "NotificationCenter",
    "Spotlight",
    "mds",
    "mds_stores",
    "coreaudiod",
    "cfprefsd",
    "UserEventAgent",
    "Window Manager",
    // Windows
    "System",
    "Registry",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "services",
    "lsass",
    "svchost",
    "dwm",
    "explorer",
    "fontdrvhost",
    "sihost",
    "ctfmon",
    "MsMpEng",
    "SearchHost",
    "StartMenuExperienceHost",
    "ShellExperienceHost",
    "RuntimeBroker",
    "TextInputHost",
    // Linux
    "systemd",
    "init",
    "Xorg",
    "Xwayland",
    "gnome-shell",
    "plasmashell",
    "kwin_x11",
    "kwin_wayland",
    "pipewire",
    "pipewire-pulse",
    "wireplumber",
    "pulseaudio",
    "dbus-daemon",
    "dbus-broker",
    "gdm",
    "sddm",
    "lightdm",
    "gnome-session-binary",
    "xdg-desktop-portal",
    // Spacerise itself
    "Spacerise",
    "spacerise-app",
    "spacerise",
];

/// Whether an app name belongs to the desktop itself (case-insensitive).
pub fn is_protected(name: &str) -> bool {
    PROTECTED.iter().any(|p| p.eq_ignore_ascii_case(name))
}

/// Whether an executable lives inside a macOS app bundle (an app with a user interface).
pub fn in_app_bundle(exe: Option<&Path>) -> bool {
    exe.is_some_and(|exe| {
        exe.components().any(
            |c| matches!(c, Component::Normal(part) if part.to_string_lossy().ends_with(".app")),
        )
    })
}

/// The app a process belongs to: on macOS the outermost `.app` bundle of its executable
/// (so "Google Chrome Helper (Renderer)" counts as "Google Chrome"); elsewhere the
/// executable name without `.exe`.
pub fn app_name(process_name: &str, exe: Option<&Path>) -> String {
    if let Some(exe) = exe {
        for component in exe.components() {
            if let Component::Normal(part) = component {
                let part = part.to_string_lossy();
                if let Some(app) = part.strip_suffix(".app") {
                    return app.to_string();
                }
            }
        }
        if let Some(stem) = exe.file_name() {
            let stem = stem.to_string_lossy();
            let stem = stem.strip_suffix(".exe").unwrap_or(&stem);
            if !stem.is_empty() {
                return stem.to_string();
            }
        }
    }
    process_name
        .strip_suffix(".exe")
        .unwrap_or(process_name)
        .to_string()
}

fn load_system() -> Option<System> {
    let processes = ProcessRefreshKind::nothing()
        .with_memory()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_user(UpdateKind::OnlyIfNotSet)
        .without_tasks();
    let mut sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_memory(MemoryRefreshKind::everything())
            .with_processes(processes),
    )
    .ok()?;
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, processes);
    Some(sys)
}

/// The pids of this process and its parents (the terminal or launcher that started it).
pub(crate) fn own_lineage(sys: &System) -> Vec<Pid> {
    let mut lineage = Vec::new();
    let mut current = sysinfo::get_current_pid().ok();
    while let Some(pid) = current {
        if lineage.contains(&pid) {
            break;
        }
        lineage.push(pid);
        current = sys.process(pid).and_then(|p| p.parent());
    }
    lineage
}

/// Whether quitting apps is supported on this OS (macOS and Windows).
pub fn quit_supported() -> bool {
    cfg!(any(target_os = "macos", windows))
}

/// Memory totals and the `limit` apps using the most memory.
pub fn memory_report(limit: usize) -> MemoryReport {
    let Some(sys) = load_system() else {
        return MemoryReport {
            status: MemoryStatus::default(),
            apps: Vec::new(),
            other_memory: 0,
            quit_supported: quit_supported(),
        };
    };
    let status = MemoryStatus {
        total: sys.total_memory(),
        used: sys.used_memory(),
        available: sys.available_memory(),
        swap_total: sys.total_swap(),
        swap_used: sys.used_swap(),
    };
    let me = sysinfo::get_current_pid()
        .ok()
        .and_then(|pid| sys.process(pid))
        .and_then(|p| p.user_id().cloned());
    let lineage = own_lineage(&sys);

    let mut groups: HashMap<String, AppMemory> = HashMap::new();
    for (pid, process) in sys.processes() {
        let name = app_name(&process.name().to_string_lossy(), process.exe());
        let owned = match (&me, process.user_id()) {
            (Some(me), Some(owner)) => me == owner,
            _ => false,
        };
        let entry = groups.entry(name.clone()).or_insert_with(|| AppMemory {
            name: name.clone(),
            memory: 0,
            pids: Vec::new(),
            background: cfg!(target_os = "macos"),
            can_quit: true,
            can_stop: true,
            note: None,
        });
        if in_app_bundle(process.exe()) {
            entry.background = false;
        }
        entry.memory += process.memory();
        entry.pids.push(pid.as_u32());
        let hard = if is_protected(&name) {
            Some("Part of the system")
        } else if !owned {
            Some("System process or another user's")
        } else if lineage.contains(pid) {
            Some("Running Spacerise")
        } else {
            None
        };
        if hard.is_some() {
            entry.can_stop = false;
        }
        let note = if hard.is_some() {
            hard
        } else if !quit_supported() {
            Some("Quit it from the app or your system monitor")
        } else {
            None
        };
        if let Some(note) = note {
            entry.can_quit = false;
            entry.note.get_or_insert_with(|| note.to_string());
        }
    }
    let mut apps: Vec<AppMemory> = groups.into_values().filter(|a| a.memory > 0).collect();
    for app in &mut apps {
        // macOS only quits apps (Apple Events); background processes have no Quit.
        if app.background && app.can_quit {
            app.can_quit = false;
            app.note = Some("Background process".into());
        }
    }
    apps.sort_by(|a, b| b.memory.cmp(&a.memory).then_with(|| a.name.cmp(&b.name)));
    let other_memory = apps.iter().skip(limit).map(|a| a.memory).sum();
    apps.truncate(limit);
    for app in &mut apps {
        app.pids.sort_unstable();
    }
    MemoryReport {
        status,
        apps,
        other_memory,
        quit_supported: quit_supported(),
    }
}

/// Asks an app to quit, gracefully: it can still ask to save work, or refuse.
///
/// The request is checked again against the live process list: the app must still exist,
/// still be quittable, and the pids must still belong to it.
pub fn quit_app(request: &QuitRequest) -> Result<()> {
    if !quit_supported() {
        return Err(Error::InvalidInput(
            "quitting apps is only supported on macOS and Windows".into(),
        ));
    }
    let report = memory_report(usize::MAX);
    let app = report
        .apps
        .iter()
        .find(|a| a.name == request.name)
        .ok_or_else(|| Error::InvalidInput(format!("{} is not running", request.name)))?;
    if !app.can_quit {
        return Err(Error::InvalidInput(format!(
            "{} cannot be quit from Spacerise: {}",
            app.name,
            app.note.as_deref().unwrap_or("protected")
        )));
    }
    let pids: Vec<u32> = request
        .pids
        .iter()
        .copied()
        .filter(|p| app.pids.contains(p))
        .collect();
    if pids.is_empty() {
        return Err(Error::InvalidInput(format!(
            "{} is no longer running",
            app.name
        )));
    }
    graceful_quit(&app.name, &pids)
}

/// Stops a background process (or an app on Linux, where there is no graceful quit). The
/// request is checked again against the live process list, like [`quit_app`].
pub fn stop_app(request: &QuitRequest) -> Result<()> {
    let report = memory_report(usize::MAX);
    let app = report
        .apps
        .iter()
        .find(|a| a.name == request.name)
        .ok_or_else(|| Error::InvalidInput(format!("{} is not running", request.name)))?;
    if !app.can_stop {
        return Err(Error::InvalidInput(format!(
            "{} cannot be stopped from Spacerise: {}",
            app.name,
            app.note.as_deref().unwrap_or("protected")
        )));
    }
    let pids: Vec<u32> = request
        .pids
        .iter()
        .copied()
        .filter(|p| app.pids.contains(p))
        .collect();
    stop_processes(&pids, &app.name)
}

/// macOS: the same Apple Event as choosing Quit in the app's menu. The name is passed as an
/// argument to the script, never pasted into it.
#[cfg(target_os = "macos")]
fn graceful_quit(name: &str, _pids: &[u32]) -> Result<()> {
    let out = crate::process::run(
        Path::new("/usr/bin/osascript"),
        &[
            "-e",
            "on run argv",
            "-e",
            "tell application (item 1 of argv) to quit",
            "-e",
            "end run",
            name,
        ],
        Duration::from_secs(60),
    )?;
    if out.success {
        Ok(())
    } else {
        Err(Error::Tool {
            tool: "osascript".into(),
            message: out.stderr.trim().to_string(),
        })
    }
}

/// Windows: `taskkill` without `/F` sends the app a close request (like clicking its X),
/// so it can ask to save. Processes without a window ignore it.
#[cfg(windows)]
fn graceful_quit(_name: &str, pids: &[u32]) -> Result<()> {
    let program = crate::process::find_program("taskkill")
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows\System32\taskkill.exe"));
    let pid_args: Vec<String> = pids
        .iter()
        .flat_map(|p| ["/PID".to_string(), p.to_string()])
        .collect();
    let args: Vec<&str> = pid_args.iter().map(String::as_str).collect();
    let out = crate::process::run(&program, &args, Duration::from_secs(60))?;
    if out.success {
        Ok(())
    } else {
        Err(Error::Tool {
            tool: "taskkill".into(),
            message: out.stderr.trim().to_string(),
        })
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn graceful_quit(_name: &str, _pids: &[u32]) -> Result<()> {
    Err(Error::InvalidInput(
        "quitting apps is only supported on macOS and Windows".into(),
    ))
}

/// Stops processes now. On macOS and Linux they get SIGTERM, which lets them close cleanly.
/// On Windows they are first asked to close; a process with no window cannot be asked, so
/// it is ended. Only processes of the current user can be stopped.
pub fn stop_processes(pids: &[u32], name: &str) -> Result<()> {
    if pids.is_empty() {
        return Err(Error::InvalidInput(format!("{name} is not running")));
    }
    #[cfg(unix)]
    {
        use sysinfo::{Pid, ProcessesToUpdate, Signal, System};
        let Ok(mut sys) = System::new() else {
            return Err(Error::InvalidInput("cannot read processes".into()));
        };
        let list: Vec<Pid> = pids.iter().map(|p| Pid::from_u32(*p)).collect();
        sys.refresh_processes(ProcessesToUpdate::Some(&list), true);
        let mut stopped = 0;
        for pid in &list {
            if let Some(process) = sys.process(*pid)
                && process.kill_with(Signal::Term).unwrap_or(false)
            {
                stopped += 1;
            }
        }
        if stopped == 0 {
            return Err(Error::InvalidInput(format!("{name} could not be stopped")));
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        let program = crate::process::find_program("taskkill")
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows\System32\taskkill.exe"));
        // One process at a time: a process with a window gets a close request (and can still
        // ask to save); only one that has no window to ask, so refuses that request, is
        // ended. Forcing them all together would also end windows that were closing.
        let mut stopped = 0;
        let mut last_error = String::new();
        for pid in pids {
            let pid = pid.to_string();
            let out = crate::process::run(&program, &["/PID", &pid], Duration::from_secs(30))?;
            if out.success {
                stopped += 1;
                continue;
            }
            let out =
                crate::process::run(&program, &["/F", "/PID", &pid], Duration::from_secs(30))?;
            if out.success {
                stopped += 1;
            } else {
                last_error = out.stderr.trim().to_string();
            }
        }
        if stopped > 0 {
            Ok(())
        } else {
            Err(Error::Tool {
                tool: "taskkill".into(),
                message: last_error,
            })
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (pids, name);
        Err(Error::InvalidInput("not supported on this system".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_helpers_under_their_app_bundle() {
        let exe = Path::new(
            "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Helpers/Google Chrome Helper (Renderer).app/Contents/MacOS/Google Chrome Helper (Renderer)",
        );
        assert_eq!(
            app_name("Google Chrome Helper (Renderer)", Some(exe)),
            "Google Chrome"
        );
    }

    #[test]
    fn uses_executable_names_elsewhere() {
        #[cfg(windows)]
        assert_eq!(
            app_name(
                "chrome.exe",
                Some(Path::new(r"C:\Program Files\Google\chrome.exe"))
            ),
            "chrome"
        );
        assert_eq!(
            app_name("firefox", Some(Path::new("/usr/lib/firefox/firefox"))),
            "firefox"
        );
        assert_eq!(app_name("kworker/0:1", None), "kworker/0:1");
        assert_eq!(app_name("notepad.exe", None), "notepad");
    }

    #[test]
    fn detects_app_bundles() {
        assert!(in_app_bundle(Some(Path::new(
            "/Applications/Safari.app/Contents/MacOS/Safari"
        ))));
        assert!(!in_app_bundle(Some(Path::new(
            "/usr/libexec/mdworker_shared"
        ))));
        assert!(!in_app_bundle(None));
    }

    #[test]
    fn desktop_processes_are_protected() {
        for name in [
            "Finder",
            "explorer",
            "EXPLORER",
            "WindowServer",
            "gnome-shell",
            "Spacerise",
        ] {
            assert!(is_protected(name), "{name}");
        }
        assert!(!is_protected("Google Chrome"));
    }

    #[test]
    fn report_has_totals_and_sorted_apps() {
        let report = memory_report(10);
        assert!(report.status.total > 0);
        assert!(report.status.used <= report.status.total);
        assert!(report.apps.len() <= 10);
        assert!(report.apps.windows(2).all(|w| w[0].memory >= w[1].memory));
        // The process running this test (and its parents) is never quittable.
        let me = std::process::id();
        for app in &report.apps {
            if app.pids.contains(&me) {
                assert!(!app.can_quit);
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn stopping_a_process_ends_it() {
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        stop_processes(&[child.id()], "sleep").unwrap();
        let status = child.wait().unwrap();
        assert!(!status.success(), "sleep should have been terminated");
    }

    #[test]
    fn system_and_own_processes_cannot_be_stopped() {
        let report = memory_report(usize::MAX);
        let me = std::process::id();
        for app in &report.apps {
            if app.pids.contains(&me) || is_protected(&app.name) {
                assert!(!app.can_stop, "{} is stoppable", app.name);
            }
        }
        let finder = QuitRequest {
            name: "Finder".into(),
            pids: vec![1],
        };
        assert!(stop_app(&finder).is_err());
    }

    #[test]
    fn protected_and_unknown_apps_cannot_be_quit() {
        let finder = QuitRequest {
            name: "Finder".into(),
            pids: vec![1],
        };
        assert!(quit_app(&finder).is_err());
        let ghost = QuitRequest {
            name: "Definitely Not Running 1234".into(),
            pids: vec![999_999],
        };
        assert!(quit_app(&ghost).is_err());
    }
}
