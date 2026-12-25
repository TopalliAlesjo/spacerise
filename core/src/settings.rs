//! User settings, stored as JSON in Spacerise's config folder.
//!
//! The main setting is the list of **protected folders**: folders the user never wants
//! cleaned. The safety guard refuses them, everything inside them, and any folder that
//! contains one, whatever proposes the deletion (rules, finders or the user by hand).

use std::fs::File;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const FILE_NAME: &str = "settings.json";

/// Spacerise's settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Folders (or files) that are never cleaned.
    #[serde(with = "crate::path_serde")]
    pub protected: Vec<PathBuf>,
    /// "Don't ask again" for Force: skip the confirmation when forced items go to the trash.
    /// Permanent deletion always asks.
    pub force_without_asking: bool,
    /// Keep folder sizes after each scan to show what changed since the previous one
    /// (see [`crate::snapshot`]).
    pub keep_scan_history: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            protected: Vec::new(),
            force_without_asking: false,
            keep_scan_history: true,
        }
    }
}

/// Where the settings file lives: `<config dir>/settings.json`.
pub fn settings_path() -> Option<PathBuf> {
    crate::paths::config_dir().map(|d| d.join(FILE_NAME))
}

/// Whether file names ignore letter case by default on this system.
const CASE_INSENSITIVE: bool = cfg!(any(target_os = "macos", windows));

/// `canonicalize`, without the `\\\\?\\` prefix Windows adds (it would never match a path the
/// user types).
fn canonical(path: &Path) -> Option<PathBuf> {
    let real = path.canonicalize().ok()?;
    if cfg!(windows)
        && let Some(rest) = real.to_str().and_then(|s| s.strip_prefix(r"\\?\"))
    {
        if let Some(share) = rest.strip_prefix(r"UNC\") {
            return Some(PathBuf::from(format!(r"\\{share}")));
        }
        if rest.as_bytes().get(1) == Some(&b':') {
            return Some(PathBuf::from(rest));
        }
    }
    Some(real)
}

/// Drops trailing separators and `.`, and resolves `..` the way the system does: a symlink
/// before a `..` is followed first. The last component is never followed, so a symlink stays
/// the link itself. Where a folder no longer exists, `..` just drops its name. Relative paths
/// are returned as they are.
///
/// This is one guess at what a path means, fine for display and comparison. What is protected
/// goes through [`readings`] instead.
pub fn resolve_dots(path: &Path) -> PathBuf {
    if !path.is_absolute() {
        return path.to_path_buf();
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if let Some(real) = canonical(&out) {
                    out = real;
                }
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// `..` just drops the name before it, whatever is on disk.
fn drop_dots(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Where a path whose target is missing would lead: the first link in it that cannot be
/// followed, replaced by what it names.
fn follow_dangling(path: &Path) -> Option<PathBuf> {
    let link = path
        .ancestors()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .find(|p| p.canonicalize().is_err())?;
    let target = std::fs::read_link(link).ok()?;
    let rest = path.strip_prefix(link).ok()?;
    let mut place = drop_dots(&link.parent()?.join(target));
    // Joining an empty rest would add a trailing slash, which makes the system follow the next
    // link instead of reading it.
    place.extend(rest.components());
    Some(place)
}

/// Every location a path may mean. Without `..` that is the path itself. With it, both the
/// folder above the written name and the one above the place a link leads to, even when that
/// place is missing right now (an unplugged disk).
pub fn readings(path: &Path) -> Vec<PathBuf> {
    fn add(all: &mut Vec<PathBuf>, path: PathBuf) {
        if !all.contains(&path) {
            all.push(path);
        }
    }
    let mut found = vec![PathBuf::new()];
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                let mut above = Vec::new();
                for place in &found {
                    let mut places = vec![place.clone()];
                    // Links to missing links: follow a few.
                    while places.len() < 16
                        && let Some(next) = places.last().and_then(|p| follow_dangling(p))
                        && !places.contains(&next)
                    {
                        places.push(next);
                    }
                    places.extend(places.last().and_then(|p| canonical(p)));
                    for mut place in places {
                        place.pop();
                        add(&mut above, place);
                    }
                }
                found = above;
            }
            other => found.iter_mut().for_each(|p| p.push(other)),
        }
    }
    found
}

/// The one name of a location: [`resolve_dots`], then symlinks in the folders above it and
/// the real letter case, as far as the path exists. A symlink itself is not followed.
pub fn normalize_path(path: &Path) -> PathBuf {
    let path = resolve_dots(path);
    let is_link = std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
    if !is_link && let Some(real) = canonical(&path) {
        return real;
    }
    // A link, or something missing: resolve the deepest folder above it that exists.
    let mut names = Vec::new();
    let mut current = path.as_path();
    while let (Some(parent), Some(name)) = (current.parent(), current.file_name()) {
        names.push(name);
        if let Some(real) = canonical(parent) {
            return names.iter().rev().fold(real, |p, n| p.join(n));
        }
        current = parent;
    }
    path
}

/// Whether two normalised paths name the same entry on this system.
pub fn same_entry(a: &Path, b: &Path) -> bool {
    a == b
        || (CASE_INSENSITIVE
            && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase())
}

impl Settings {
    /// Loads the settings, or defaults if there are none yet. A damaged file is reported,
    /// never silently replaced.
    pub fn load() -> Result<Settings> {
        match settings_path() {
            Some(path) => Settings::load_from(&path),
            None => Ok(Settings::default()),
        }
    }

    /// Loads settings from an explicit file (tests).
    pub fn load_from(path: &Path) -> Result<Settings> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                // Entries stay exactly as saved: the guard works out what they mean.
                Ok(serde_json::from_str(&text)?)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(Error::io(path, e)),
        }
    }

    /// Whether the user lets Spacerise keep what it needs to show what changed. Settings that
    /// cannot be read may say no, so then the answer is no.
    pub fn keeps_history() -> bool {
        Settings::load().is_ok_and(|s| s.keep_scan_history)
    }

    /// Changes the settings: loads them, applies `change` and saves the result. Other changes, also
    /// by other Spacerise processes, wait until this one is done, so none is lost. Returns the
    /// settings as they are now, and what `change` returned; when it fails nothing is saved.
    pub fn update<T>(change: impl FnOnce(&mut Settings) -> Result<T>) -> Result<(Settings, T)> {
        let path = settings_path().ok_or(Error::NoHome)?;
        Settings::update_at(&path, change)
    }

    fn update_at<T>(
        path: &Path,
        change: impl FnOnce(&mut Settings) -> Result<T>,
    ) -> Result<(Settings, T)> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        // A file of its own, never deleted: the settings file is replaced by every save.
        let lock = path.with_extension("json.lock");
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock)
            .map_err(|e| Error::io(&lock, e))?;
        // Without locks (some network disks) settings can still be changed, one at a time.
        let _ = file.lock();
        let before = Settings::load_from(path)?;
        let mut settings = before.clone();
        let result = change(&mut settings)?;
        if settings != before {
            settings.save_to(path)?;
        }
        Ok((settings, result))
    }

    /// Saves settings to an explicit file, atomically. To change the user's settings, use
    /// [`Settings::update`].
    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        crate::atomic_file::replace(path, &serde_json::to_string_pretty(self)?)
    }

    /// Adds a protected folder (absolute), as written: a link in it may lead elsewhere one
    /// day, and both the written name and where it leads are protected. Returns `false` if
    /// that name was already covered by an entry.
    pub fn protect(&mut self, path: &Path) -> Result<bool> {
        if !path.is_absolute() {
            return Err(Error::InvalidInput(format!(
                "{} is not an absolute path",
                path.display()
            )));
        }
        let path: PathBuf = path.components().collect();
        // Only what an entry covers by its text alone counts, never where links lead today.
        let covered = |p: &PathBuf| {
            same_entry(&p.components().collect::<PathBuf>(), &path)
                || same_entry(&drop_dots(p), &path)
        };
        if self.protected.iter().any(covered) {
            return Ok(false);
        }
        self.protected.push(path);
        self.protected.sort();
        Ok(true)
    }

    /// The entry that still protects this place in some way, by its name or where it leads.
    pub fn covering(&self, path: &Path) -> Option<&PathBuf> {
        let forms = |p: &Path| -> Vec<PathBuf> {
            let found = readings(p);
            let real: Vec<PathBuf> = found.iter().map(|p| normalize_path(p)).collect();
            [found, real].concat()
        };
        let wanted = forms(path);
        self.protected.iter().find(|entry| {
            forms(entry)
                .iter()
                .any(|a| wanted.iter().any(|b| same_entry(a, b)))
        })
    }

    /// Removes a protected folder. The entry written the same way goes; if there is none,
    /// those that name the same place in another way. Returns `false` if it was not there.
    pub fn unprotect(&mut self, path: &Path) -> bool {
        let forms: [fn(&Path) -> PathBuf; 3] =
            [|p| p.components().collect(), drop_dots, normalize_path];
        for form in forms {
            let wanted = form(path);
            let before = self.protected.len();
            self.protected.retain(|p| !same_entry(&form(p), &wanted));
            if self.protected.len() != before {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_ignores_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("cfg/settings.json");
        let mut settings = Settings::load_from(&file).unwrap();
        assert!(settings.protected.is_empty());
        let target = dir.path().join("Photos");
        assert!(settings.protect(&target).unwrap());
        assert!(!settings.protect(&target).unwrap());
        settings.save_to(&file).unwrap();
        let loaded = Settings::load_from(&file).unwrap();
        assert_eq!(loaded.protected, vec![target.clone()]);
        let mut loaded = loaded;
        assert!(loaded.unprotect(&target));
        assert!(!loaded.unprotect(&target));
    }

    #[test]
    fn simultaneous_updates_are_all_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("cfg/settings.json");
        std::thread::scope(|scope| {
            for i in 0..16 {
                let (file, folder) = (&file, dir.path().join(i.to_string()));
                scope.spawn(move || Settings::update_at(file, |s| s.protect(&folder)).unwrap());
            }
        });
        assert_eq!(Settings::load_from(&file).unwrap().protected.len(), 16);
    }

    #[test]
    fn a_failed_update_saves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let failed = Settings::update_at(&file, |s| {
            s.force_without_asking = true;
            s.protect(Path::new("relative"))
        });
        assert!(failed.is_err() && !file.exists());
        std::fs::write(&file, "{ not json").unwrap();
        assert!(Settings::update_at(&file, |_| Ok(())).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ not json");
    }

    #[test]
    fn older_files_get_defaults_for_new_settings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{ "protected": [] }"#).unwrap();
        let settings = Settings::load_from(&file).unwrap();
        assert!(settings.keep_scan_history);
        assert!(!settings.force_without_asking);
    }

    #[test]
    fn rejects_relative_paths_and_reports_damaged_files() {
        let mut settings = Settings::default();
        assert!(settings.protect(Path::new("relative")).is_err());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, "{ not json").unwrap();
        assert!(Settings::load_from(&file).is_err());
    }

    #[test]
    fn entries_are_kept_as_written_and_found_in_any_form() {
        let dir = tempfile::tempdir().unwrap();
        let keep = dir.path().join("keep");
        std::fs::create_dir_all(dir.path().join("work")).unwrap();
        std::fs::create_dir_all(&keep).unwrap();
        let dotted = dir.path().join("work").join("..").join("keep");
        let mut settings = Settings::default();
        assert!(settings.protect(&dotted).unwrap());
        assert_eq!(settings.protected, vec![dotted]);
        assert!(!settings.protect(&keep).unwrap(), "already covered");
        // Still found when the folder in the middle, or the folder itself, is gone.
        std::fs::remove_dir(dir.path().join("work")).unwrap();
        std::fs::remove_dir(&keep).unwrap();
        assert!(settings.unprotect(&keep));
        assert!(settings.protected.is_empty());
    }

    #[test]
    fn loading_and_saving_never_rewrites_entries() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let written = vec![
            dir.path().join("gone").join("..").join("keep"),
            dir.path().join("a"),
        ];
        let old = Settings {
            protected: written.clone(),
            ..Settings::default()
        };
        old.save_to(&file).unwrap();
        let loaded = Settings::load_from(&file).unwrap();
        loaded.save_to(&file).unwrap();
        let mut loaded = Settings::load_from(&file).unwrap();
        assert_eq!(loaded.protected, written);
        assert!(loaded.unprotect(&dir.path().join("keep")));
    }

    #[cfg(unix)]
    #[test]
    fn a_name_through_a_link_and_its_target_are_separate_entries() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("a/p")).unwrap();
        std::os::unix::fs::symlink("a", dir.path().join("cur")).unwrap();
        let (linked, real) = (dir.path().join("cur/p"), dir.path().join("a/p"));
        let mut settings = Settings::default();
        assert!(settings.protect(&linked).unwrap());
        assert!(settings.protect(&real).unwrap(), "the link may change");
        // Removing one leaves the other.
        assert!(settings.unprotect(&linked));
        assert_eq!(settings.protected, vec![real.clone()]);
        assert_eq!(settings.covering(&linked), Some(&real));
        // The other form is found when there is no exact entry.
        assert!(settings.unprotect(&linked));
        assert!(settings.protected.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn dots_after_a_link_have_several_readings() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("data/inner")).unwrap();
        for (link, target) in [
            ("ok", "data/inner"),
            ("away", "disk/inner"),
            ("far", "away"),
        ] {
            std::os::unix::fs::symlink(target, root.join(link)).unwrap();
        }
        let read = |p: &str| readings(&root.join(p));
        assert_eq!(read("ok/../x"), [root.join("x"), root.join("data/x")]);
        // The disk is not plugged in: where the link leads still counts.
        assert_eq!(read("away/../x"), [root.join("x"), root.join("disk/x")]);
        assert_eq!(read("far/../x"), [root.join("x"), root.join("disk/x")]);
        assert_eq!(read("ok/x/"), [root.join("ok/x")]);
        assert_eq!(read("gone/../x"), [root.join("x")]);
    }

    #[test]
    fn letter_case_follows_the_file_system() {
        let a = Path::new("/data/Keep");
        let b = Path::new("/data/keep");
        assert_eq!(same_entry(a, b), CASE_INSENSITIVE);
        assert!(same_entry(a, a));
    }

    #[cfg(unix)]
    #[test]
    fn dots_after_a_symlink_follow_it_but_the_last_link_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("data/inner")).unwrap();
        std::os::unix::fs::symlink(root.join("data/inner"), root.join("link")).unwrap();
        // The system resolves `link/..` to `data`, not to the folder holding the link.
        assert_eq!(resolve_dots(&root.join("link/../x")), root.join("data/x"));
        assert_eq!(resolve_dots(&root.join("link/")), root.join("link"));
        assert_eq!(normalize_path(&root.join("link/")), root.join("link"));
        assert_eq!(
            normalize_path(&root.join("link/y")),
            root.join("data/inner/y")
        );
        assert_eq!(resolve_dots(Path::new("/../..")), Path::new("/"));
    }
}
