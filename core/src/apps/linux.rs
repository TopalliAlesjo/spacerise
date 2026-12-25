//! Linux apps: programs with a menu entry, Flatpak and Snap.
//!
//! The package manager knows what belongs to a package, so Spacerise removes nothing: it opens
//! the software centre, when there is one.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::{AppEntry, Removal, clean_text, reasons};
use crate::startup::parse_desktop_entry;

/// Custom Flatpak installations are listed here.
#[cfg(target_os = "linux")]
pub(crate) const FLATPAK_CUSTOM: &str = "/etc/flatpak/installations.d";

/// Menu entries are small text files.
const MAX_ENTRY: u64 = 1 << 20;

/// Where apps are. Tests use folders of their own.
#[derive(Debug, Clone, Default)]
struct Places {
    /// Folders with the menu entries of packages and of the user.
    menus: Vec<PathBuf>,
    /// Flatpak installations (`<dir>/app/<id>`, `<dir>/exports/share/applications`).
    flatpak: Vec<PathBuf>,
    /// Data of Flatpak apps (`~/.var/app`).
    flatpak_data: PathBuf,
    /// Menu entries of Snap apps (`<snap>_<app>.desktop`).
    snap_menu: PathBuf,
    /// Snap files (`<snap>_<revision>.snap`).
    snap_files: PathBuf,
    /// `/snap`, where `<snap>/current` is a link to the revision in use.
    snap_root: PathBuf,
    /// Data of Snap apps (`~/snap`).
    snap_data: PathBuf,
}

/// Where Flatpak keeps the apps it installs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Flatpaks {
    /// The installations (`<dir>/app/<id>`), also ones that do not exist.
    pub folders: Vec<PathBuf>,
    /// Whether these are all. If not, an app that is in none of them can still be installed.
    pub complete: bool,
}

/// Every Flatpak installation: the usual two, those Flatpak is told to use, and custom ones (other
/// disks) from the files in `custom`. `env` reads an environment variable.
pub(crate) fn flatpak_installations(
    home: &Path,
    env: impl Fn(&str) -> Option<OsString>,
    custom: &Path,
) -> Flatpaks {
    let from_env = |name: &str| env(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let mut folders = vec![
        PathBuf::from("/var/lib/flatpak"),
        home.join(".local/share/flatpak"),
    ];
    folders.extend(from_env("XDG_DATA_HOME").map(|data| data.join("flatpak")));
    folders.extend(from_env("FLATPAK_USER_DIR"));
    let found = custom_installations(custom);
    let complete = found.is_some();
    folders.extend(found.into_iter().flatten());
    let mut seen = HashSet::new();
    folders.retain(|folder| seen.insert(folder.clone()));
    Flatpaks { folders, complete }
}

/// The installations of `/etc/flatpak/installations.d/*.conf`. `None` when one cannot be read, or
/// is on a disk that is not there now.
fn custom_installations(dir: &Path) -> Option<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let mut found = Vec::new();
    for entry in entries {
        let file = entry.ok()?.path();
        if file.extension().is_none_or(|x| x != "conf") {
            continue;
        }
        let md = std::fs::metadata(&file).ok()?;
        if !md.is_file() || md.len() > MAX_ENTRY {
            return None;
        }
        found.extend(parse_installations(&std::fs::read_to_string(&file).ok()?)?);
    }
    let there = |folder: &PathBuf| std::fs::read_dir(folder).is_ok();
    found.iter().all(there).then_some(found)
}

/// `Path=` of every `[Installation "name"]`. `None` when one has no usable path.
fn parse_installations(text: &str) -> Option<Vec<PathBuf>> {
    let mut found: Vec<Option<PathBuf>> = Vec::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line.starts_with("[Installation ");
            if inside {
                found.push(None);
            }
        } else if inside
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "Path"
        {
            // A backslash starts an escape, which nobody needs in such a path.
            let path = Some(value.trim()).filter(|p| p.starts_with('/') && !p.contains('\\'))?;
            *found.last_mut()? = Some(path.into());
        }
    }
    found.into_iter().collect()
}

/// What the package manager says about a menu entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Package {
    name: String,
    version: Option<String>,
    /// Bytes.
    size: u64,
}

struct Menu {
    file: PathBuf,
    name: String,
}

/// Name of the app in a menu entry; `None` for hidden entries and anything not an app.
fn read_menu(file: &Path) -> Option<Menu> {
    let md = std::fs::metadata(file).ok()?;
    if !md.is_file() || md.len() > MAX_ENTRY {
        return None;
    }
    let text = String::from_utf8_lossy(&std::fs::read(file).ok()?).into_owned();
    let group = |line: &&str| *line != "[Desktop Entry]";
    let own: Vec<&str> = text
        .lines()
        .map(str::trim)
        .skip_while(group)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .collect();
    let has = |key: &str, value: &str| {
        own.iter().any(|line| {
            line.split_once('=')
                .is_some_and(|(k, v)| k.trim() == key && v.trim().eq_ignore_ascii_case(value))
        })
    };
    if has("NoDisplay", "true") || !has("Type", "Application") {
        return None;
    }
    let entry = parse_desktop_entry(&text);
    let name = entry.name.as_deref().and_then(clean_text)?;
    (!entry.hidden && entry.exec.is_some()).then(|| Menu {
        file: file.to_path_buf(),
        name,
    })
}

/// Files with an extension in a folder, sorted.
fn files(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == extension))
        .collect();
    found.sort();
    found
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn entry(id: String, name: String) -> AppEntry {
    AppEntry {
        id,
        name,
        version: None,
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
    }
}

/// A data folder, measured later. Links are left out.
fn data_folder(path: PathBuf) -> Vec<super::AppData> {
    std::fs::symlink_metadata(&path)
        .is_ok_and(|m| m.is_dir())
        .then_some(super::AppData { path, size: 0 })
        .into_iter()
        .collect()
}

fn flatpaks(places: &Places) -> Vec<AppEntry> {
    let mut apps = Vec::new();
    for install in &places.flatpak {
        for file in files(&install.join("exports/share/applications"), "desktop") {
            let id = stem(&file);
            let folder = install.join("app").join(&id);
            let Some(menu) = read_menu(&file).filter(|_| folder.is_dir()) else {
                continue;
            };
            apps.push(AppEntry {
                path: Some(folder),
                data: data_folder(places.flatpak_data.join(&id)),
                ..entry(format!("flatpak:{id}"), menu.name)
            });
        }
    }
    apps
}

fn snaps(places: &Places) -> Vec<AppEntry> {
    let mut apps: Vec<AppEntry> = Vec::new();
    for file in files(&places.snap_menu, "desktop") {
        let stem = stem(&file);
        let Some((snap, _)) = stem.split_once('_') else {
            continue;
        };
        let id = format!("snap:{snap}");
        let Some(menu) = read_menu(&file).filter(|_| !apps.iter().any(|a| a.id == id)) else {
            continue;
        };
        let revision = std::fs::read_link(places.snap_root.join(snap).join("current")).ok();
        let revision = revision.and_then(|r| Some(r.file_name()?.to_string_lossy().into_owned()));
        let package = revision.map(|r| places.snap_files.join(format!("{snap}_{r}.snap")));
        apps.push(AppEntry {
            path: package.filter(|p| p.is_file()),
            data: data_folder(places.snap_data.join(snap)),
            ..entry(id, menu.name)
        });
    }
    apps
}

/// Every app, not measured. `packages` tells which package each menu entry belongs to.
fn find(
    places: &Places,
    packages: impl Fn(&[PathBuf]) -> HashMap<PathBuf, Package>,
    has_centre: bool,
) -> Vec<AppEntry> {
    let menus: Vec<Menu> = places
        .menus
        .iter()
        .flat_map(|dir| files(dir, "desktop"))
        .filter_map(|file| read_menu(&file))
        .collect();
    let paths: Vec<PathBuf> = menus.iter().map(|m| m.file.clone()).collect();
    let packages = packages(&paths);
    let mut apps: Vec<AppEntry> = Vec::new();
    let mut listed: Vec<&str> = Vec::new();
    for menu in &menus {
        let Some(package) = packages.get(&menu.file) else {
            apps.push(AppEntry {
                path: Some(menu.file.clone()),
                removal: Removal::None,
                reason: Some(reasons::NO_PACKAGE.into()),
                ..entry(format!("menu:{}", menu.file.display()), menu.name.clone())
            });
            continue;
        };
        // A package with several menu entries is removed as one.
        if listed.contains(&package.name.as_str()) {
            continue;
        }
        listed.push(&package.name);
        apps.push(AppEntry {
            version: package.version.as_deref().and_then(clean_text),
            size: package.size,
            ..entry(format!("package:{}", package.name), menu.name.clone())
        });
    }
    apps.extend(flatpaks(places));
    apps.extend(snaps(places));
    if !has_centre {
        for app in apps.iter_mut().filter(|a| a.removal == Removal::System) {
            app.removal = Removal::None;
            app.reason = Some(reasons::NO_SOFTWARE_CENTRE.into());
        }
    }
    apps
}

/// `dpkg-query -S`: `package[:arch][, other]: /path`.
fn parse_dpkg_owners(output: &str) -> HashMap<PathBuf, String> {
    output
        .lines()
        .filter(|line| !line.starts_with("diversion "))
        .filter_map(|line| {
            let (owners, path) = line.split_once(": ")?;
            let owner = owners.split(", ").next()?;
            Some((PathBuf::from(path), owner.to_string()))
        })
        .collect()
}

/// Lines of `name \t version \t size`, the size in units of `unit` bytes.
fn parse_packages(output: &str, unit: u64) -> Vec<Option<Package>> {
    output
        .lines()
        .map(|line| {
            let [name, version, size] = line.split('\t').collect::<Vec<_>>().try_into().ok()?;
            Some(Package {
                name: name.to_string(),
                version: Some(version.to_string()),
                size: size.parse::<u64>().unwrap_or(0).saturating_mul(unit),
            })
        })
        .collect()
}

#[cfg(target_os = "linux")]
pub(super) use system::{look, open_software_centre};

#[cfg(target_os = "linux")]
mod system {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::time::Duration;

    use rayon::prelude::*;

    use super::{
        FLATPAK_CUSTOM, Package, Places, find, flatpak_installations, parse_dpkg_owners,
        parse_packages,
    };
    use crate::apps::AppEntry;
    use crate::inspect::inspect_with;
    use crate::process::{find_program, run};
    use crate::scan::CancelToken;
    use crate::{Error, Result};

    const TIMEOUT: Duration = Duration::from_secs(10);

    /// Software centres and the arguments that show installed apps. Fixed: nothing from an
    /// app is passed on.
    const CENTRES: &[(&str, &[&str])] = &[
        ("gnome-software", &["--mode=installed"]),
        ("plasma-discover", &["--mode", "installed"]),
        ("mintinstall", &[]),
        ("pamac-manager", &[]),
        ("snap-store", &[]),
        ("io.elementary.appcenter", &[]),
    ];

    fn software_centre() -> Option<(PathBuf, &'static [&'static str])> {
        CENTRES
            .iter()
            .find_map(|(name, args)| Some((find_program(name)?, *args)))
    }

    pub(in crate::apps) fn open_software_centre() -> Result<()> {
        let (program, args) = software_centre()
            .ok_or_else(|| Error::InvalidInput(crate::apps::reasons::NO_SOFTWARE_CENTRE.into()))?;
        std::process::Command::new(&program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| Error::io(program, e))
    }

    fn places() -> Places {
        let home = crate::paths::home_dir().unwrap_or_default();
        let user_data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"));
        Places {
            menus: vec![
                "/usr/share/applications".into(),
                "/usr/local/share/applications".into(),
                user_data.join("applications"),
            ],
            flatpak: flatpak_installations(&home, |v| std::env::var_os(v), FLATPAK_CUSTOM.as_ref())
                .folders,
            flatpak_data: home.join(".var/app"),
            snap_menu: "/var/lib/snapd/desktop/applications".into(),
            snap_files: "/var/lib/snapd/snaps".into(),
            snap_root: "/snap".into(),
            snap_data: home.join("snap"),
        }
    }

    /// The packages that own some files, from dpkg or rpm: one or two quick queries in all.
    fn packages(files: &[PathBuf]) -> HashMap<PathBuf, Package> {
        let paths: Vec<&str> = files.iter().filter_map(|f| f.to_str()).collect();
        if paths.is_empty() {
            return HashMap::new();
        }
        // Both report files without a package as errors, next to the answers for the others.
        let ask = |program: &str, args: &[&str]| {
            let program = find_program(program)?;
            run(&program, args, TIMEOUT).ok().map(|out| out.stdout)
        };
        let mut query = vec!["-S"];
        query.extend(&paths);
        if let Some(owned) = ask("dpkg-query", &query) {
            let owners = parse_dpkg_owners(&owned);
            if !owners.is_empty() {
                let format = "--showformat=${binary:Package}\t${Version}\t${Installed-Size}\n";
                let mut query = vec!["-W", format];
                query.extend(owners.values().map(String::as_str));
                let details = ask("dpkg-query", &query).unwrap_or_default();
                let details: HashMap<String, Package> = parse_packages(&details, 1024)
                    .into_iter()
                    .flatten()
                    .map(|p| (p.name.clone(), p))
                    .collect();
                return owners
                    .into_iter()
                    .map(|(path, name)| {
                        let package = details.get(&name).cloned().unwrap_or(Package {
                            name,
                            ..Package::default()
                        });
                        (path, package)
                    })
                    .collect();
            }
        }
        // One line per file, in order; a file without a package gets a sentence instead.
        let mut query = vec!["-qf", "--qf", "%{NAME}\t%{VERSION}\t%{SIZE}\n"];
        query.extend(&paths);
        let lines = ask("rpm", &query).map(|o| parse_packages(&o, 1));
        let lines = lines.filter(|l| l.len() == paths.len()).unwrap_or_default();
        paths
            .iter()
            .zip(lines)
            .filter_map(|(path, package)| Some((PathBuf::from(path), package?)))
            .collect()
    }

    pub(in crate::apps) fn look(measure: Option<&CancelToken>) -> Result<Vec<AppEntry>> {
        let mut apps = find(&places(), packages, software_centre().is_some());
        let Some(cancel) = measure else {
            return Ok(apps);
        };
        let size = |path: &std::path::Path| match inspect_with(path, cancel, 2) {
            Ok(found) => Ok(found.measure.size),
            Err(Error::Cancelled) => Err(Error::Cancelled),
            Err(_) => Ok(0),
        };
        apps.par_iter_mut().try_for_each(|app| {
            if let Some(path) = app.path.as_deref().filter(|_| app.size == 0) {
                app.size = size(path)?;
            }
            for data in &mut app.data {
                data.size = size(&data.path)?;
                app.data_size += data.size;
            }
            Ok::<(), Error>(())
        })?;
        Ok(apps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn menu(name: &str) -> String {
        format!("[Desktop Entry]\nType=Application\nName={name}\nExec=tool\n")
    }

    fn places(root: &Path) -> Places {
        Places {
            menus: vec![root.join("menus")],
            flatpak: vec![root.join("flatpak")],
            flatpak_data: root.join("home/.var/app"),
            snap_menu: root.join("snap-menu"),
            snap_files: root.join("snaps"),
            snap_root: root.join("snap"),
            snap_data: root.join("home/snap"),
        }
    }

    #[test]
    fn apps_come_from_packages_flatpak_and_snap() {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path();
        write(&t.join("menus/a.desktop"), &menu("Editor"));
        write(&t.join("menus/a2.desktop"), &menu("Editor, new window"));
        write(&t.join("menus/own.desktop"), &menu("Copied"));
        write(
            &t.join("flatpak/exports/share/applications/org.x.App.desktop"),
            &menu("Flat"),
        );
        write(&t.join("flatpak/app/org.x.App/file"), "x");
        write(&t.join("home/.var/app/org.x.App/file"), "x");
        write(
            &t.join("flatpak/exports/share/applications/org.gone.App.desktop"),
            &menu("Gone"),
        );
        write(&t.join("snap-menu/player_player.desktop"), &menu("Player"));
        write(
            &t.join("snap-menu/player_settings.desktop"),
            &menu("Player settings"),
        );
        let packages = |files: &[PathBuf]| {
            files
                .iter()
                .filter(|f| !f.ends_with("own.desktop"))
                .map(|f| {
                    let name = "editor".to_string();
                    (
                        f.clone(),
                        Package {
                            name,
                            version: None,
                            size: 7,
                        },
                    )
                })
                .collect()
        };
        let found = find(&places(t), packages, true);
        let ids: Vec<(&str, Removal)> =
            found.iter().map(|a| (a.name.as_str(), a.removal)).collect();
        assert_eq!(
            ids,
            [
                ("Editor", Removal::System),
                ("Copied", Removal::None),
                ("Flat", Removal::System),
                ("Player", Removal::System),
            ]
        );
        assert_eq!(found[0].size, 7);
        assert_eq!(found[1].reason.as_deref(), Some(reasons::NO_PACKAGE));
        assert_eq!(found[2].data.len(), 1);

        let without = find(&places(t), packages, false);
        assert!(
            without
                .iter()
                .all(|a| a.removal == Removal::None && a.reason.is_some())
        );
    }

    #[test]
    #[cfg_attr(windows, ignore = "the paths start with `/`")]
    fn every_flatpak_installation_is_known_or_the_list_is_not_complete() {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path();
        let custom = t.join("installations.d");
        let look = || {
            let env = |name: &str| match name {
                "XDG_DATA_HOME" => Some(t.join("data").into_os_string()),
                "FLATPAK_USER_DIR" => Some(t.join("user").into_os_string()),
                _ => None,
            };
            flatpak_installations(&t.join("home"), env, &custom)
        };
        let usual = [
            PathBuf::from("/var/lib/flatpak"),
            t.join("home/.local/share/flatpak"),
            t.join("data/flatpak"),
            t.join("user"),
        ];
        let found = look();
        assert!(found.complete);
        assert_eq!(found.folders, usual);
        // The same folder twice, and paths that mean nothing.
        let env = |name: &str| {
            Some(
                if name == "XDG_DATA_HOME" {
                    "/h/.local/share"
                } else {
                    "x"
                }
                .into(),
            )
        };
        let found = flatpak_installations(Path::new("/h"), env, &custom);
        assert_eq!(found.folders.len(), 2);

        let extra = t.join("extra");
        std::fs::create_dir(&extra).unwrap();
        let conf = format!(
            "# Path=/no\n[Installation \"extra\"]\nDisplayName=x\n Path = {}\n[Other]\nPath=/no\n",
            extra.display()
        );
        write(&custom.join("readme.txt"), "[Installation \"x\"]");
        write(&custom.join("a.conf"), &conf);
        let found = look();
        assert!(found.complete);
        assert_eq!(found.folders.last(), Some(&extra));
        // Its disk is not there.
        std::fs::remove_dir(&extra).unwrap();
        assert!(!look().complete);
        std::fs::create_dir(&extra).unwrap();
        for bad in [
            "[Installation \"x\"]\n",
            "[Installation \"x\"]\nPath=here\n",
        ] {
            write(&custom.join("b.conf"), bad);
            let found = look();
            assert!(!found.complete, "{bad}");
            assert_eq!(found.folders, usual);
        }
        std::fs::write(custom.join("b.conf"), b"\xff").unwrap();
        assert!(!look().complete);
        std::fs::remove_dir_all(&custom).unwrap();
        std::fs::write(&custom, "not a folder").unwrap();
        assert!(!look().complete);
    }

    #[test]
    fn entries_that_are_not_apps_are_left_out() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("x.desktop");
        for text in [
            "",
            "Name=x\nExec=x",
            "[Desktop Entry]\nType=Link\nName=x\nExec=x",
            "[Desktop Entry]\nType=Application\nName=x\nExec=x\nNoDisplay=true",
            "[Desktop Entry]\nType=Application\nName=x\nExec=x\nHidden=true",
            "[Desktop Entry]\nType=Application\nName=\u{202e}\nExec=x",
            "[Desktop Entry]\nType=Application\nName=x",
        ] {
            write(&file, text);
            assert!(read_menu(&file).is_none(), "{text:?}");
        }
        // Only the entry's own group counts.
        write(
            &file,
            &format!("{}[Desktop Action a]\nNoDisplay=true\n", menu("Ok")),
        );
        assert_eq!(read_menu(&file).unwrap().name, "Ok");
    }

    #[test]
    fn package_answers_are_parsed() {
        let owners = parse_dpkg_owners(
            "editor:amd64, other: /usr/share/applications/a.desktop\n\
             diversion by x from: /usr/share/applications/b.desktop\nnoise\n",
        );
        assert_eq!(owners.len(), 1);
        assert_eq!(
            owners[Path::new("/usr/share/applications/a.desktop")],
            "editor:amd64"
        );
        let lines = parse_packages("a\t1.0\t12\nfile /x is not owned by any package\n", 1024);
        assert_eq!(lines[0].as_ref().unwrap().size, 12_288);
        assert!(lines[1].is_none());
    }
}
