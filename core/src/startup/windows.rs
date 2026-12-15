//! Windows: "Run" registry entries, the Startup folder and Store apps' background
//! permission. Disabling works like Task Manager's Startup tab (`StartupApproved`).

use std::path::PathBuf;

use winreg::enums::REG_BINARY;
use winreg::{HKCU, HKLM, RegKey, RegValue};

use super::{StartupItem, StartupKind, display_name, startup_approved_disabled, suggest};
use crate::{Error, Result};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_RUN: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const APPROVED_RUN_32: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32";
const APPROVED_FOLDER: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";
const BACKGROUND: &str = r"Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications";

/// `StartupApproved` values Task Manager writes: 0x02 enabled, 0x03 disabled.
fn approved_bytes(enabled: bool) -> Vec<u8> {
    let mut bytes = vec![0u8; 12];
    bytes[0] = if enabled { 2 } else { 3 };
    bytes
}

fn approved(root: &RegKey, key: &str, name: &str) -> bool {
    root.open_subkey(key)
        .and_then(|k| k.get_raw_value(name))
        .map_or(true, |v| !startup_approved_disabled(&v.bytes))
}

fn run_entries(root: &RegKey, key: &str) -> Vec<(String, String)> {
    let Ok(run) = root.open_subkey(key) else {
        return Vec::new();
    };
    run.enum_values()
        .flatten()
        .filter_map(|(name, _)| {
            run.get_value::<String, _>(&name)
                .ok()
                .map(|cmd| (name, cmd))
        })
        .collect()
}

/// Executable names of known Store apps, to find them among running processes.
fn store_app_exe(pfn: &str) -> Option<&'static str> {
    let pfn = pfn.to_lowercase();
    [
        ("microsoft.xboxgamingoverlay", "gamebar"),
        ("microsoft.windowscalculator", "calculatorapp"),
        ("microsoft.yourphone", "phoneexperiencehost"),
        ("microsoft.gamingapp", "xboxpcapp"),
        ("microsoft.skypeapp", "skype"),
        ("microsoft.getstarted", "wintips"),
    ]
    .into_iter()
    .find(|(prefix, _)| pfn.starts_with(prefix))
    .map(|(_, exe)| exe)
}

pub(super) fn list() -> Vec<StartupItem> {
    let mut items = Vec::new();

    for (name, command) in run_entries(HKCU, RUN) {
        let enabled = approved(HKCU, APPROVED_RUN, &name);
        let display = display_name(&command, &name);
        items.push(StartupItem::new(
            format!("run-user:{name}"),
            display,
            StartupKind::RunEntry,
            command,
            enabled,
        ));
    }
    for (key, approved_key) in [(RUN, APPROVED_RUN), (RUN_32, APPROVED_RUN_32)] {
        for (name, command) in run_entries(HKLM, key) {
            let enabled = approved(HKLM, approved_key, &name);
            let display = display_name(&command, &name);
            let mut item = StartupItem::new(
                format!("run-machine:{name}"),
                display,
                StartupKind::RunEntry,
                command,
                enabled,
            );
            item.can_change = false;
            item.note =
                Some("Installed for all users: turn it off in Task Manager › Startup apps".into());
            items.push(item);
        }
    }

    if let Some(folder) = std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs\Startup"))
        && let Ok(entries) = std::fs::read_dir(&folder)
    {
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            if file.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let enabled = approved(HKCU, APPROVED_FOLDER, &file);
            let stem = file
                .rsplit_once('.')
                .map_or(file.as_str(), |(s, _)| s)
                .to_string();
            let mut item = StartupItem::new(
                format!("startup-folder:{file}"),
                stem.clone(),
                StartupKind::StartupFolder,
                entry.path().display().to_string(),
                enabled,
            );
            item.exe_name = Some(stem.to_lowercase());
            item.source = Some(entry.path());
            items.push(item);
        }
    }

    if let Ok(background) = HKCU.open_subkey(BACKGROUND) {
        for pfn in background.enum_keys().flatten() {
            // Only Store apps Spacerise knows: the full list has every installed app.
            let Some(suggestion) = suggest("windows", &[pfn.as_str()]) else {
                continue;
            };
            let disabled = background.open_subkey(&pfn).is_ok_and(|k| {
                k.get_value::<u32, _>("Disabled").unwrap_or(0) == 1
                    || k.get_value::<u32, _>("DisabledByUser").unwrap_or(0) == 1
            });
            let mut item = StartupItem::new(
                format!("background:{pfn}"),
                suggestion.name.clone(),
                StartupKind::BackgroundApp,
                pfn.clone(),
                !disabled,
            );
            item.exe_name = store_app_exe(&pfn).map(str::to_string);
            items.push(item);
        }
    }
    items
}

fn write_approved(key: &str, name: &str, enabled: bool) -> Result<()> {
    let (approved, _) = HKCU.create_subkey(key).map_err(|e| Error::io(key, e))?;
    approved
        .set_raw_value(
            name,
            &RegValue {
                bytes: approved_bytes(enabled).into(),
                vtype: REG_BINARY,
            },
        )
        .map_err(|e| Error::io(key, e))
}

pub(super) fn set_enabled(item: &StartupItem, enabled: bool) -> Result<()> {
    let key = item.key();
    match item.kind {
        StartupKind::RunEntry if item.id.starts_with("run-user:") => {
            write_approved(APPROVED_RUN, key, enabled)
        }
        StartupKind::StartupFolder => write_approved(APPROVED_FOLDER, key, enabled),
        StartupKind::BackgroundApp => {
            let path = format!(r"{BACKGROUND}\{key}");
            let (app, _) = HKCU.create_subkey(&path).map_err(|e| Error::io(&path, e))?;
            let value = u32::from(!enabled);
            app.set_value("Disabled", &value)
                .and_then(|()| app.set_value("DisabledByUser", &value))
                .map_err(|e| Error::io(&path, e))
        }
        _ => Err(Error::InvalidInput(format!(
            "{} cannot be changed here",
            item.name
        ))),
    }
}
