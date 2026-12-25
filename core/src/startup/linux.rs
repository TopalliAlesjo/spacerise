//! Linux: XDG autostart entries and systemd user services.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{
    StartupItem, StartupKind, parse_desktop_entry, parse_main_pids, parse_unit_files,
    set_desktop_hidden, xdg_config_home,
};
use crate::process::{find_program, run};
use crate::{Error, Result};

const TIMEOUT: Duration = Duration::from_secs(15);

fn user_autostart() -> Option<PathBuf> {
    xdg_config_home().map(|c| c.join("autostart"))
}

fn system_autostart_dirs() -> Vec<PathBuf> {
    let dirs = std::env::var("XDG_CONFIG_DIRS").unwrap_or_else(|_| "/etc/xdg".into());
    dirs.split(':')
        .filter(|d| !d.is_empty())
        .map(|d| Path::new(d).join("autostart"))
        .collect()
}

fn desktop_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "desktop"))
                .collect()
        })
        .unwrap_or_default()
}

fn systemctl(args: &[&str]) -> Result<String> {
    let program = find_program("systemctl").ok_or_else(|| Error::Tool {
        tool: "systemctl".into(),
        message: "not found".into(),
    })?;
    let mut all = vec!["--user"];
    all.extend_from_slice(args);
    let out = run(&program, &all, TIMEOUT)?;
    if out.success {
        Ok(out.stdout)
    } else {
        Err(Error::Tool {
            tool: "systemctl".into(),
            message: out.stderr.trim().to_string(),
        })
    }
}

fn first_column(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

pub(super) fn list() -> Vec<StartupItem> {
    let mut items = Vec::new();

    // File name → (system file, user file). A user file overrides the system one.
    let mut files: BTreeMap<String, (Option<PathBuf>, Option<PathBuf>)> = BTreeMap::new();
    for dir in system_autostart_dirs() {
        for path in desktop_files(&dir) {
            if let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) {
                files.entry(name).or_default().0.get_or_insert(path);
            }
        }
    }
    if let Some(dir) = user_autostart() {
        for path in desktop_files(&dir) {
            if let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) {
                files.entry(name).or_default().1 = Some(path);
            }
        }
    }
    for (file, (system, user)) in files {
        let Some(path) = user.or(system) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let entry = parse_desktop_entry(&text);
        let stem = file.trim_end_matches(".desktop").to_string();
        let mut item = StartupItem::new(
            format!("autostart:{file}"),
            entry.name.clone().unwrap_or_else(|| stem.clone()),
            StartupKind::Autostart,
            entry.exec.clone().unwrap_or_default(),
            !entry.hidden && entry.gnome_enabled,
        );
        item.source = Some(path);
        items.push(item);
    }

    // Disabled services are listed too: otherwise one that was turned off could never be
    // turned on again.
    if let Ok(files) = systemctl(&[
        "list-unit-files",
        "--type=service",
        "--state=enabled,disabled",
        "--no-legend",
        "--plain",
    ]) {
        let running = systemctl(&[
            "list-units",
            "--type=service",
            "--state=running",
            "--no-legend",
            "--plain",
        ])
        .map(|o| first_column(&o))
        .unwrap_or_default();
        let mut show = vec!["show", "--property=Id,MainPID"];
        show.extend(running.iter().map(String::as_str));
        let pids = if running.is_empty() {
            HashMap::new()
        } else {
            systemctl(&show)
                .map(|o| parse_main_pids(&o))
                .unwrap_or_default()
        };
        for (unit, enabled) in parse_unit_files(&files) {
            let stem = unit.trim_end_matches(".service").to_string();
            let mut item = StartupItem::new(
                format!("systemd:{unit}"),
                stem.clone(),
                StartupKind::SystemdService,
                unit.clone(),
                enabled,
            );
            item.exe_name = Some(stem.to_lowercase());
            item.running = running.contains(&unit);
            item.pids = pids.get(&unit).copied().into_iter().collect();
            items.push(item);
        }
    }
    items
}

pub(super) fn set_enabled(item: &StartupItem, enabled: bool) -> Result<()> {
    match item.kind {
        StartupKind::Autostart => {
            let source = item
                .source
                .as_ref()
                .ok_or_else(|| Error::InvalidInput("no file".into()))?;
            let dir = user_autostart().ok_or(Error::NoHome)?;
            std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
            let target = dir.join(item.key());
            let text = std::fs::read_to_string(source).map_err(|e| Error::io(source, e))?;
            // The entry may be a link to a file that belongs to something else.
            crate::atomic_file::replace(&target, &set_desktop_hidden(&text, !enabled))
        }
        StartupKind::SystemdService => {
            systemctl(&[if enabled { "enable" } else { "disable" }, item.key()]).map(|_| ())
        }
        _ => Err(Error::InvalidInput(format!(
            "{} cannot be changed here",
            item.name
        ))),
    }
}

pub(super) fn stop(item: &StartupItem) -> Result<()> {
    systemctl(&["stop", item.key()]).map(|_| ())
}
