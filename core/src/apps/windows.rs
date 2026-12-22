//! Windows apps: the registry's uninstall lists, and Store apps.
//!
//! Entries are written by installers, and any program can write the user's own list, so
//! nothing in them is trusted: texts are cleaned before they are shown, a folder is only
//! measured inside the usual install folders, and an entry's `UninstallString` is never run.
//! Removing an app opens Windows' own "Installed apps" page, which knows how to start each
//! uninstaller and asks for administrator rights when one needs them.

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
        removal: Removal::System,
        reason: None,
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

/// A Store app from its package: `Vendor.App_1.2.3.0_x64__publisherid`, its display name
/// (often only a reference to a resource) and its folder.
fn store_app(package: &str, display_name: Option<&str>, folder: &str) -> Option<AppEntry> {
    let parts: Vec<&str> = package.split('_').collect();
    let [name, version, _, resource, publisher] = parts[..] else {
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
        id: format!("Store:{name}_{publisher}"),
        name: shown.or_else(|| clean_text(short))?,
        version: clean_text(version),
        publisher: None,
        path: None,
        size: 0,
        data_size: 0,
        data: Vec::new(),
        last_used: None,
        running: false,
        removal: Removal::System,
        reason: None,
        data_reason: None,
        startup_items: Vec::new(),
    })
}

/// `1.10.0` as numbers, so that it is newer than `1.9.0`.
fn version_parts(app: &AppEntry) -> Vec<u64> {
    let version = app.version.as_deref().unwrap_or_default();
    version.split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// Windows lists some apps twice (64 and 32 bit, or for all users and for one).
fn without_duplicates(mut apps: Vec<AppEntry>) -> Vec<AppEntry> {
    let mut seen = std::collections::HashSet::new();
    // The entry with a folder says more; of the others, the newest version comes first.
    apps.sort_by_cached_key(|a| (a.path.is_none(), std::cmp::Reverse(version_parts(a))));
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

fn is_running(folder: &Path, running: &[String]) -> bool {
    let folder = vec![folder.display().to_string()];
    running.iter().any(|exe| is_below(exe, &folder))
}

#[cfg(windows)]
pub(super) use registry::{look, open_installed_apps};

#[cfg(windows)]
mod registry {
    use std::path::PathBuf;

    use rayon::prelude::*;
    use winreg::{HKCU, HKLM, RegKey};

    use super::{AppEntry, RawEntry, app, is_running, store_app, without_duplicates};
    use crate::inspect::inspect_with;
    use crate::scan::CancelToken;
    use crate::{Error, Result};

    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    const UNINSTALL_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
    const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";

    fn text(key: &RegKey, name: &str) -> Option<String> {
        key.get_value::<String, _>(name).ok()
    }

    fn uninstall_list(root: &RegKey, path: &str, list: &'static str) -> Vec<RawEntry> {
        let Ok(entries) = root.open_subkey(path) else {
            return Vec::new();
        };
        let read = |key: String| {
            let values = entries.open_subkey(&key).ok()?;
            Some(RawEntry {
                list,
                display_name: text(&values, "DisplayName"),
                version: text(&values, "DisplayVersion"),
                publisher: text(&values, "Publisher"),
                location: text(&values, "InstallLocation"),
                estimated_size: values.get_value::<u32, _>("EstimatedSize").ok(),
                system_component: values
                    .get_value::<u32, _>("SystemComponent")
                    .is_ok_and(|v| v != 0),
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

    pub(in crate::apps) fn look(measure: Option<&CancelToken>) -> Result<Vec<AppEntry>> {
        let roots = install_roots();
        let raw = [
            uninstall_list(HKLM, UNINSTALL, "HKLM"),
            uninstall_list(HKLM, UNINSTALL_32, "HKLM32"),
            uninstall_list(HKCU, UNINSTALL, "HKCU"),
        ];
        let mut apps: Vec<AppEntry> = raw
            .iter()
            .flatten()
            .filter_map(|r| app(r, &roots))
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
        Ok(apps)
    }

    /// Settings › Apps › Installed apps. The address is fixed: nothing from an entry is used.
    pub(in crate::apps) fn open_installed_apps() -> Result<()> {
        let windows = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let explorer = windows.join("explorer.exe");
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

    #[test]
    fn running_programs_are_matched_by_folder() {
        let running = vec![r"c:\program files\tool\bin\tool.exe".to_string()];
        assert!(is_running(Path::new(r"C:\Program Files\Tool"), &running));
        assert!(!is_running(Path::new(r"C:\Program Files\Too"), &running));
    }
}
