//! Parallel disk scanning.
//!
//! The scanner walks a directory tree on all CPU cores and builds a compact
//! [`ScanTree`]. Safety rules applied while scanning:
//!
//! - symbolic links are reported but never followed (unless asked);
//! - hard links are counted once;
//! - other file systems (mounted disks, network shares) are not entered (unless asked);
//! - only metadata is read, so cloud placeholders are never downloaded, and cloud-only
//!   directories are not even listed;
//! - permission errors are recorded and the scan keeps going.

pub(crate) mod platform;
pub mod tree;

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use ignore::{DirEntry, ParallelVisitor, ParallelVisitorBuilder, WalkBuilder, WalkState};
use serde::Serialize;

pub use tree::{Node, NodeId, NodeKind, NodeView, ScanStats, ScanTree, SearchHits};

use crate::{Error, Result};
use platform::meta_info;
use tree::{Names, NewNode, TreeBuilder, flags};

/// Maximum number of individual issues kept in a [`ScanTree`]; the total is in its stats.
const MAX_ISSUES: usize = 10_000;
/// Entries buffered per worker thread before they are handed over.
const BATCH: usize = 4096;
/// How often the progress callback runs.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// Shared flag used to cancel a running operation from another thread.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    /// Creates a token that is not cancelled.
    pub fn new() -> Self {
        Self::default()
    }
    /// Requests cancellation.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    /// Whether cancellation was requested.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    /// Returns `Err(Error::Cancelled)` if cancellation was requested.
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Options for [`scan`].
#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// Directory (or file) to scan.
    pub root: PathBuf,
    /// Enter other file systems mounted below the root. Default: `false`.
    pub cross_filesystems: bool,
    /// Follow symbolic links. Default: `false`.
    pub follow_symlinks: bool,
    /// Worker threads; `0` picks a value from the number of CPUs.
    pub threads: usize,
    /// Paths that are skipped entirely (neither listed nor entered).
    pub skip: Vec<PathBuf>,
}

impl ScanOptions {
    /// Default options for scanning `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            cross_filesystems: false,
            follow_symlinks: false,
            threads: 0,
            skip: Vec::new(),
        }
    }
}

/// Live counters reported while scanning.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    /// Non-directory entries seen so far.
    pub files: u64,
    /// Directories seen so far.
    pub dirs: u64,
    /// Bytes allocated by the entries seen so far (before hard-link de-duplication).
    pub bytes: u64,
    /// Errors met so far.
    pub errors: u64,
    /// Milliseconds since the scan started.
    pub elapsed_ms: u64,
    /// A folder read recently (sampled, for display only).
    pub current: Option<PathBuf>,
}

/// Category of a problem met while scanning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IssueKind {
    /// The OS refused access (on macOS this often means Full Disk Access is missing).
    PermissionDenied,
    /// The entry disappeared while scanning.
    NotFound,
    /// A symbolic link loop (only when following links).
    Loop,
    /// Anything else.
    Other,
}

/// A problem met while scanning. The scan continues after it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanIssue {
    /// Path involved, when known.
    pub path: Option<PathBuf>,
    /// Category.
    pub kind: IssueKind,
    /// Human-readable message.
    pub message: String,
}

/// One entry collected by a worker thread.
///
/// To keep memory low, an entry stores only its own name plus a pointer to its parent's
/// path, which all siblings share (see [`PathParts`]).
struct RawEntry {
    /// Parent folder (`None` for the root).
    parent: Option<Arc<Path>>,
    /// File name (the full path for the root), in its batch's name buffer.
    name_offset: u32,
    name_len: u32,
    depth: u32,
    kind: NodeKind,
    flags: u8,
    alloc: u64,
    apparent: u64,
    /// Modification time, Unix seconds, or [`NO_TIME`].
    mtime: i64,
    /// `(dev, inode)` for files with more than one hard link (rare, so boxed).
    link_key: Option<Box<(u64, u64)>>,
}

/// "No time" marker for [`RawEntry::mtime`].
const NO_TIME: i64 = i64::MIN;

impl RawEntry {
    /// The entry's name, from the name buffer of the batch that holds it.
    fn name<'a>(&self, names: &'a Names) -> std::borrow::Cow<'a, OsStr> {
        names.get(self.name_offset, self.name_len)
    }

    fn full_path(&self, names: &Names) -> PathBuf {
        let name = self.name(names);
        match &self.parent {
            Some(parent) => parent.join(&*name),
            None => PathBuf::from(&*name),
        }
    }
}

/// Entries collected by one worker, with all their names in one buffer: one allocation per
/// few thousand entries instead of one per entry.
#[derive(Default)]
struct Batch {
    entries: Vec<RawEntry>,
    names: Names,
}

/// Splits paths into a shared parent and a name. Entries of one folder usually arrive
/// together on the same worker thread, so caching the last parent shares it among them.
#[derive(Default)]
struct PathParts {
    last_parent: Option<Arc<Path>>,
}

impl PathParts {
    /// Returns the shared parent and stores the name in `names`.
    fn split(
        &mut self,
        path: &Path,
        depth: usize,
        names: &mut Names,
    ) -> (Option<Arc<Path>>, (u32, u32)) {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return (None, names.push(path.as_os_str()));
        };
        if depth == 0 {
            return (None, names.push(path.as_os_str()));
        }
        let shared = match &self.last_parent {
            Some(last) if **last == *parent => Arc::clone(last),
            _ => {
                let fresh: Arc<Path> = Arc::from(parent);
                self.last_parent = Some(Arc::clone(&fresh));
                fresh
            }
        };
        (Some(shared), names.push(name))
    }
}

#[derive(Default)]
struct Shared {
    files: AtomicU64,
    dirs: AtomicU64,
    bytes: AtomicU64,
    errors: AtomicU64,
    batches: Mutex<Vec<Batch>>,
    current: Mutex<Option<PathBuf>>,
    issues: Mutex<Vec<ScanIssue>>,
}

impl Shared {
    fn record(&self, entry: &RawEntry) {
        if entry.kind == NodeKind::Dir {
            self.dirs.fetch_add(1, Ordering::Relaxed);
        } else {
            self.files.fetch_add(1, Ordering::Relaxed);
        }
        self.bytes.fetch_add(entry.alloc, Ordering::Relaxed);
    }

    fn push_issue(&self, issue: ScanIssue) {
        self.errors.fetch_add(1, Ordering::Relaxed);
        let mut issues = self.issues.lock().unwrap_or_else(PoisonError::into_inner);
        if issues.len() < MAX_ISSUES {
            issues.push(issue);
        }
    }

    fn push_batch(&self, batch: Batch) {
        if !batch.entries.is_empty() {
            self.batches
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(batch);
        }
    }

    fn progress(&self, started: Instant) -> ScanProgress {
        ScanProgress {
            files: self.files.load(Ordering::Relaxed),
            dirs: self.dirs.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            errors: self.errors.load(Ordering::Relaxed),
            elapsed_ms: started.elapsed().as_millis() as u64,
            current: self
                .current
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        }
    }

    /// Records a folder for the progress display. Sampled and lock-free when contended, so
    /// it never slows the walk down.
    fn set_current(&self, path: &Path) {
        if let Ok(mut current) = self.current.try_lock() {
            *current = Some(path.to_path_buf());
        }
    }
}

fn kind_of(file_type: Option<std::fs::FileType>) -> NodeKind {
    match file_type {
        Some(ft) if ft.is_symlink() => NodeKind::Symlink,
        Some(ft) if ft.is_dir() => NodeKind::Dir,
        Some(ft) if ft.is_file() => NodeKind::File,
        _ => NodeKind::Other,
    }
}

fn issue_from_io(path: Option<PathBuf>, err: &std::io::Error) -> ScanIssue {
    let kind = match err.kind() {
        std::io::ErrorKind::PermissionDenied => IssueKind::PermissionDenied,
        std::io::ErrorKind::NotFound => IssueKind::NotFound,
        _ => IssueKind::Other,
    };
    ScanIssue {
        path,
        kind,
        message: err.to_string(),
    }
}

fn error_path(err: &ignore::Error) -> Option<&Path> {
    match err {
        ignore::Error::WithPath { path, .. } => Some(path),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            error_path(err)
        }
        ignore::Error::Loop { child, .. } => Some(child),
        ignore::Error::Partial(errs) => errs.first().and_then(error_path),
        _ => None,
    }
}

fn issue_from_walk_error(err: &ignore::Error) -> ScanIssue {
    let path = error_path(err).map(Path::to_path_buf);
    if let ignore::Error::Loop { .. } = err {
        return ScanIssue {
            path,
            kind: IssueKind::Loop,
            message: err.to_string(),
        };
    }
    match err.io_error() {
        Some(io) => issue_from_io(path, io),
        None => ScanIssue {
            path,
            kind: IssueKind::Other,
            message: err.to_string(),
        },
    }
}

/// Builds a [`RawEntry`] from metadata, storing its name in `names`.
fn raw_entry(
    parts: &mut PathParts,
    names: &mut Names,
    path: &Path,
    depth: usize,
    kind: NodeKind,
    md: &std::fs::Metadata,
) -> RawEntry {
    let (parent, (name_offset, name_len)) = parts.split(path, depth, names);
    let info = meta_info(md);
    let mut entry_flags = 0;
    if info.cloud_only {
        entry_flags |= flags::CLOUD_ONLY;
    }
    let link_key =
        (kind == NodeKind::File && info.nlink > 1).then(|| Box::new((info.dev, info.ino)));
    RawEntry {
        parent,
        name_offset,
        name_len,
        depth: depth as u32,
        kind,
        flags: entry_flags,
        // A cloud-only file takes no local space even if the OS reports blocks.
        alloc: if info.cloud_only { 0 } else { info.alloc },
        // Logical size counts file contents only; a directory's own entry adds none.
        apparent: if kind == NodeKind::Dir {
            0
        } else {
            info.apparent
        },
        mtime: info.mtime.unwrap_or(NO_TIME),
        link_key,
    }
}

struct Visitor<'s> {
    parts: PathParts,
    shared: &'s Shared,
    cancel: &'s CancelToken,
    root_dev: Option<u64>,
    buf: Batch,
    dirs_seen: u32,
}

impl ParallelVisitor for Visitor<'_> {
    fn visit(&mut self, entry: std::result::Result<DirEntry, ignore::Error>) -> WalkState {
        if self.cancel.is_cancelled() {
            return WalkState::Quit;
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                self.shared.push_issue(issue_from_walk_error(&err));
                return WalkState::Continue;
            }
        };
        let kind = kind_of(entry.file_type());
        let depth = entry.depth();
        if kind == NodeKind::Dir {
            self.dirs_seen = self.dirs_seen.wrapping_add(1);
            if self.dirs_seen % 32 == 1 {
                self.shared.set_current(entry.path());
            }
        }
        let raw = match entry.metadata() {
            Ok(md) => {
                let mut raw = raw_entry(
                    &mut self.parts,
                    &mut self.buf.names,
                    entry.path(),
                    depth,
                    kind,
                    &md,
                );
                if kind == NodeKind::Dir && depth > 0 && self.is_other_filesystem(&md) {
                    raw.flags |= flags::MOUNT_POINT;
                }
                raw
            }
            Err(err) => {
                let (parent, (name_offset, name_len)) =
                    self.parts.split(entry.path(), depth, &mut self.buf.names);
                self.shared.push_issue(issue_from_walk_error(&err));
                RawEntry {
                    parent,
                    name_offset,
                    name_len,
                    depth: depth as u32,
                    kind,
                    flags: flags::INCOMPLETE,
                    alloc: 0,
                    apparent: 0,
                    mtime: NO_TIME,
                    link_key: None,
                }
            }
        };
        self.shared.record(&raw);
        self.buf.entries.push(raw);
        if self.buf.entries.len() >= BATCH {
            self.shared.push_batch(std::mem::take(&mut self.buf));
            self.buf.entries.reserve(BATCH);
        }
        WalkState::Continue
    }
}

impl Visitor<'_> {
    #[cfg(unix)]
    fn is_other_filesystem(&self, md: &std::fs::Metadata) -> bool {
        use std::os::unix::fs::MetadataExt;
        self.root_dev.is_some_and(|dev| dev != md.dev())
    }
    #[cfg(not(unix))]
    fn is_other_filesystem(&self, _md: &std::fs::Metadata) -> bool {
        let _ = self.root_dev;
        false
    }
}

impl Drop for Visitor<'_> {
    fn drop(&mut self) {
        self.shared.push_batch(std::mem::take(&mut self.buf));
    }
}

struct VisitorBuilder<'s> {
    shared: &'s Shared,
    cancel: &'s CancelToken,
    root_dev: Option<u64>,
}

impl<'s> ParallelVisitorBuilder<'s> for VisitorBuilder<'s> {
    fn build(&mut self) -> Box<dyn ParallelVisitor + 's> {
        Box::new(Visitor {
            parts: PathParts::default(),
            shared: self.shared,
            cancel: self.cancel,
            root_dev: self.root_dev,
            buf: Batch {
                entries: Vec::with_capacity(BATCH),
                names: Names::default(),
            },
            dirs_seen: 0,
        })
    }
}

#[cfg(unix)]
fn device_of(md: &std::fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(md.dev())
}

#[cfg(not(unix))]
fn device_of(_md: &std::fs::Metadata) -> Option<u64> {
    None
}

/// Scans `options.root` and returns the resulting tree.
///
/// `on_progress` is called about ten times per second from a helper thread, and once
/// more at the end. Returns [`Error::Cancelled`] if `cancel` is triggered.
pub fn scan<F>(options: &ScanOptions, cancel: &CancelToken, on_progress: F) -> Result<ScanTree>
where
    F: Fn(&ScanProgress) + Sync,
{
    let started = Instant::now();
    let root = options.root.clone();
    let root_md = std::fs::symlink_metadata(&root).map_err(|e| Error::io(&root, e))?;
    cancel.check()?;

    let shared = Shared::default();
    // Cloud-only directories are pruned before they are listed (listing could
    // download their contents) but are still reported, through this side list.
    let pruned: Arc<Mutex<Batch>> = Arc::default();

    let mut builder = WalkBuilder::new(&root);
    builder
        .standard_filters(false)
        .hidden(false)
        .parents(false)
        .ignore(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .require_git(false)
        .follow_links(options.follow_symlinks)
        .same_file_system(!options.cross_filesystems)
        .threads(options.threads);
    {
        let skip: HashSet<PathBuf> = options.skip.iter().cloned().collect();
        let pruned = Arc::clone(&pruned);
        builder.filter_entry(move |entry| {
            if skip.contains(entry.path()) {
                return false;
            }
            if cfg!(target_os = "macos") && entry.file_type().is_some_and(|ft| ft.is_dir()) {
                // One extra lstat per directory on macOS only.
                if let Ok(md) = std::fs::symlink_metadata(entry.path())
                    && platform::is_cloud_only(&md)
                {
                    let mut pruned = pruned.lock().unwrap_or_else(PoisonError::into_inner);
                    let raw = raw_entry(
                        &mut PathParts::default(),
                        &mut pruned.names,
                        entry.path(),
                        entry.depth(),
                        NodeKind::Dir,
                        &md,
                    );
                    pruned.entries.push(raw);
                    return false;
                }
            }
            true
        });
    }

    let (done_tx, done_rx) = mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let shared_ref = &shared;
        let on_progress = &on_progress;
        scope.spawn(move || {
            while let Err(mpsc::RecvTimeoutError::Timeout) = done_rx.recv_timeout(PROGRESS_INTERVAL)
            {
                on_progress(&shared_ref.progress(started));
            }
        });
        let mut visitor_builder = VisitorBuilder {
            shared: &shared,
            cancel,
            // Mount points are only flagged when the scan stays on one file system.
            root_dev: if options.cross_filesystems {
                None
            } else {
                device_of(&root_md)
            },
        };
        builder.build_parallel().visit(&mut visitor_builder);
        drop(done_tx);
    });
    cancel.check()?;

    let mut batches = std::mem::take(
        &mut *shared
            .batches
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
    );
    let pruned = std::mem::take(&mut *pruned.lock().unwrap_or_else(PoisonError::into_inner));
    for raw in &pruned.entries {
        shared.record(raw);
    }
    batches.push(pruned);
    let issues = std::mem::take(&mut *shared.issues.lock().unwrap_or_else(PoisonError::into_inner));

    let mut tree = build_tree(root, batches, issues, cancel)?;
    tree.stats.errors = shared.errors.load(Ordering::Relaxed);
    tree.stats.duration_ms = started.elapsed().as_millis() as u64;
    on_progress(&shared.progress(started));
    Ok(tree)
}

/// What a path looked like when it was offered for cleaning. It is checked again right
/// before deletion: if anything changed, the item is skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fingerprint {
    /// Kind of entry (a folder replaced by a symlink is refused).
    pub kind: NodeKind,
    /// Own modification time, Unix seconds.
    pub mtime: Option<i64>,
    /// Length in bytes, for files only.
    pub len: Option<u64>,
}

/// Reads the [`Fingerprint`] of a path without following symlinks.
pub fn fingerprint(path: &Path) -> Result<Fingerprint> {
    let md = std::fs::symlink_metadata(path).map_err(|e| Error::io(path, e))?;
    let kind = kind_of(Some(md.file_type()));
    let info = meta_info(&md);
    Ok(Fingerprint {
        kind,
        mtime: info.mtime,
        len: (kind != NodeKind::Dir).then_some(info.apparent),
    })
}

/// Size summary of one path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measure {
    /// Bytes allocated on disk.
    pub size: u64,
    /// Logical size of the files.
    pub apparent: u64,
    /// Number of files.
    pub files: u64,
    /// Newest modification time inside, Unix seconds.
    pub newest_mtime: Option<i64>,
    /// Fingerprint of the path itself.
    pub fingerprint: Fingerprint,
}

/// Measures a file or folder with the same safe rules as a full scan.
pub fn measure(path: &Path, cancel: &CancelToken) -> Result<Measure> {
    let fingerprint = fingerprint(path)?;
    let tree = scan(&ScanOptions::new(path), cancel, |_| {})?;
    let root = tree.root().ok_or_else(|| {
        Error::io(
            path,
            std::io::Error::new(std::io::ErrorKind::NotFound, "empty"),
        )
    })?;
    Ok(Measure {
        size: root.size(),
        apparent: root.apparent_size(),
        files: root.file_count(),
        newest_mtime: root.newest_mtime(),
        fingerprint,
    })
}

/// Turns the collected entries into a [`ScanTree`].
fn build_tree(
    root: PathBuf,
    batches: Vec<Batch>,
    issues: Vec<ScanIssue>,
    cancel: &CancelToken,
) -> Result<ScanTree> {
    // Order entries by depth so every parent is inserted before its children. Records are
    // not moved: a counting sort builds an index of `(batch, entry)` pairs, 8 bytes each,
    // instead of copying every record into per-depth vectors.
    let mut per_depth: Vec<usize> = Vec::new();
    for batch in &batches {
        for entry in &batch.entries {
            let depth = entry.depth as usize;
            if per_depth.len() <= depth {
                per_depth.resize(depth + 1, 0);
            }
            per_depth[depth] += 1;
        }
    }
    let total: usize = per_depth.iter().sum();
    if per_depth.first().is_none_or(|n| *n == 0) {
        return Err(Error::io(
            &root,
            std::io::Error::new(std::io::ErrorKind::NotFound, "nothing to scan"),
        ));
    }
    let mut next: Vec<usize> = Vec::with_capacity(per_depth.len());
    let mut offset = 0;
    for count in &per_depth {
        next.push(offset);
        offset += count;
    }
    let mut order: Vec<(u32, u32)> = vec![(0, 0); total];
    for (b, batch) in batches.iter().enumerate() {
        for (i, entry) in batch.entries.iter().enumerate() {
            let slot = &mut next[entry.depth as usize];
            order[*slot] = (b as u32, i as u32);
            *slot += 1;
        }
    }
    // An entry and the name buffer of its batch.
    let entry_at = |(b, i): (u32, u32)| {
        let batch = &batches[b as usize];
        (&batch.entries[i as usize], &batch.names)
    };
    cancel.check()?;

    // Hard links: the path that sorts first keeps the size, the others count as 0.
    let mut link_owner: HashMap<(u64, u64), ((u32, u32), PathBuf)> = HashMap::new();
    for &pos in &order {
        let (entry, names) = entry_at(pos);
        if let Some(key) = entry.link_key.as_deref().copied() {
            let path = entry.full_path(names);
            match link_owner.get(&key) {
                Some((_, owner)) if *owner <= path => {}
                _ => {
                    link_owner.insert(key, (pos, path));
                }
            }
        }
    }

    let mut builder = TreeBuilder::with_capacity(total);
    let mut dir_ids: HashMap<PathBuf, NodeId> = HashMap::new();
    let mut stats = ScanStats::default();
    for (n, &pos) in order.iter().enumerate() {
        let (entry, names) = entry_at(pos);
        let parent = match &entry.parent {
            None => None,
            Some(parent) => match dir_ids.get(&**parent) {
                Some(id) => Some(*id),
                // Parent was skipped: drop the orphan rather than mis-attribute it.
                None => continue,
            },
        };
        let mut node_flags = entry.flags;
        let (mut size, mut apparent) = (entry.alloc, entry.apparent);
        if let Some(key) = entry.link_key.as_deref()
            && link_owner.get(key).map(|(owner, _)| *owner) != Some(pos)
        {
            node_flags |= flags::HARDLINK_DUP;
            size = 0;
            apparent = 0;
        }
        let dir_path = (entry.kind == NodeKind::Dir).then(|| entry.full_path(names));
        let name = entry.name(names);
        let id = builder.push(
            parent,
            NewNode {
                name: &name,
                kind: entry.kind,
                flags: node_flags,
                size,
                apparent,
                mtime: (entry.mtime != NO_TIME).then_some(entry.mtime),
            },
        );
        if node_flags & flags::CLOUD_ONLY != 0 {
            stats.cloud_only += 1;
        }
        match dir_path {
            Some(path) => {
                stats.dirs += 1;
                dir_ids.insert(path, id);
            }
            None => stats.files += 1,
        }
        if n % 65_536 == 0 {
            cancel.check()?;
        }
    }
    // Mark directories that could not be read completely.
    for issue in &issues {
        if let Some(path) = &issue.path {
            let target = dir_ids
                .get(path.as_path())
                .or_else(|| path.parent().and_then(|p| dir_ids.get(p)));
            if let Some(id) = target {
                builder.add_flags(*id, flags::INCOMPLETE);
            }
        }
    }
    drop(dir_ids);
    Ok(builder.finish(root, issues, stats))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_token_round_trip() {
        let token = CancelToken::new();
        assert!(token.check().is_ok());
        let clone = token.clone();
        clone.cancel();
        assert!(token.is_cancelled());
        assert!(matches!(token.check(), Err(Error::Cancelled)));
    }

    #[test]
    fn missing_root_is_an_io_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("nope");
        let result = scan(&ScanOptions::new(&missing), &CancelToken::new(), |_| {});
        assert!(matches!(result, Err(Error::Io { .. })));
    }
}
