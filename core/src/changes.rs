//! What changed on this computer: apps installed, updated, removed or grown, and programs that
//! began to start by themselves.
//!
//! There is no background service. Whenever the apps or the startup programs are listed, the list
//! is compared with the one before, so the time of a change is when it was noticed. The last lists
//! and the changes live in one file in Spacerise's data folder, which follows the "keep scan
//! history" setting.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::apps::AppEntry;
use crate::startup::StartupItem;
use crate::{Error, Result};

const FILE_NAME: &str = "changes.json";
/// How long changes are kept.
pub const KEEP_SECS: i64 = 90 * 86_400;
const MAX_EVENTS: usize = 500;
/// An app is reported when it takes this much more than when it was last reported or seen smaller.
pub const GROWTH: u64 = 1_000_000_000;

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    /// A new app.
    Installed,
    /// An app has another version.
    Updated,
    /// An app is gone.
    Removed,
    /// An app and its data take at least [`GROWTH`] more.
    Grew,
    /// A program now starts by itself.
    StartsItself,
}

/// One change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeEvent {
    /// When it was noticed, Unix seconds.
    pub time: i64,
    /// What happened.
    pub kind: ChangeKind,
    /// Name of the app or program.
    pub name: String,
    /// Updated: the version before, when known.
    pub from: Option<String>,
    /// Installed and updated: the version now, when known.
    pub to: Option<String>,
    /// Installed and removed: its size, 0 when unknown. Grew: how much more it takes.
    pub bytes: u64,
}

/// The changes so far.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentChanges {
    /// When Spacerise began to compare, Unix seconds. `None`: it has nothing to compare with yet.
    pub since: Option<i64>,
    /// Newest first.
    pub events: Vec<ChangeEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct KnownApp {
    id: String,
    name: String,
    version: Option<String>,
    /// Smallest size since growth was last reported; 0 when never measured.
    size: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    since: Option<i64>,
    apps: Option<Vec<KnownApp>>,
    /// Ids of startup programs.
    startup: Option<Vec<String>>,
    /// Oldest first.
    events: Vec<ChangeEvent>,
}

/// The file with the last lists and the changes.
#[derive(Debug, Clone)]
pub struct ChangeLog {
    path: PathBuf,
}

/// Apps and startup programs are listed at the same time: one writer at a time.
static WRITING: Mutex<()> = Mutex::new(());

impl ChangeLog {
    /// The log in Spacerise's data folder.
    pub fn open_default() -> Option<ChangeLog> {
        crate::paths::data_dir().map(|d| ChangeLog::at(d.join(FILE_NAME)))
    }

    /// A log at an explicit path (tests).
    pub fn at(path: impl Into<PathBuf>) -> ChangeLog {
        ChangeLog { path: path.into() }
    }

    /// A missing or damaged file counts as nothing known.
    fn read(&self) -> State {
        std::fs::read(&self.path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    /// The changes of the last [`KEEP_SECS`].
    pub fn load(&self, now: i64) -> RecentChanges {
        let mut state = self.read();
        forget_old(&mut state.events, now);
        state.events.reverse();
        RecentChanges {
            since: state.since,
            events: state.events,
        }
    }

    /// Compares the installed apps, as [`crate::apps::list_apps`] gives them, with the last list.
    pub fn record_apps(&self, apps: &[AppEntry], now: i64) -> Result<()> {
        self.update(now, |state| compare_apps(state, apps, now))
    }

    /// Compares the programs that start by themselves with the last list.
    pub fn record_startup(&self, items: &[StartupItem], now: i64) -> Result<()> {
        self.update(now, |state| compare_startup(state, items, now))
    }

    fn update(&self, now: i64, change: impl FnOnce(&mut State)) -> Result<()> {
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut state = self.read();
        change(&mut state);
        state.since.get_or_insert(now);
        forget_old(&mut state.events, now);
        let dir = self.path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(&state)?).map_err(|e| Error::io(&tmp, e))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| Error::io(&self.path, e))
    }

    /// Deletes the log.
    pub fn clear(&self) -> Result<()> {
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(&self.path, e)),
            _ => Ok(()),
        }
    }
}

fn forget_old(events: &mut Vec<ChangeEvent>, now: i64) {
    // Times later than now come from a clock that was wrong.
    events.retain(|e| e.time <= now && e.time > now - KEEP_SECS);
    let extra = events.len().saturating_sub(MAX_EVENTS);
    events.drain(..extra);
}

/// Which list of the system an id comes from: `HKLM:Editor`, `Store:...`. Bundle ids have none.
fn source(id: &str) -> &str {
    id.split_once(':').map_or("", |(source, _)| source)
}

/// Sources that had several entries and now have none. It is far more likely that the system did
/// not answer than that all of them went at once, so nothing is concluded from it.
fn silent_sources<'a>(before: &[&'a str], now: &[&str]) -> HashSet<&'a str> {
    let answered: HashSet<&str> = now.iter().map(|id| source(id)).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for id in before {
        *counts.entry(source(id)).or_default() += 1;
    }
    counts
        .into_iter()
        .filter(|(source, count)| *count > 1 && !answered.contains(source))
        .map(|(source, _)| source)
        .collect()
}

fn compare_apps(state: &mut State, apps: &[AppEntry], now: i64) {
    let known = |app: &AppEntry| KnownApp {
        id: app.id.clone(),
        name: app.name.clone(),
        version: app.version.clone(),
        size: app.total_size(),
    };
    let Some(before) = state.apps.take() else {
        state.apps = Some(apps.iter().map(known).collect());
        return;
    };
    let ids: Vec<&str> = apps.iter().map(|a| a.id.as_str()).collect();
    let old_ids: Vec<&str> = before.iter().map(|a| a.id.as_str()).collect();
    let silent = silent_sources(&old_ids, &ids);
    let present: HashSet<&str> = ids.into_iter().collect();
    let (mut kept, mut gone): (Vec<&KnownApp>, Vec<&KnownApp>) =
        before.iter().partition(|a| present.contains(a.id.as_str()));
    let (unknown, gone_for_good): (Vec<_>, Vec<_>) =
        gone.drain(..).partition(|a| silent.contains(source(&a.id)));
    gone = gone_for_good;

    let mut events = Vec::new();
    let mut add = |kind, name: &str, from: Option<&String>, to: Option<&String>, bytes| {
        events.push(ChangeEvent {
            time: now,
            kind,
            name: name.to_string(),
            from: from.cloned(),
            to: to.cloned(),
            bytes,
        });
    };
    let mut next = Vec::with_capacity(apps.len());
    for app in apps {
        let mut entry = known(app);
        let old = kept.iter().position(|a| a.id == app.id).map_or_else(
            // Some installers give every version an id of its own.
            || {
                let same = gone.iter().position(|a| a.name == app.name)?;
                Some(gone.swap_remove(same))
            },
            |i| Some(kept.swap_remove(i)),
        );
        match old {
            None => add(
                ChangeKind::Installed,
                &app.name,
                None,
                app.version.as_ref(),
                entry.size,
            ),
            Some(old) => {
                if app.version.is_some() && old.version.is_some() && app.version != old.version {
                    let (from, to) = (old.version.as_ref(), app.version.as_ref());
                    add(ChangeKind::Updated, &app.name, from, to, 0);
                }
                if old.size > 0 && entry.size >= old.size.saturating_add(GROWTH) {
                    let more = entry.size - old.size;
                    add(ChangeKind::Grew, &app.name, None, None, more);
                } else if old.size > 0 && (entry.size == 0 || entry.size > old.size) {
                    // Slow growth adds up until it is worth a line.
                    entry.size = old.size;
                }
            }
        }
        next.push(entry);
    }
    for app in gone {
        add(ChangeKind::Removed, &app.name, None, None, app.size);
    }
    next.extend(unknown.into_iter().cloned());
    state.apps = Some(next);
    state.events.append(&mut events);
}

fn compare_startup(state: &mut State, items: &[StartupItem], now: i64) {
    let mut next: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
    if let Some(before) = state.startup.take() {
        let old_ids: Vec<&str> = before.iter().map(String::as_str).collect();
        let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
        let silent = silent_sources(&old_ids, &ids);
        let known: HashSet<&str> = old_ids.iter().copied().collect();
        for item in items {
            if item.enabled && !known.contains(item.id.as_str()) {
                state.events.push(ChangeEvent {
                    time: now,
                    kind: ChangeKind::StartsItself,
                    name: item.name.clone(),
                    from: None,
                    to: None,
                    bytes: 0,
                });
            }
        }
        let unknown = old_ids.iter().filter(|id| silent.contains(source(id)));
        next.extend(unknown.map(ToString::to_string));
    }
    state.startup = Some(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::Removal;
    use crate::startup::StartupKind;

    const GB: u64 = 1_000_000_000;

    fn app(id: &str, version: &str, size: u64) -> AppEntry {
        AppEntry {
            id: id.into(),
            name: id.rsplit(':').next().unwrap_or(id).to_uppercase(),
            version: (!version.is_empty()).then(|| version.into()),
            publisher: None,
            path: None,
            size,
            data_size: 0,
            data: Vec::new(),
            data_reason: None,
            last_used: None,
            running: false,
            removal: Removal::None,
            reason: None,
            startup_items: Vec::new(),
        }
    }

    fn item(id: &str, enabled: bool) -> StartupItem {
        StartupItem::new(
            id.into(),
            id.into(),
            StartupKind::RunEntry,
            String::new(),
            enabled,
        )
    }

    fn log() -> (tempfile::TempDir, ChangeLog) {
        let dir = tempfile::tempdir().unwrap();
        let log = ChangeLog::at(dir.path().join("data/changes.json"));
        (dir, log)
    }

    fn seen(log: &ChangeLog, now: i64) -> Vec<(ChangeKind, String, u64)> {
        let events = log.load(now).events.into_iter();
        events.map(|e| (e.kind, e.name, e.bytes)).collect()
    }

    #[test]
    fn the_first_list_is_only_a_start() {
        let (_dir, log) = log();
        assert_eq!(log.load(5), RecentChanges::default());
        log.record_apps(&[app("a", "1", GB)], 10).unwrap();
        log.record_startup(&[item("x", true)], 11).unwrap();
        let changes = log.load(12);
        assert_eq!(changes.since, Some(10));
        assert!(changes.events.is_empty());
        log.clear().unwrap();
        log.clear().unwrap();
        assert_eq!(log.load(12).since, None);
    }

    #[test]
    fn installed_updated_and_removed() {
        let (_dir, log) = log();
        log.record_apps(&[app("a", "1", GB), app("b", "1", 5)], 10)
            .unwrap();
        log.record_apps(&[app("a", "2", GB), app("c", "7", 9)], 20)
            .unwrap();
        let events = log.load(20).events;
        assert_eq!(
            seen(&log, 20),
            [
                (ChangeKind::Removed, "B".into(), 5),
                (ChangeKind::Installed, "C".into(), 9),
                (ChangeKind::Updated, "A".into(), 0),
            ]
        );
        assert_eq!(events[2].from.as_deref(), Some("1"));
        assert_eq!(events[2].to.as_deref(), Some("2"));
        // The same list again: nothing new.
        log.record_apps(&[app("c", "7", 9), app("a", "2", GB)], 30)
            .unwrap();
        assert_eq!(log.load(30).events.len(), 3);
    }

    #[test]
    fn a_new_id_with_the_same_name_is_an_update() {
        let (_dir, log) = log();
        let named = |id: &str, version: &str| AppEntry {
            name: "Editor".into(),
            ..app(id, version, 0)
        };
        log.record_apps(&[named("HKLM:{1}", "1")], 10).unwrap();
        log.record_apps(&[named("HKLM:{2}", "2")], 20).unwrap();
        assert_eq!(seen(&log, 20), [(ChangeKind::Updated, "Editor".into(), 0)]);
    }

    #[test]
    fn slow_growth_adds_up_and_unknown_sizes_do_not_count() {
        let (_dir, log) = log();
        for (time, size) in [(1, 2 * GB), (2, 2 * GB + GB / 2), (3, 0), (4, 3 * GB)] {
            log.record_apps(&[app("a", "", size), app("b", "", 0)], time)
                .unwrap();
        }
        assert_eq!(seen(&log, 4), [(ChangeKind::Grew, "A".into(), GB)]);
        // Counted from there; after shrinking, from the smaller size.
        log.record_apps(&[app("a", "", 3 * GB + 1)], 5).unwrap();
        log.record_apps(&[app("a", "", GB)], 6).unwrap();
        log.record_apps(&[app("a", "", 2 * GB)], 7).unwrap();
        let grew = seen(&log, 7);
        let grew = grew.iter().filter(|e| e.0 == ChangeKind::Grew);
        assert_eq!(grew.count(), 2);
        // Measured for the first time: that is not growth.
        log.record_apps(&[app("a", "", 2 * GB), app("c", "", 0)], 8)
            .unwrap();
        log.record_apps(&[app("a", "", 2 * GB), app("c", "", 9 * GB)], 9)
            .unwrap();
        assert_eq!(seen(&log, 9)[0].0, ChangeKind::Installed);
    }

    #[test]
    fn a_source_that_does_not_answer_removes_nothing() {
        let (_dir, log) = log();
        let all = [
            app("HKLM:a", "1", 1),
            app("Store:b", "1", 1),
            app("Store:c", "1", 1),
        ];
        log.record_apps(&all, 1).unwrap();
        log.record_apps(&all[..1], 2).unwrap();
        log.record_apps(&all, 3).unwrap();
        assert!(seen(&log, 3).is_empty());
        // One of several is a removal.
        log.record_apps(&all[..2], 4).unwrap();
        assert_eq!(seen(&log, 4), [(ChangeKind::Removed, "C".into(), 1)]);

        let items = [item("run:a", true), item("run:b", true)];
        log.record_startup(&items, 5).unwrap();
        log.record_startup(&[], 6).unwrap();
        log.record_startup(&items, 7).unwrap();
        assert_eq!(seen(&log, 7).len(), 1);
    }

    #[test]
    fn only_programs_that_really_start_are_reported() {
        let (_dir, log) = log();
        log.record_startup(&[item("a", true)], 1).unwrap();
        log.record_startup(&[item("a", false), item("b", false), item("c", true)], 2)
            .unwrap();
        assert_eq!(seen(&log, 2), [(ChangeKind::StartsItself, "c".into(), 0)]);
    }

    #[test]
    fn old_changes_go_and_a_damaged_file_starts_over() {
        let (dir, log) = log();
        log.record_apps(&[app("a", "1", 1)], 1).unwrap();
        log.record_apps(&[app("a", "2", 1)], 2).unwrap();
        assert_eq!(log.load(2 + KEEP_SECS - 1).events.len(), 1);
        assert!(log.load(2 + KEEP_SECS).events.is_empty());
        // The clock was ahead.
        assert!(log.load(1).events.is_empty());
        std::fs::write(dir.path().join("data/changes.json"), "{oops").unwrap();
        log.record_apps(&[app("z", "1", 1)], 50).unwrap();
        assert_eq!(log.load(50).since, Some(50));
        assert!(log.load(50).events.is_empty());
    }
}
