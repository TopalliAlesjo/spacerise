//! Scan snapshots: what changed since the last scan.
//!
//! After a scan, Spacerise keeps a small record of the sizes of the larger folders (a few
//! thousand entries, never file contents). The next scan of the same folder is compared with
//! it to answer "where did my space go?": the folders that grew or shrank the most.
//!
//! Snapshots stay on this computer, in Spacerise's data folder, and can be turned off or
//! deleted in Settings (`spacerise scan --no-history` on the command line).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::scan::{NodeId, ScanTree};
use crate::{Error, Result};

/// Snapshots kept per scanned folder.
pub const KEEP: usize = 6;
/// A scan replaces the newest snapshot instead of adding one when they are closer than this,
/// so that several scans in a row still compare with an older baseline.
pub const BASELINE_AGE_SECS: i64 = 6 * 3600;
/// Most folders recorded in one snapshot.
const MAX_FOLDERS: usize = 4000;
/// Deepest folder level recorded below the scanned folder.
const MAX_DEPTH: usize = 12;
/// Folders smaller than this are never recorded.
const MIN_FOLDER: u64 = 1 << 20;
/// Changes listed in each direction.
const MAX_CHANGES: usize = 15;
/// Scanned folders whose history is kept; the least recently scanned are forgotten.
const MAX_ROOTS: usize = 40;
const FORMAT: u32 = 1;

/// Sizes of the larger folders of one scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// File format version.
    pub format: u32,
    /// Scanned folder.
    #[serde(with = "crate::path_serde")]
    pub root: PathBuf,
    /// When the scan finished (Unix seconds).
    pub taken_at: i64,
    /// Total size of the scanned folder in bytes.
    pub size: u64,
    /// Files in the scanned folder.
    pub files: u64,
    /// Folders smaller than this were not recorded.
    pub threshold: u64,
    /// Entries the scan could not read (their size is not counted).
    #[serde(default)]
    pub unreadable: u64,
    /// Folder sizes, by path relative to the root with `/` between names.
    pub folders: BTreeMap<String, u64>,
}

impl Snapshot {
    /// Records the larger folders of a scan.
    pub fn from_tree(tree: &ScanTree, taken_at: i64) -> Snapshot {
        let (size, files) = tree.root().map_or((0, 0), |r| (r.size(), r.file_count()));
        let mut threshold = MIN_FOLDER.max(size / 10_000);
        let mut found: Vec<(String, u64)> = Vec::new();
        // Children are never larger than their folder, so the walk can stop at the first
        // folder below the threshold.
        let mut stack: Vec<(NodeId, String, usize)> = vec![(NodeId::ROOT, String::new(), 0)];
        while let Some((id, rel, depth)) = stack.pop() {
            for child in tree.children(id) {
                let Some(node) = tree.get(child) else {
                    continue;
                };
                if !node.is_dir() || node.size() < threshold {
                    continue;
                }
                // Names that are not valid Unicode are rare; leave them (and their content) out.
                let Some(name) = tree.name(child).to_str().map(str::to_owned) else {
                    continue;
                };
                let path = if rel.is_empty() {
                    name
                } else {
                    format!("{rel}/{name}")
                };
                found.push((path.clone(), node.size()));
                if depth + 1 < MAX_DEPTH {
                    stack.push((child, path, depth + 1));
                }
            }
        }
        if found.len() > MAX_FOLDERS {
            // Keep the largest ones. A folder is never smaller than its subfolders, so every
            // kept folder still has its parent.
            found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            found.truncate(MAX_FOLDERS);
            threshold = found.last().map_or(threshold, |f| f.1.max(threshold));
        }
        Snapshot {
            format: FORMAT,
            root: tree.root_path().to_path_buf(),
            taken_at,
            size,
            files,
            threshold,
            unreadable: tree.stats().errors,
            folders: found.into_iter().collect(),
        }
    }
}

/// One folder that grew or shrank.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// Full path of the folder.
    #[serde(serialize_with = "crate::path_serde::serialize")]
    pub path: PathBuf,
    /// Size at the earlier scan (0 if it was under [`Changes::threshold`] or did not exist).
    pub before: u64,
    /// Size now (0 if it is gone or under [`Changes::threshold`]).
    pub after: u64,
}

impl Change {
    /// Growth in bytes (negative when the folder shrank).
    pub fn delta(&self) -> i64 {
        clamp(i128::from(self.after) - i128::from(self.before))
    }
}

/// What changed between two scans of the same folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    /// When the earlier scan was made (Unix seconds).
    pub since: i64,
    /// Total size at the earlier scan.
    pub before: u64,
    /// Total size now.
    pub after: u64,
    /// Folders that grew the most, largest growth first.
    pub grew: Vec<Change>,
    /// Folders that shrank the most, largest drop first.
    pub shrank: Vec<Change>,
    /// Folders smaller than this were not recorded, so a size of 0 means "less than this".
    pub threshold: u64,
    /// Entries the earlier scan could not read.
    pub unreadable_before: u64,
    /// Entries this scan could not read. When the two differ a lot (Full Disk Access was
    /// granted in between, for example), part of the change is only what each scan could see.
    pub unreadable_after: u64,
}

fn clamp(v: i128) -> i64 {
    i64::try_from(v).unwrap_or(if v < 0 { i64::MIN } else { i64::MAX })
}

fn parent_key(key: &str) -> &str {
    key.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// Compares two snapshots of the same folder.
///
/// A folder is listed when its change is large enough to matter and is not mostly explained
/// by one of its subfolders (then the subfolder is listed instead), so the list points at
/// where the space actually went. Sizes of folders missing from a snapshot count as 0; they
/// were below that snapshot's threshold, which keeps the error small.
pub fn compare(baseline: &Snapshot, current: &Snapshot) -> Changes {
    let threshold = baseline.threshold.max(current.threshold);
    let min_delta = threshold.saturating_mul(10).max(10 << 20);
    let mut deltas: HashMap<&str, (u64, u64)> = HashMap::new();
    for (key, size) in &baseline.folders {
        deltas.entry(key).or_default().0 = *size;
    }
    for (key, size) in &current.folders {
        deltas.entry(key).or_default().1 = *size;
    }
    let delta = |(before, after): (u64, u64)| i128::from(after) - i128::from(before);

    // Largest growth and largest drop among the direct subfolders of each folder.
    let mut child_max: HashMap<&str, (i128, i128)> = HashMap::new();
    for (key, sizes) in &deltas {
        let d = delta(*sizes);
        let entry = child_max.entry(parent_key(key)).or_default();
        entry.0 = entry.0.max(d);
        entry.1 = entry.1.min(d);
    }

    let pick = |growing: bool| -> Vec<Change> {
        let sign: i128 = if growing { 1 } else { -1 };
        let mut picked: Vec<(&str, i128)> = deltas
            .iter()
            .filter_map(|(key, sizes)| {
                let d = delta(*sizes) * sign;
                if d < i128::from(min_delta) {
                    return None;
                }
                let (up, down) = child_max.get(key).copied().unwrap_or_default();
                let best_child = if growing { up } else { -down };
                // 60%: a subfolder explains most of this change, so it is the better answer.
                (best_child * 10 < d * 6).then_some((*key, d))
            })
            .collect();
        // A folder whose subfolder is also listed adds nothing.
        let keys: Vec<&str> = picked.iter().map(|(k, _)| *k).collect();
        picked.retain(|(key, _)| {
            !keys.iter().any(|other| {
                other.len() > key.len()
                    && other.starts_with(key)
                    && other.as_bytes()[key.len()] == b'/'
            })
        });
        picked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        picked.truncate(MAX_CHANGES);
        picked
            .into_iter()
            .map(|(key, _)| {
                let (before, after) = deltas[key];
                let mut path = current.root.clone();
                path.extend(key.split('/'));
                Change {
                    path,
                    before,
                    after,
                }
            })
            .collect()
    };

    Changes {
        since: baseline.taken_at,
        before: baseline.size,
        after: current.size,
        grew: pick(true),
        shrank: pick(false),
        threshold,
        unreadable_before: baseline.unreadable,
        unreadable_after: current.unreadable,
    }
}

/// Snapshots on disk, one JSON file per scanned folder.
#[derive(Debug, Clone)]
pub struct SnapshotStore {
    dir: PathBuf,
}

impl SnapshotStore {
    /// The store in Spacerise's data folder.
    pub fn open_default() -> Option<SnapshotStore> {
        crate::paths::data_dir().map(|d| SnapshotStore::at(d.join("snapshots")))
    }

    /// A store in an explicit folder (tests).
    pub fn at(dir: impl Into<PathBuf>) -> SnapshotStore {
        SnapshotStore { dir: dir.into() }
    }

    fn file_for(&self, root: &Path) -> PathBuf {
        let hash = blake3::hash(root.as_os_str().as_encoded_bytes());
        self.dir.join(format!("{}.json", &hash.to_hex()[..16]))
    }

    /// Snapshots of a folder, oldest first. A missing or damaged file counts as none.
    pub fn load(&self, root: &Path) -> Vec<Snapshot> {
        let Ok(text) = std::fs::read_to_string(self.file_for(root)) else {
            return Vec::new();
        };
        let list: Vec<Snapshot> = serde_json::from_str(&text).unwrap_or_default();
        list.into_iter()
            .filter(|s| s.format == FORMAT && s.root == root)
            .collect()
    }

    /// Saves a new snapshot and returns the earlier one to compare it with, if any.
    ///
    /// The baseline is the newest snapshot at least [`BASELINE_AGE_SECS`] older than the new
    /// one, or the oldest snapshot when all are recent.
    pub fn record(&self, snapshot: &Snapshot) -> Result<Option<Snapshot>> {
        let mut list = self.load(&snapshot.root);
        let cutoff = snapshot.taken_at - BASELINE_AGE_SECS;
        let baseline = list
            .iter()
            .rev()
            .find(|s| s.taken_at <= cutoff)
            .or(list.first())
            .cloned();
        // Replace a recent snapshot rather than piling up scans made minutes apart, but never
        // the only one: it is the baseline.
        if list.len() >= 2 && list.last().is_some_and(|last| last.taken_at > cutoff) {
            list.pop();
        }
        list.push(snapshot.clone());
        if list.len() > KEEP {
            list.drain(..list.len() - KEEP);
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| Error::io(&self.dir, e))?;
        let path = self.file_for(&snapshot.root);
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(&list)?).map_err(|e| Error::io(&tmp, e))?;
        std::fs::rename(&tmp, &path).map_err(|e| Error::io(&path, e))?;
        self.prune(MAX_ROOTS);
        Ok(baseline)
    }

    /// Keeps the history of the `keep` most recently scanned folders only.
    fn prune(&self, keep: usize) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        if files.len() <= keep {
            return;
        }
        files.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (_, path) in files.drain(keep..) {
            // Best effort: a file that cannot be removed now is tried again next time.
            let _ = std::fs::remove_file(path);
        }
    }

    /// Deletes every snapshot.
    pub fn clear(&self) -> Result<()> {
        match std::fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(&self.dir, e)),
            _ => Ok(()),
        }
    }
}

/// Records a finished scan in the default store and compares it with the previous one.
/// Returns `None` for the first scan of a folder, or if the data folder is unavailable.
pub fn record_scan(tree: &ScanTree, now: i64) -> Option<Changes> {
    let store = SnapshotStore::open_default()?;
    let current = Snapshot::from_tree(tree, now);
    let baseline = store.record(&current).ok()??;
    Some(compare(&baseline, &current))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_folder_whose_name_is_not_unicode_has_a_history_too() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let store = SnapshotStore::at(dir.path());
        let snapshot = Snapshot {
            format: FORMAT,
            root: Path::new(std::ffi::OsStr::from_bytes(b"/caf\xe9")).to_path_buf(),
            taken_at: 5,
            size: 1,
            files: 1,
            threshold: 1,
            unreadable: 0,
            folders: BTreeMap::new(),
        };
        store.record(&snapshot).unwrap();
        assert_eq!(store.load(&snapshot.root), [snapshot]);
    }

    const MB: u64 = 1 << 20;

    fn snap(taken_at: i64, folders: &[(&str, u64)]) -> Snapshot {
        Snapshot {
            format: FORMAT,
            root: PathBuf::from("/r"),
            taken_at,
            size: folders
                .iter()
                .filter(|(k, _)| !k.contains('/'))
                .map(|(_, s)| s)
                .sum(),
            files: 0,
            threshold: MB,
            unreadable: 0,
            folders: folders.iter().map(|(k, s)| (k.to_string(), *s)).collect(),
        }
    }

    fn paths(list: &[Change]) -> Vec<String> {
        // Compared with `/` on every OS (Windows joins paths with `\`).
        list.iter()
            .map(|c| c.path.display().to_string().replace('\\', "/"))
            .collect()
    }

    #[test]
    fn points_at_the_folder_that_explains_the_growth() {
        let before = snap(
            0,
            &[
                ("Library", 1000 * MB),
                ("Library/Caches", 200 * MB),
                ("Library/Caches/app", 100 * MB),
                ("Movies", 500 * MB),
                ("Old", 300 * MB),
            ],
        );
        let after = snap(
            10,
            &[
                ("Library", 3000 * MB),
                ("Library/Caches", 2200 * MB),
                ("Library/Caches/app", 2050 * MB),
                ("Movies", 500 * MB),
                ("Downloads", 400 * MB),
            ],
        );
        let changes = compare(&before, &after);
        // Library and Caches grew because of Caches/app: only that one is listed.
        assert_eq!(
            paths(&changes.grew),
            ["/r/Library/Caches/app", "/r/Downloads"]
        );
        assert_eq!(changes.grew[0].delta(), 1950 * MB as i64);
        // A new folder counts from 0, a deleted one goes to 0.
        assert_eq!(changes.grew[1].before, 0);
        assert_eq!(paths(&changes.shrank), ["/r/Old"]);
        assert_eq!(changes.shrank[0].after, 0);
        assert_eq!(
            (changes.since, changes.before, changes.after),
            (0, 1800 * MB, 3900 * MB)
        );
    }

    #[test]
    fn growth_spread_over_subfolders_lists_the_subfolders() {
        let before = snap(0, &[("p", 100 * MB), ("p/a", 50 * MB), ("p/b", 50 * MB)]);
        let after = snap(1, &[("p", 900 * MB), ("p/a", 450 * MB), ("p/b", 450 * MB)]);
        let changes = compare(&before, &after);
        assert_eq!(paths(&changes.grew), ["/r/p/a", "/r/p/b"]);
        // Spread over many small folders: the parent is the answer.
        let before = snap(0, &[("p", 100 * MB)]);
        let after = snap(1, &[("p", 900 * MB)]);
        assert_eq!(paths(&compare(&before, &after).grew), ["/r/p"]);
    }

    #[test]
    fn records_the_larger_folders_of_a_scan() {
        use crate::scan::NodeKind;
        use crate::scan::tree::{NewNode, TreeBuilder};
        use std::ffi::OsStr;
        let node = |name: &'static str, kind, size| NewNode {
            name: OsStr::new(name),
            kind,
            flags: 0,
            size,
            apparent: size,
            mtime: None,
        };
        let mut b = TreeBuilder::with_capacity(8);
        let root = b.push(None, node("/r", NodeKind::Dir, 0));
        let big = b.push(Some(root), node("big", NodeKind::Dir, 0));
        let inner = b.push(Some(big), node("inner", NodeKind::Dir, 0));
        b.push(Some(inner), node("f", NodeKind::File, 5 * MB));
        let tiny = b.push(Some(root), node("tiny", NodeKind::Dir, 0));
        b.push(Some(tiny), node("g", NodeKind::File, 10));
        b.push(Some(root), node("file.bin", NodeKind::File, 3 * MB));
        let tree = b.finish(PathBuf::from("/r"), Vec::new(), Default::default());
        let snap = Snapshot::from_tree(&tree, 42);
        let keys: Vec<&str> = snap.folders.keys().map(String::as_str).collect();
        // Files and folders under the threshold are left out.
        assert_eq!(keys, ["big", "big/inner"]);
        assert_eq!(snap.folders["big"], 5 * MB);
        assert_eq!(
            (snap.size, snap.taken_at, snap.threshold),
            (8 * MB + 10, 42, MB)
        );
    }

    #[test]
    fn small_changes_are_ignored() {
        let before = snap(0, &[("a", 100 * MB)]);
        let after = snap(1, &[("a", 105 * MB)]);
        let changes = compare(&before, &after);
        assert!(changes.grew.is_empty() && changes.shrank.is_empty());
    }

    #[test]
    fn store_keeps_an_older_baseline_and_a_few_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        let store = SnapshotStore::at(dir.path().join("snapshots"));
        let day = 86_400;
        assert_eq!(store.record(&snap(0, &[])).unwrap(), None);
        // A scan an hour later compares with the first one and replaces nothing older.
        let base = store.record(&snap(3600, &[])).unwrap().unwrap();
        assert_eq!(base.taken_at, 0);
        assert_eq!(store.load(Path::new("/r")).len(), 2);
        // Another scan soon after replaces the recent one but still compares with day 0.
        let base = store.record(&snap(7200, &[])).unwrap().unwrap();
        assert_eq!(base.taken_at, 0);
        let times: Vec<i64> = store
            .load(Path::new("/r"))
            .iter()
            .map(|s| s.taken_at)
            .collect();
        assert_eq!(times, [0, 7200]);
        // Daily scans: each compares with the previous day; only KEEP are kept.
        for n in 1..=10 {
            let base = store.record(&snap(n * day, &[])).unwrap().unwrap();
            assert_eq!(base.taken_at, if n == 1 { 7200 } else { (n - 1) * day });
        }
        assert_eq!(store.load(Path::new("/r")).len(), KEEP);
        // Other folders have their own history; clear forgets everything.
        assert!(store.load(Path::new("/other")).is_empty());
        store.clear().unwrap();
        assert!(store.load(Path::new("/r")).is_empty());
        store.clear().unwrap();
    }

    #[test]
    fn only_the_most_recently_scanned_folders_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let store = SnapshotStore::at(dir.path());
        for n in 0..MAX_ROOTS + 5 {
            let mut s = snap(0, &[]);
            s.root = PathBuf::from(format!("/r{n}"));
            store.record(&s).unwrap();
            // Distinct modification times, oldest first.
            let file = store.file_for(&s.root);
            let when = std::time::SystemTime::UNIX_EPOCH
                + std::time::Duration::from_secs(1_000 + n as u64);
            std::fs::File::options()
                .write(true)
                .open(&file)
                .unwrap()
                .set_modified(when)
                .unwrap();
        }
        store.prune(MAX_ROOTS);
        let count = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(count, MAX_ROOTS);
        assert!(store.load(Path::new("/r0")).is_empty());
        assert_eq!(
            store.load(Path::new(&format!("/r{}", MAX_ROOTS + 4))).len(),
            1
        );
    }

    #[test]
    fn a_damaged_file_is_treated_as_no_history() {
        let dir = tempfile::tempdir().unwrap();
        let store = SnapshotStore::at(dir.path());
        std::fs::write(store.file_for(Path::new("/r")), "not json").unwrap();
        assert!(store.load(Path::new("/r")).is_empty());
        assert_eq!(store.record(&snap(0, &[])).unwrap(), None);
        assert_eq!(store.load(Path::new("/r")).len(), 1);
    }
}
