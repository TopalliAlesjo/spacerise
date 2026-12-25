//! macOS apps: bundles in `/Applications` and `~/Applications`.
//!
//! Everything is read from the disk on each call. Data is matched by exact bundle id, and only
//! when no other installed app has that id or one nested in it (`com.vendor.App.Helper`):
//! those share data. Spotlight tells which apps exist elsewhere and when each was last used. When
//! it cannot, nothing is certain, so the data stays and the reason is given.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rayon::prelude::*;

use super::{
    AppData, AppEntry, Removal, Scope, by_host, data_locations, is_apple, is_spacerise, reasons,
    refusal, unknown_app,
};
use crate::finders::leftovers::running_programs;
use crate::inspect::{Contents, inspect_with};
use crate::permissions::{AccessStatus, full_disk_access_in};
use crate::property_list::read_dictionary;
use crate::safety::{Origin, Refusal, SafetyGuard, check_contents, same_path};
use crate::scan::CancelToken;
use crate::{Error, Result};

/// Threads that walk each app. Apps are measured side by side too, so more do not help.
const WALK_THREADS: usize = 4;

/// How deep, and in how many folders, other copies of an app are looked for.
const MAX_DEPTH: usize = 8;
const MAX_FOLDERS: usize = 20_000;
/// Where an app may hold other apps.
const NESTED_APPS: [&str; 3] = [
    "Contents/Applications",
    "Contents/Helpers",
    "Contents/Library/LoginItems",
];

const ID_ATTR: &str = "kMDItemCFBundleIdentifier";
const USED_ATTR: &str = "kMDItemLastUsedDate";

/// An app bundle in one of the app folders.
struct Found {
    path: PathBuf,
    /// The name Finder shows. Names in the information file could imitate another app.
    name: String,
    bundle_id: Option<String>,
    version: Option<String>,
}

/// An app as Spotlight lists it: path, bundle id and last use.
pub(crate) type Listed = (PathBuf, Option<String>, Option<i64>);

/// What Spotlight said about the apps on this computer.
enum Index {
    /// Only the app folders matter (tests).
    NotAsked,
    /// It is off, failed, or took too long.
    Failed,
    /// The bundles it knows.
    Knows(HashSet<PathBuf>),
}

/// What is installed and running at this moment.
struct Machine {
    apps: Vec<Found>,
    /// Bundles and ids of every app known, these included.
    known: Vec<(PathBuf, String)>,
    index: Index,
    /// Whether the app folders were searched to the end.
    searched: bool,
    last_used: HashMap<PathBuf, i64>,
    running: Vec<PathBuf>,
}

/// Whether a bundle id is made only of what Apple allows, whatever its number of parts.
fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('.').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        })
}

fn is_real_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn is_bundle_name(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("app"))
}

/// Folders directly in `dir`, links left out.
fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().as_encoded_bytes().starts_with(b"."))
        .map(|e| e.path())
        .filter(|p| is_real_folder(p))
        .collect();
    found.sort();
    found
}

fn read_app(path: PathBuf) -> Option<Found> {
    let name = path.file_stem()?.to_string_lossy().into_owned();
    let info = read_dictionary(&path.join("Contents/Info.plist")).unwrap_or_default();
    let text = |key: &str| {
        let value = info.get(key)?.as_string()?.trim();
        (!value.is_empty() && value.len() < 200).then(|| value.to_string())
    };
    Some(Found {
        bundle_id: text("CFBundleIdentifier").filter(|id| is_valid_id(id)),
        version: text("CFBundleShortVersionString").or_else(|| text("CFBundleVersion")),
        name,
        path,
    })
}

/// Apps in the folders, and in the folders directly inside those.
fn find_bundles(folders: &[PathBuf]) -> Vec<Found> {
    let mut found = Vec::new();
    for folder in folders {
        for path in subfolders(folder) {
            if is_bundle_name(&path) {
                found.push(path);
            } else {
                found.extend(subfolders(&path).into_iter().filter(|p| is_bundle_name(p)));
            }
        }
    }
    found.into_iter().filter_map(read_app).collect()
}

/// Bundles deeper in the app folders than an app can be removed from, and those inside other
/// apps: they may share data with one that can. The second value is false when there was too much
/// to look at.
fn find_copies(folders: &[PathBuf]) -> (Vec<Found>, bool) {
    let mut found = Vec::new();
    let mut left = MAX_FOLDERS;
    let mut next: Vec<(PathBuf, usize)> = folders.iter().map(|f| (f.clone(), 0)).collect();
    while let Some((folder, depth)) = next.pop() {
        if left == 0 {
            return (found, false);
        }
        left -= 1;
        for path in subfolders(&folder) {
            if is_bundle_name(&path) {
                next.extend(NESTED_APPS.map(|inside| (path.join(inside), depth + 1)));
                found.extend(read_app(path));
            } else if depth < MAX_DEPTH {
                next.push((path, depth + 1));
            }
        }
    }
    (found, true)
}

/// One line of `mdfind -attr`.
fn parse_spotlight(line: &str) -> Option<Listed> {
    let (rest, used) = line.rsplit_once(&format!("   {USED_ATTR} = "))?;
    let (path, id) = rest.rsplit_once(&format!("   {ID_ATTR} = "))?;
    let id = id.trim();
    Some((
        PathBuf::from(path),
        (id != "(null)").then(|| id.to_string()),
        parse_date(used.trim()),
    ))
}

/// `2026-01-31 10:20:30 +0000` as Unix seconds. Spotlight always prints UTC.
fn parse_date(text: &str) -> Option<i64> {
    let mut words = text.split(' ');
    let (date, time) = (words.next()?, words.next()?);
    if words.next() != Some("+0000") {
        return None;
    }
    let numbers = |text: &str, by: char| -> Option<[i64; 3]> {
        let parts: Vec<i64> = text
            .split(by)
            .map(|p| p.parse().ok())
            .collect::<Option<_>>()?;
        parts.try_into().ok()
    };
    let [year, month, day] = numbers(date, '-')?;
    let [hour, minute, second] = numbers(time, ':')?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || !(1970..=9999).contains(&year) {
        return None;
    }
    // Days since 1970-01-01 (Howard Hinnant's algorithm).
    let y = year - i64::from(month <= 2);
    let year_of_era = y.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = y.div_euclid(400) * 146_097 + day_of_era - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Every app Spotlight knows. Only its index is read, so no folder asks for permission. `None`
/// when it did not answer. An empty answer is one from an index that is off: macOS itself comes
/// with apps.
pub(crate) fn spotlight() -> Option<Vec<Listed>> {
    let out = crate::process::run(
        Path::new("/usr/bin/mdfind"),
        &[
            "-attr",
            ID_ATTR,
            "-attr",
            USED_ATTR,
            "kMDItemContentType == 'com.apple.application-bundle'",
        ],
        Duration::from_secs(10),
    );
    let out = out.ok().filter(|out| out.success)?;
    let apps: Vec<Listed> = out.stdout.lines().filter_map(parse_spotlight).collect();
    (!apps.is_empty()).then_some(apps)
}

/// Asks Spotlight, when apps on the whole computer matter. The outer value is `None` otherwise.
fn ask_spotlight(whole_system: bool) -> Option<Option<Vec<Listed>>> {
    #[cfg(test)]
    if let Some(answer) = tests::fake_spotlight::answer() {
        return Some(answer);
    }
    whole_system.then(spotlight)
}

/// The outermost bundle a program runs from.
fn bundle_of(exe: &Path) -> Option<&Path> {
    exe.ancestors().filter(|a| is_bundle_name(a)).last()
}

impl Machine {
    fn look(guard: &SafetyGuard) -> Machine {
        let places = &guard.config().apps;
        let apps = find_bundles(&places.folders);
        let mut known: Vec<(PathBuf, String)> = apps
            .iter()
            .filter_map(|a| Some((a.path.clone(), a.bundle_id.clone()?)))
            .collect();
        let (copies, searched) = find_copies(&places.folders);
        for copy in copies {
            if !known.iter().any(|(path, _)| *path == copy.path)
                && let Some(id) = copy.bundle_id
            {
                known.push((copy.path, id));
            }
        }
        let mut last_used = HashMap::new();
        let running: Vec<PathBuf> = running_programs()
            .into_iter()
            .filter_map(|(_, exe)| exe)
            .collect();
        let index = match ask_spotlight(places.whole_system) {
            None => Index::NotAsked,
            Some(None) => Index::Failed,
            Some(Some(listed)) => {
                let mut paths = HashSet::new();
                for (path, id, used) in listed {
                    paths.insert(path.clone());
                    if let Some(used) = used {
                        last_used.insert(path.clone(), used);
                    }
                    let in_trash = path.components().any(|c| c.as_os_str() == ".Trash");
                    if let Some(id) = id.filter(|_| !in_trash) {
                        known.push((path, id));
                    }
                }
                Index::Knows(paths)
            }
        };
        if places.whole_system {
            // Apps Spotlight does not index can still be seen running.
            let mut bundles: Vec<&Path> = running.iter().filter_map(|e| bundle_of(e)).collect();
            bundles.sort_unstable();
            bundles.dedup();
            for bundle in bundles {
                if !known.iter().any(|(path, _)| path == bundle)
                    && let Some(id) = read_app(bundle.to_path_buf()).and_then(|a| a.bundle_id)
                {
                    known.push((bundle.to_path_buf(), id));
                }
            }
        }
        Machine {
            apps,
            known,
            index,
            searched,
            last_used,
            running,
        }
    }

    /// The bundle id, made unique when several copies have it (or none).
    fn entry_id(&self, app: &Found) -> String {
        let same = |id: &str| {
            let has = |a: &&Found| {
                a.bundle_id
                    .as_deref()
                    .is_some_and(|b| b.eq_ignore_ascii_case(id))
            };
            self.apps.iter().filter(has).count()
        };
        match &app.bundle_id {
            Some(id) if same(id) == 1 => id.clone(),
            id => format!("{}@{}", id.as_deref().unwrap_or(""), app.path.display()),
        }
    }

    fn is_running(&self, app: &Path) -> bool {
        let real = app.canonicalize().unwrap_or_else(|_| app.to_path_buf());
        self.running.iter().any(|exe| {
            exe.ancestors().any(|a| same_path(a, &real) || same_path(a, app))
                // macOS runs downloaded apps from a hidden copy.
                || (exe.components().any(|c| c.as_os_str() == "AppTranslocation")
                    && bundle_of(exe).and_then(Path::file_name) == app.file_name())
        })
    }

    /// Whether another app has this id or one nested in it, either way round.
    fn shares_data(&self, app: &Path, id: &str) -> bool {
        let id = id.to_ascii_lowercase();
        self.known.iter().any(|(path, other)| {
            let other = other.to_ascii_lowercase();
            let related = other == id
                || other.starts_with(&format!("{id}."))
                || id.starts_with(&format!("{other}."));
            // Two-part ids (`com.vendor`) say nothing about the apps below them.
            let related = related && other.split('.').count() > 2;
            related && !path.ancestors().any(|a| same_path(a, app))
        })
    }

    /// Whether another copy of this app would have been seen. An index that does not even list
    /// this one is not complete.
    fn sees_copies(&self, app: &Path) -> bool {
        self.searched
            && match &self.index {
                Index::NotAsked => true,
                Index::Failed => false,
                Index::Knows(paths) => {
                    paths.contains(app) || paths.iter().any(|p| same_path(p, app))
                }
            }
    }

    /// Existing data named after this app that no app known uses too. It is certainly its own
    /// only if [`Machine::sees_copies`].
    fn data(&self, app: &Found, home: &Path) -> Vec<PathBuf> {
        let Some(id) = &app.bundle_id else {
            return Vec::new();
        };
        let mut paths = data_locations(home, id);
        if paths.is_empty() || self.shares_data(&app.path, id) {
            return Vec::new();
        }
        let by_host = by_host(home);
        paths.extend(
            std::fs::read_dir(&by_host)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| {
                    e.file_name()
                        .to_str()
                        .is_some_and(|n| super::is_by_host_name(n, id))
                })
                .map(|e| e.path()),
        );
        paths.retain(|p| std::fs::symlink_metadata(p).is_ok_and(|m| !m.file_type().is_symlink()));
        paths.sort();
        paths
    }

    /// What uninstalling `app` may touch, or why it stays. Does not look inside the bundle.
    fn scope(&self, app: &Found, guard: &SafetyGuard) -> std::result::Result<Scope, Refusal> {
        let me = std::env::current_exe().and_then(|e| e.canonicalize()).ok();
        let is_me = me.is_some_and(|exe| exe.ancestors().any(|a| same_path(a, &app.path)));
        if is_me || app.bundle_id.as_deref().is_some_and(is_spacerise) {
            return Err(refusal(reasons::SPACERISE));
        }
        let Some(id) = &app.bundle_id else {
            return Err(refusal(reasons::NO_INFO));
        };
        if is_apple(id) {
            return Err(refusal(reasons::APPLE));
        }
        let data = self.data(app, &guard.config().home);
        let (data, unsure) = if self.sees_copies(&app.path) {
            (data, Vec::new())
        } else {
            (Vec::new(), data)
        };
        let scope = Scope {
            app: app.path.clone(),
            id: id.clone(),
            data,
            unsure,
        };
        guard.precheck_app(&app.path, &scope)?;
        if self.is_running(&app.path) {
            return Err(refusal(reasons::RUNNING));
        }
        Ok(scope)
    }
}

/// The app with this id and what may go with it. The id is only looked up in a fresh list.
pub(super) fn scope_for(
    id: &str,
    guard: &SafetyGuard,
) -> Result<(PathBuf, std::result::Result<Scope, Refusal>)> {
    let machine = Machine::look(guard);
    let app = machine
        .apps
        .iter()
        .find(|a| machine.entry_id(a) == id)
        .ok_or_else(|| unknown_app(id))?;
    Ok((app.path.clone(), machine.scope(app, guard)))
}

pub(super) fn recheck(scope: &Scope, guard: &SafetyGuard) -> std::result::Result<(), Refusal> {
    let machine = Machine::look(guard);
    let app = machine
        .apps
        .iter()
        .find(|a| a.path == scope.app)
        .ok_or(Refusal::Missing)?;
    let now = machine.scope(app, guard)?;
    if !scope.data.is_empty() && !now.unsure.is_empty() {
        return Err(refusal(reasons::DATA_UNSURE));
    }
    // Data that is gone by now is no longer there to protect.
    let still_owned = |d: &PathBuf| now.data.contains(d) || std::fs::symlink_metadata(d).is_err();
    if now.id == scope.id && scope.data.iter().all(still_owned) {
        Ok(())
    } else {
        Err(Refusal::Changed)
    }
}

/// Background services that belong to an app, by label.
struct Services(Vec<Service>);

struct Service {
    label: String,
    program: Option<PathBuf>,
    apps: Vec<String>,
}

impl Services {
    fn look(guard: &SafetyGuard) -> Services {
        let config = guard.config();
        let mut dirs = vec![config.home.join("Library/LaunchAgents")];
        if config.apps.whole_system {
            dirs.push("/Library/LaunchAgents".into());
            dirs.push("/Library/LaunchDaemons".into());
        }
        let files = dirs.iter().filter_map(|d| std::fs::read_dir(d).ok());
        let services = files.flatten().flatten().filter_map(|e| {
            let plist = read_dictionary(&e.path())?;
            let text = |v: &plist::Value| v.as_string().map(str::to_string);
            let list = |key: &str| -> Vec<String> {
                match plist.get(key) {
                    Some(plist::Value::Array(all)) => all.iter().filter_map(text).collect(),
                    Some(one) => text(one).into_iter().collect(),
                    None => Vec::new(),
                }
            };
            Some(Service {
                label: text(plist.get("Label")?)?,
                program: plist
                    .get("Program")
                    .and_then(text)
                    .or_else(|| list("ProgramArguments").into_iter().next())
                    .map(PathBuf::from),
                apps: list("AssociatedBundleIdentifiers"),
            })
        });
        let mut services: Vec<Service> = services.collect();
        services.sort_by(|a, b| a.label.cmp(&b.label));
        Services(services)
    }

    fn of(&self, app: &Found) -> Vec<String> {
        let id = app.bundle_id.as_deref();
        let is_its = |s: &&Service| {
            s.program
                .as_ref()
                .is_some_and(|p| p.ancestors().any(|a| same_path(a, &app.path)))
                || id.is_some_and(|id| {
                    s.label.eq_ignore_ascii_case(id)
                        || s.apps.iter().any(|a| a.eq_ignore_ascii_case(id))
                })
        };
        self.0
            .iter()
            .filter(is_its)
            .map(|s| s.label.clone())
            .collect()
    }
}

/// Lists the apps. Without a token nothing is measured.
pub(super) fn look(guard: &SafetyGuard, measure: Option<&CancelToken>) -> Result<Vec<AppEntry>> {
    let machine = Machine::look(guard);
    let services = Services::look(guard);
    let home = &guard.config().home;
    // Without Full Disk Access, looking into another app's container makes macOS ask for
    // permission: a list must not do that. Such containers are listed with size 0.
    let containers = home.join("Library/Containers");
    let may_open_containers = full_disk_access_in(home) != AccessStatus::Denied;

    let entry = |app: &Found| -> Result<AppEntry> {
        let own = machine.data(app, home);
        let unsure = !own.is_empty() && !machine.sees_copies(&app.path);
        let mut data: Vec<AppData> = own
            .into_iter()
            .filter(|_| !unsure)
            .map(|path| AppData { path, size: 0 })
            .collect();
        let mut size = 0;
        let mut contents = Contents::default();
        if let Some(cancel) = measure {
            // An app that disappears meanwhile, or cannot be read, keeps size 0.
            match inspect_with(&app.path, cancel, WALK_THREADS) {
                Ok(found) => (size, contents) = (found.measure.size, found.contents),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(_) => {}
            }
            for item in &mut data {
                if !may_open_containers && item.path.starts_with(&containers) {
                    continue;
                }
                match inspect_with(&item.path, cancel, WALK_THREADS) {
                    Ok(found) => item.size = found.measure.size,
                    Err(Error::Cancelled) => return Err(Error::Cancelled),
                    Err(_) => {}
                }
            }
        }
        let blocked = machine
            .scope(app, guard)
            .and_then(|_| check_contents(&contents, Origin::Uninstall))
            .err();
        Ok(AppEntry {
            id: machine.entry_id(app),
            name: app.name.clone(),
            version: app.version.clone(),
            publisher: None,
            path: Some(app.path.clone()),
            size,
            data_size: data.iter().map(|d| d.size).sum(),
            data,
            data_reason: unsure.then(|| reasons::DATA_UNSURE.to_string()),
            last_used: machine.last_used.get(&app.path).copied(),
            running: machine.is_running(&app.path),
            removal: if blocked.is_some() {
                Removal::None
            } else {
                Removal::Trash
            },
            reason: blocked.map(|r| r.to_string()),
            startup_items: services.of(app),
        })
    };
    machine.apps.par_iter().map(entry).collect()
}

#[cfg(test)]
#[path = "macos_tests.rs"]
mod tests;
