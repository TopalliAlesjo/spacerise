//! Windows apps: the registry's uninstall lists, and Store apps.
//!
//! Entries are written by installers, and any program can write the user's own list, so
//! nothing in them is trusted: texts are cleaned before they are shown, and a folder is only
//! measured inside the usual install folders.
//!
//! Removing an app starts its own uninstaller, as Windows' "Installed apps" page does, without
//! a shell in between: [`uninstaller`] only accepts an existing `.exe` on a local drive, or a
//! Windows Installer product. Store apps are removed by Windows itself. For anything else the
//! "Installed apps" page opens. Windows asks for administrator rights when they are needed.

use std::path::{Path, PathBuf};

use super::{AppEntry, Removal, clean_text};

/// The values of one uninstall entry, as written by the installer.
#[derive(Debug, Clone, Default)]
struct RawEntry {
    /// `HKLM`, `HKLM32` or `HKCU`, and the key name.
    list: &'static str,
    key: String,
    display_name: Option<String>,
    version: Option<String>,
    publisher: Option<String>,
    location: Option<String>,
    /// In kilobytes.
    estimated_size: Option<u32>,
    system_component: bool,
    parent: Option<String>,
    release_type: Option<String>,
    uninstall: Option<String>,
    windows_installer: bool,
    /// The installer says that this app cannot be removed.
    no_remove: bool,
}

/// How to start an app's own uninstaller.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Uninstaller {
    /// A program and the rest of the command line, as written.
    Program { exe: String, args: String },
    /// Windows Installer removes the product with this code.
    Msi(String),
}

/// Programs that run whatever their arguments say: an entry that needs one is left to Windows.
const HOSTS: &[&str] = &[
    "bash.exe",
    "cmd.exe",
    "conhost.exe",
    "cscript.exe",
    "explorer.exe",
    "forfiles.exe",
    "mshta.exe",
    "powershell.exe",
    "pwsh.exe",
    "regsvr32.exe",
    "rundll32.exe",
    "wscript.exe",
    "wsl.exe",
];

/// The first `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}` in `text`.
fn product_code(text: &str) -> Option<&str> {
    text.match_indices('{').find_map(|(start, _)| {
        let code = text.get(start..start + 38)?;
        code.char_indices()
            .all(|(i, c)| match i {
                0 => c == '{',
                37 => c == '}',
                9 | 14 | 19 | 24 => c == '-',
                _ => c.is_ascii_hexdigit(),
            })
            .then_some(code)
    })
}

/// The program and the arguments of a command line. Without quotes the program ends at the
/// first `.exe` that is a file: many installers forget them (`C:\Program Files\...`).
fn split_command<'a>(
    command: &'a str,
    is_file: &dyn Fn(&str) -> bool,
) -> Option<(&'a str, &'a str)> {
    let command = command.trim();
    if let Some(quoted) = command.strip_prefix('"') {
        return quoted.split_once('"');
    }
    let lower = command.to_ascii_lowercase();
    lower
        .match_indices(".exe")
        .map(|(at, end)| command.split_at(at + end.len()))
        .find(|(exe, rest)| (rest.is_empty() || rest.starts_with([' ', '\t'])) && is_file(exe))
}

/// How to start the uninstaller of an entry; `None` when that is better left to Windows.
fn uninstaller(raw: &RawEntry, is_file: &dyn Fn(&str) -> bool) -> Option<Uninstaller> {
    let command = raw.uninstall.as_deref()?.trim();
    let first = command.split_whitespace().next()?.to_ascii_lowercase();
    let first = first.trim_matches('"');
    let program = first.rsplit(['\\', '/']).next()?;
    if raw.windows_installer || matches!(program, "msiexec" | "msiexec.exe") {
        let code = product_code(&raw.key).or_else(|| product_code(command))?;
        return Some(Uninstaller::Msi(code.to_string()));
    }
    let (exe, args) = split_command(command, is_file)?;
    let exe = local_folder(exe)?;
    let name = exe.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
    let allowed = name.ends_with(".exe")
        && !HOSTS.contains(&name.as_str())
        && !args.contains(char::is_control)
        && is_file(exe);
    allowed.then(|| Uninstaller::Program {
        exe: exe.to_string(),
        args: args.trim().to_string(),
    })
}

/// An ordinary folder on a local drive: `C:\...`, without `..`. A network path would make
/// Windows sign in to whatever computer it names.
fn local_folder(text: &str) -> Option<&str> {
    let text = text.trim().trim_matches('"').trim_end_matches(['\\', '/']);
    let (drive, rest) = text.split_at_checked(2)?;
    let drive_ok = drive.as_bytes()[0].is_ascii_alphabetic() && drive.ends_with(':');
    let parts: Vec<&str> = rest.split(['\\', '/']).skip(1).collect();
    let parts_ok = rest.starts_with(['\\', '/'])
        && parts.iter().all(|p| {
            !p.is_empty()
                && !p.chars().all(|c| matches!(c, '.' | ' '))
                && !p.contains(|c: char| c.is_control() || "<>:\"|?*%".contains(c))
        });
    (drive_ok && parts_ok).then_some(text)
}

/// Whether `folder` is below one of the folders apps are installed in.
fn is_below(folder: &str, install_roots: &[String]) -> bool {
    let plain = |t: &str| t.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let folder = plain(folder);
    install_roots.iter().any(|root| {
        let root = plain(root);
        !root.is_empty() && folder.starts_with(&format!("{root}\\"))
    })
}

/// The app an entry describes, or `None` for updates, system components and empty entries.
/// The path is only given for a folder in `install_roots`.
fn app(raw: &RawEntry, install_roots: &[String]) -> Option<AppEntry> {
    let filled = |text: &Option<String>| text.as_deref().and_then(clean_text);
    let is_update = filled(&raw.release_type).is_some_and(|t| {
        let t = t.to_lowercase();
        t.contains("update") || t.contains("hotfix") || t.contains("service pack")
    });
    if raw.system_component || filled(&raw.parent).is_some() || is_update {
        return None;
    }
    let path = raw
        .location
        .as_deref()
        .and_then(local_folder)
        .filter(|folder| is_below(folder, install_roots))
        .map(PathBuf::from);
    Some(AppEntry {
        id: format!("{}:{}", raw.list, raw.key),
        name: filled(&raw.display_name)?,
        version: filled(&raw.version),
        publisher: filled(&raw.publisher),
        path,
        size: u64::from(raw.estimated_size.unwrap_or(0)) * 1024,
        data_size: 0,
        data: Vec::new(),
        last_used: None,
        running: false,
        removal: if raw.no_remove {
            Removal::None
        } else {
            Removal::System
        },
        reason: raw.no_remove.then(|| super::reasons::NO_REMOVE.into()),
        data_reason: None,
        startup_items: Vec::new(),
    })
}

/// Parts of names of Store packages that are libraries, not apps.
const FRAMEWORKS: &[&str] = &[
    "vclibs",
    "net.native",
    "ui.xaml",
    "windowsappruntime",
    "winappruntime",
    "directxruntime",
    "services.store.engagement",
    "languageexperiencepack",
    "extension",
];

/// Id of the Store app in a package: the same for all of its versions.
fn store_id(package: &str) -> Option<String> {
    let parts: Vec<&str> = package.split('_').collect();
    let [name, _, _, _, publisher] = parts[..] else {
        return None;
    };
    Some(format!("Store:{name}_{publisher}"))
}

/// A Store app from its package: `Vendor.App_1.2.3.0_x64__publisherid`, its display name
/// (often only a reference to a resource) and its folder.
fn store_app(package: &str, display_name: Option<&str>, folder: &str) -> Option<AppEntry> {
    let parts: Vec<&str> = package.split('_').collect();
    let [name, version, _, resource, _] = parts[..] else {
        return None;
    };
    let lower = name.to_lowercase();
    // Windows' own parts are installed elsewhere (`SystemApps`).
    let from_store = folder.to_lowercase().contains("\\windowsapps\\");
    if !from_store || !resource.is_empty() || FRAMEWORKS.iter().any(|f| lower.contains(f)) {
        return None;
    }
    let shown = display_name
        .and_then(clean_text)
        .filter(|n| !n.starts_with('@') && !n.starts_with("ms-resource:"));
    let short = name.split_once('.').map_or(name, |(_, app)| app);
    Some(AppEntry {
        id: store_id(package)?,
        name: shown.or_else(|| clean_text(short))?,
        version: clean_text(version),
        publisher: None,
        path: None,
        size: 0,
        data_size: 0,
        data: Vec::new(),
        last_used: None,
        running: false,
        removal: Removal::Store,
        reason: None,
        data_reason: None,
        startup_items: Vec::new(),
    })
}

/// `1.10.0` as numbers, so that it is newer than `1.9.0`.
fn version_parts(version: Option<&str>) -> Vec<u64> {
    let version = version.unwrap_or_default();
    version.split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// Windows lists some apps twice (64 and 32 bit, or for all users and for one).
fn without_duplicates(mut apps: Vec<AppEntry>) -> Vec<AppEntry> {
    let mut seen = std::collections::HashSet::new();
    // The entry with a folder says more; of the others, the newest version comes first.
    apps.sort_by_cached_key(|a| {
        (
            a.path.is_none(),
            std::cmp::Reverse(version_parts(a.version.as_deref())),
        )
    });
    // An updated Store app keeps its old package for a while, with the same id.
    super::keep_unique_ids(&mut apps);
    apps.retain(|a| {
        seen.insert((
            a.name.to_lowercase(),
            a.version.clone(),
            a.publisher.clone(),
        ))
    });
    apps
}

/// An app installed inside the folder of another one (a game in its launcher's) is measured
/// with both: its size is taken off the outer one, so that nothing counts twice.
fn count_nested_once(apps: &mut [AppEntry]) {
    let mut folders: Vec<(String, u64)> = apps
        .iter()
        .filter_map(|a| Some((a.path.as_ref()?.display().to_string(), a.size)))
        .collect();
    folders.sort_by_cached_key(|(f, _)| f.to_lowercase());
    folders.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
    for app in apps {
        let Some(own) = app.path.as_ref().map(|p| vec![p.display().to_string()]) else {
            continue;
        };
        let inside: Vec<&(String, u64)> =
            folders.iter().filter(|(f, _)| is_below(f, &own)).collect();
        let nested: u64 = inside
            .iter()
            .filter(|(f, _)| {
                !inside
                    .iter()
                    .any(|(o, _)| is_below(f, std::slice::from_ref(o)))
            })
            .map(|(_, size)| size)
            .sum();
        app.size = app.size.saturating_sub(nested);
    }
}

fn is_running(folder: &Path, running: &[String]) -> bool {
    let folder = vec![folder.display().to_string()];
    running.iter().any(|exe| is_below(exe, &folder))
}

#[cfg(windows)]
pub(super) use registry::{is_installed, look, remove};

#[cfg(windows)]
mod registry {
    use std::path::{Path, PathBuf};

    use rayon::prelude::*;
    use windows::Management::Deployment::PackageManager;
    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR};
    use winreg::enums::KEY_SET_VALUE;
    use winreg::{HKCU, HKLM, RegKey};

    use super::super::{Removal, UninstallStart};
    use super::{
        AppEntry, RawEntry, Uninstaller, app, count_nested_once, is_running, store_app, store_id,
        uninstaller, version_parts, without_duplicates,
    };
    use crate::inspect::inspect_with;
    use crate::scan::CancelToken;
    use crate::{Error, Result};

    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    const UNINSTALL_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
    const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";

    fn text(key: &RegKey, name: &str) -> Option<String> {
        key.get_value::<String, _>(name).ok()
    }

    fn flag(key: &RegKey, name: &str) -> bool {
        key.get_value::<u32, _>(name).is_ok_and(|v| v != 0)
    }

    /// The three uninstall lists, and what their entries' ids start with.
    const LISTS: [(&RegKey, &str, &str); 3] = [
        (HKLM, UNINSTALL, "HKLM"),
        (HKLM, UNINSTALL_32, "HKLM32"),
        (HKCU, UNINSTALL, "HKCU"),
    ];

    fn uninstall_list(root: &RegKey, path: &str, list: &'static str) -> Vec<RawEntry> {
        let Ok(entries) = root.open_subkey(path) else {
            return Vec::new();
        };
        let read = |key: String| {
            let values = entries.open_subkey(&key).ok()?;
            Some(RawEntry {
                uninstall: text(&values, "UninstallString"),
                windows_installer: flag(&values, "WindowsInstaller"),
                no_remove: flag(&values, "NoRemove"),
                list,
                display_name: text(&values, "DisplayName"),
                version: text(&values, "DisplayVersion"),
                publisher: text(&values, "Publisher"),
                location: text(&values, "InstallLocation"),
                estimated_size: values.get_value::<u32, _>("EstimatedSize").ok(),
                system_component: flag(&values, "SystemComponent"),
                parent: text(&values, "ParentKeyName"),
                release_type: text(&values, "ReleaseType"),
                key,
            })
        };
        entries.enum_keys().flatten().filter_map(read).collect()
    }

    fn store_apps() -> Vec<AppEntry> {
        let Ok(packages) = HKCU.open_subkey(PACKAGES) else {
            return Vec::new();
        };
        let read = |name: String| {
            let package = packages.open_subkey(&name).ok()?;
            let folder = text(&package, "PackageRootFolder")?;
            store_app(&name, text(&package, "DisplayName").as_deref(), &folder)
        };
        packages.enum_keys().flatten().filter_map(read).collect()
    }

    fn install_roots() -> Vec<String> {
        let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let local = env("LOCALAPPDATA");
        [
            env("ProgramFiles"),
            env("ProgramFiles(x86)"),
            env("ProgramW6432"),
            local.map(|l| format!("{l}\\Programs")),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Whether Spacerise runs with administrator rights. Asks for a right only they give, and
    /// writes nothing.
    fn is_elevated() -> bool {
        HKLM.open_subkey_with_flags(UNINSTALL, KEY_SET_VALUE)
            .is_ok()
    }

    /// How to start the uninstaller of this entry. Any program can write the user's own list,
    /// so its commands never get administrator rights from Spacerise.
    fn command(raw: &RawEntry, elevated: bool) -> Option<Uninstaller> {
        if elevated && raw.list == "HKCU" {
            return None;
        }
        uninstaller(raw, &|exe| Path::new(exe).is_file())
    }

    pub(in crate::apps) fn look(measure: Option<&CancelToken>) -> Result<Vec<AppEntry>> {
        let roots = install_roots();
        let elevated = is_elevated();
        let mut apps: Vec<AppEntry> = LISTS
            .iter()
            .flat_map(|(root, path, list)| uninstall_list(root, path, list))
            .filter_map(|raw| {
                let mut app = app(&raw, &roots)?;
                if app.removal == Removal::System && command(&raw, elevated).is_some() {
                    app.removal = Removal::Uninstaller;
                }
                Some(app)
            })
            .collect();
        apps.extend(store_apps());
        let mut apps = without_duplicates(apps);
        let running: Vec<String> = crate::finders::leftovers::running_programs()
            .into_iter()
            .filter_map(|(_, exe)| exe.map(|e| e.display().to_string()))
            .collect();
        apps.par_iter_mut().try_for_each(|app| {
            let Some(folder) = app.path.clone() else {
                return Ok(());
            };
            app.running = is_running(&folder, &running);
            let Some(cancel) = measure else {
                return Ok(());
            };
            // The size on disk is truer than the installer's estimate.
            match inspect_with(&folder, cancel, 2) {
                Ok(found) if found.measure.size > 0 => app.size = found.measure.size,
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                _ => {}
            }
            Ok::<(), Error>(())
        })?;
        if measure.is_some() {
            count_nested_once(&mut apps);
        }
        Ok(apps)
    }

    /// Whether the entry with this id is still there. Much faster than listing the apps.
    pub(in crate::apps) fn is_installed(id: &str) -> bool {
        match id.split_once(':') {
            Some(("Store", _)) => package_of(id).is_some(),
            Some((list, key)) => LISTS.iter().any(|(root, path, name)| {
                *name == list
                    && !key.is_empty()
                    && root.open_subkey(format!(r"{path}\{key}")).is_ok()
            }),
            None => false,
        }
    }

    /// Full name of the newest package of a Store app.
    fn package_of(id: &str) -> Option<String> {
        let packages = HKCU.open_subkey(PACKAGES).ok()?;
        packages
            .enum_keys()
            .flatten()
            .filter(|name| store_id(name).as_deref() == Some(id))
            .max_by_key(|name| version_parts(name.split('_').nth(1)))
    }

    /// Removes an app: Windows does it for Store apps, the app's own uninstaller for others.
    pub(in crate::apps) fn remove(app: &AppEntry) -> Result<UninstallStart> {
        match app.removal {
            Removal::Store => remove_package(&app.id).map(|()| UninstallStart::Removed),
            Removal::Uninstaller => {
                // Read again: only the id is taken from what was shown.
                let raw = LISTS
                    .iter()
                    .flat_map(|(root, path, list)| uninstall_list(root, path, list))
                    .find(|raw| format!("{}:{}", raw.list, raw.key) == app.id)
                    .and_then(|raw| command(&raw, is_elevated()));
                match raw {
                    Some(uninstaller) => start(&uninstaller).map(|()| UninstallStart::Started),
                    None => open_installed_apps().map(|()| UninstallStart::SystemPage),
                }
            }
            _ => open_installed_apps().map(|()| UninstallStart::SystemPage),
        }
    }

    /// For this user only, like "Uninstall" in the Start menu. Waits until it is done.
    fn remove_package(id: &str) -> Result<()> {
        let package = package_of(id).ok_or_else(|| super::super::unknown_app(id))?;
        let failed = |e: windows::core::Error| Error::Tool {
            tool: "Windows".into(),
            message: e.message().trim().to_string(),
        };
        PackageManager::new()
            .and_then(|manager| manager.RemovePackageAsync(&HSTRING::from(package)))
            .and_then(|removal| removal.join())
            .map(|_| ())
            .map_err(failed)
    }

    fn windows_folder() -> PathBuf {
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
    }

    /// Starts an uninstaller the way Explorer does, so that Windows can ask for administrator
    /// rights if the program wants them. Returns once it has started.
    fn start(uninstaller: &Uninstaller) -> Result<()> {
        let system = windows_folder().join("System32");
        let (exe, args) = match uninstaller {
            Uninstaller::Program { exe, args } => (PathBuf::from(exe), args.clone()),
            // The user has just confirmed: only the progress is shown, and nothing restarts.
            Uninstaller::Msi(code) => (
                system.join("msiexec.exe"),
                format!("/x {code} /qb /norestart"),
            ),
        };
        let file = HSTRING::from(exe.as_path());
        let args = HSTRING::from(args);
        // Not the app's own folder, which could then not be removed.
        let folder = HSTRING::from(system.as_path());
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            lpDirectory: PCWSTR(folder.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: the size is right, and the three texts end in NUL and outlive the call.
        #[allow(unsafe_code)]
        let started = unsafe { ShellExecuteExW(&mut info) };
        started.map_err(|e| {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                Error::Cancelled
            } else {
                Error::Tool {
                    tool: exe.display().to_string(),
                    message: e.message().trim().to_string(),
                }
            }
        })
    }

    /// Settings › Apps › Installed apps. The address is fixed: nothing from an entry is used.
    fn open_installed_apps() -> Result<()> {
        let explorer = windows_folder().join("explorer.exe");
        std::process::Command::new(&explorer)
            .arg("ms-settings:appsfeatures")
            .spawn()
            .map(|_| ())
            .map_err(|e| Error::io(explorer, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots() -> Vec<String> {
        vec![r"C:\Program Files".into(), String::new()]
    }

    fn entry(name: &str) -> RawEntry {
        RawEntry {
            list: "HKCU",
            key: "tool".into(),
            display_name: Some(name.into()),
            ..RawEntry::default()
        }
    }

    #[test]
    fn an_entry_becomes_an_app() {
        let raw = RawEntry {
            version: Some("1.2".into()),
            publisher: Some("Vendor".into()),
            location: Some(r#""C:\Program Files\Tool\""#.into()),
            estimated_size: Some(2_000),
            ..entry("Tool")
        };
        let found = app(&raw, &roots()).unwrap();
        assert_eq!(
            (found.id.as_str(), found.name.as_str()),
            ("HKCU:tool", "Tool")
        );
        assert_eq!(found.path, Some(PathBuf::from(r"C:\Program Files\Tool")));
        assert_eq!(found.size, 2_048_000);
        assert_eq!(found.removal, Removal::System);
    }

    #[test]
    fn updates_and_system_components_are_left_out() {
        let skipped = [
            entry(""),
            entry("\0\r\n"),
            RawEntry {
                display_name: None,
                ..entry("")
            },
            RawEntry {
                system_component: true,
                ..entry("Part")
            },
            RawEntry {
                parent: Some("Office".into()),
                ..entry("Part")
            },
            RawEntry {
                release_type: Some("Security Update".into()),
                ..entry("KB1")
            },
            RawEntry {
                release_type: Some("Hotfix".into()),
                ..entry("KB2")
            },
        ];
        for raw in skipped {
            assert!(app(&raw, &roots()).is_none(), "{raw:?}");
        }
    }

    #[test]
    fn hostile_folders_are_never_opened() {
        for location in [
            r"\\evil\share\Tool",
            r"\\?\C:\Program Files\Tool",
            r"//evil/share",
            r"C:\",
            "C:",
            "C",
            "",
            "é",
            r"C:\Program Files",
            r"C:\Program Files\..\Users\me",
            r"C:\Program Files\.. \Users",
            r"C:\Program Files\Tool:stream",
            r"C:\Program Files\%USERPROFILE%",
            "C:\\Program Files\\To\0ol",
            r"C:\Program Files Fake\Tool",
            r"C:\Users\me",
            r"Program Files\Tool",
            r"C:Program Files\Tool",
            r"C:\Program Files\Tool & calc.exe | x",
        ] {
            let raw = RawEntry {
                location: Some(location.into()),
                ..entry("Tool")
            };
            assert_eq!(app(&raw, &roots()).unwrap().path, None, "{location:?}");
        }
    }

    #[test]
    fn hostile_names_cannot_disguise_themselves() {
        let raw = RawEntry {
            publisher: Some("Micro\u{200b}soft\u{202e}".into()),
            ..entry("Tool\r\n\u{1b}[2J\u{202e}gpj.exe")
        };
        let found = app(&raw, &roots()).unwrap();
        assert_eq!(found.name, "Tool[2Jgpj.exe");
        assert_eq!(found.publisher.as_deref(), Some("Microsoft"));
    }

    #[test]
    fn store_packages_without_the_libraries() {
        let folder = r"C:\Program Files\WindowsApps\x";
        let app = store_app(
            "Vendor.Player_1.2.0.0_x64__abc",
            Some("@{Vendor...}"),
            folder,
        );
        let app = app.unwrap();
        assert_eq!(
            (app.name.as_str(), app.id.as_str()),
            ("Player", "Store:Vendor.Player_abc")
        );
        assert_eq!(app.version.as_deref(), Some("1.2.0.0"));
        for (package, folder) in [
            ("Microsoft.VCLibs.140.00_14.0_x64__8we", folder),
            ("Vendor.Player_1.2.0.0_x64_it-it_abc", folder),
            ("nonsense", folder),
            ("Vendor.Part_1.0_x64__abc", r"C:\Windows\SystemApps\x"),
        ] {
            assert!(store_app(package, None, folder).is_none(), "{package}");
        }
    }

    #[test]
    fn an_app_listed_twice_is_shown_once() {
        let with_folder = RawEntry {
            location: Some(r"C:\Program Files\Tool".into()),
            ..entry("Tool")
        };
        let both = [entry("tool"), with_folder].map(|r| app(&r, &roots()).unwrap());
        let left = without_duplicates(both.to_vec());
        assert_eq!(left.len(), 1);
        assert!(left[0].path.is_some());
    }

    #[test]
    fn a_store_app_with_an_old_package_is_shown_once_with_its_newest_version() {
        let packages = [
            "Vendor.Player_1.9.0.0_x64__abc",
            "Vendor.Player_1.10.0.0_x64__abc",
            "Vendor.Player_1.10.0.0_x86__abc",
        ];
        let folder = r"C:\Program Files\WindowsApps\x";
        let apps = packages.map(|p| store_app(p, None, folder).unwrap());
        let left = without_duplicates(apps.to_vec());
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].version.as_deref(), Some("1.10.0.0"));
    }

    /// The uninstaller of an entry with this command, when only `files` exist.
    fn started(command: &str, files: &[&str]) -> Option<Uninstaller> {
        let raw = RawEntry {
            uninstall: Some(command.into()),
            ..entry("Tool")
        };
        uninstaller(&raw, &|exe| files.contains(&exe))
    }

    #[test]
    fn uninstall_commands_are_split_like_windows_does() {
        let exe = r"C:\Program Files\Tool\unins000.exe";
        for (command, args) in [
            (format!("\"{exe}\""), ""),
            (format!("\"{exe}\" /remove \"a b\""), "/remove \"a b\""),
            (exe.to_string(), ""),
            (format!(" {exe} --uninstall "), "--uninstall"),
        ] {
            let program = Uninstaller::Program {
                exe: exe.into(),
                args: args.into(),
            };
            assert_eq!(started(&command, &[exe]), Some(program), "{command}");
        }
        // A folder may be called like a program.
        let odd = r"C:\Tools\my.exe files\Remove.EXE";
        let found = started(&format!("{odd} /S"), &[odd]);
        assert!(matches!(found, Some(Uninstaller::Program { exe, .. }) if exe == odd));
    }

    #[test]
    fn windows_installer_products_are_removed_not_changed() {
        let code = "{01234567-89AB-CDEF-0123-456789ABCDEF}";
        let msi = Some(Uninstaller::Msi(code.into()));
        assert_eq!(started(&format!("MsiExec.exe /I{code}"), &[]), msi);
        let path = format!(r"C:\Windows\System32\msiexec.exe /X{code}");
        assert_eq!(started(&path, &[]), msi);
        let raw = RawEntry {
            key: code.into(),
            windows_installer: true,
            uninstall: Some("anything".into()),
            ..entry("Tool")
        };
        assert_eq!(uninstaller(&raw, &|_| false), msi);
        for command in [
            "MsiExec.exe /X{01234567-89AB-CDEF-0123-456789ABCDEX}",
            r"MsiExec.exe /i \\evil\share\x.msi",
            "MsiExec.exe /X{é",
        ] {
            assert_eq!(started(command, &[]), None, "{command}");
        }
    }

    #[test]
    fn odd_uninstall_commands_are_left_to_windows() {
        for command in [
            "",
            "\"",
            "tool.exe",
            r"\\evil\share\unins.exe",
            r"C:\Tool\..\unins.exe",
            r"%ProgramFiles%\Tool\unins.exe",
            r"C:\Tool\unins.bat",
            r"C:\Tool\unins.exe.lnk",
            r#""C:\Windows\System32\cmd.exe" /c del x"#,
            r"C:\Windows\System32\rundll32.exe x.dll,Remove",
            r"C:\Windows\System32\WindowsPowerShell\v1.0\PowerShell.exe -c x",
            "C:\\Tool\\unins.exe a\nb",
        ] {
            let raw = RawEntry {
                uninstall: Some(command.into()),
                ..entry("Tool")
            };
            assert_eq!(uninstaller(&raw, &|_| true), None, "{command:?}");
        }
        assert_eq!(started(r"C:\Tool\gone.exe", &[]), None);
        assert_eq!(uninstaller(&entry("Tool"), &|_| true), None);
    }

    #[test]
    fn apps_that_cannot_be_removed_say_so() {
        let raw = RawEntry {
            no_remove: true,
            ..entry("Part of Windows")
        };
        let found = app(&raw, &roots()).unwrap();
        assert_eq!(found.removal, Removal::None);
        assert!(found.reason.is_some());
    }

    #[test]
    fn a_game_in_its_launcher_counts_once() {
        let at = |folder: &str, size: u64| AppEntry {
            path: Some(PathBuf::from(folder)),
            size,
            ..app(&entry(folder), &roots()).unwrap()
        };
        let mut apps = [
            at(r"C:\Program Files\Launcher", 100),
            at(r"C:\Program Files\Launcher\games\One", 60),
            at(r"c:\program files\launcher\games\one", 60),
            at(r"C:\Program Files\Launcher\games\One\Editor", 10),
            at(r"C:\Program Files\Launcher 2", 7),
        ];
        count_nested_once(&mut apps);
        assert_eq!(apps.map(|a| a.size), [40, 50, 50, 10, 7]);
    }

    #[test]
    fn running_programs_are_matched_by_folder() {
        let running = vec![r"c:\program files\tool\bin\tool.exe".to_string()];
        assert!(is_running(Path::new(r"C:\Program Files\Tool"), &running));
        assert!(!is_running(Path::new(r"C:\Program Files\Too"), &running));
    }
}
