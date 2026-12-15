//! Compact in-memory tree produced by a scan.
//!
//! Nodes live in one `Vec` and point at each other with `u32` indices, which keeps
//! a one-million-entry tree around 100 MB. Parents always have a smaller id than
//! their children, so sizes can be aggregated with a single reverse pass.

use std::borrow::Cow;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use super::ScanIssue;

/// Index of a node inside a [`ScanTree`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct NodeId(pub u32);

impl NodeId {
    /// The root of every tree.
    pub const ROOT: NodeId = NodeId(0);
    const NONE: u32 = u32::MAX;

    fn index(self) -> usize {
        self.0 as usize
    }
}

/// What a node is on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    /// A regular file.
    File,
    /// A directory.
    Dir,
    /// A symbolic link. Links are never followed by default.
    Symlink,
    /// Anything else (sockets, devices, FIFOs, ...).
    Other,
}

/// Bit flags stored on each node.
pub(crate) mod flags {
    /// The file is a cloud placeholder whose content is not on this computer.
    pub const CLOUD_ONLY: u8 = 1 << 0;
    /// A hard link to a file already counted elsewhere in the tree (size counted as 0).
    pub const HARDLINK_DUP: u8 = 1 << 1;
    /// The directory could not be read completely (permission error, ...).
    pub const INCOMPLETE: u8 = 1 << 2;
    /// The node is a mount point of another file system that was not entered.
    pub const MOUNT_POINT: u8 = 1 << 3;
    /// The node was cleaned after the scan and is no longer part of the tree.
    pub const REMOVED: u8 = 1 << 4;
}

/// "No time" marker: dates are stored as plain `i64` to keep nodes small.
const NO_TIME: i64 = i64::MIN;

fn time(value: i64) -> Option<i64> {
    (value != NO_TIME).then_some(value)
}

/// The unit names are stored in: raw bytes on Unix, UTF-16 on Windows. Both keep names
/// exactly as the OS gave them, including names that are not valid UTF-8.
#[cfg(windows)]
type NameUnit = u16;
#[cfg(not(windows))]
type NameUnit = u8;

/// All node names, back to back in one buffer. One allocation for the whole tree instead
/// of one per file keeps a million-file scan tens of megabytes smaller.
#[derive(Debug, Clone, Default)]
pub(crate) struct Names {
    buf: Vec<NameUnit>,
}

impl Names {
    #[cfg(unix)]
    fn units(name: &OsStr) -> Cow<'_, [NameUnit]> {
        use std::os::unix::ffi::OsStrExt;
        Cow::Borrowed(name.as_bytes())
    }

    #[cfg(windows)]
    fn units(name: &OsStr) -> Cow<'_, [NameUnit]> {
        use std::os::windows::ffi::OsStrExt;
        Cow::Owned(name.encode_wide().collect())
    }

    #[cfg(not(any(unix, windows)))]
    fn units(name: &OsStr) -> Cow<'_, [NameUnit]> {
        Cow::Owned(name.to_string_lossy().into_owned().into_bytes())
    }

    #[cfg(unix)]
    fn decode(units: &[NameUnit]) -> Cow<'_, OsStr> {
        use std::os::unix::ffi::OsStrExt;
        Cow::Borrowed(OsStr::from_bytes(units))
    }

    #[cfg(windows)]
    fn decode(units: &[NameUnit]) -> Cow<'_, OsStr> {
        use std::os::windows::ffi::OsStringExt;
        Cow::Owned(std::ffi::OsString::from_wide(units))
    }

    #[cfg(not(any(unix, windows)))]
    fn decode(units: &[NameUnit]) -> Cow<'_, OsStr> {
        Cow::Owned(std::ffi::OsString::from(
            String::from_utf8_lossy(units).into_owned(),
        ))
    }

    /// Appends a name; returns its `(offset, length)`.
    pub(crate) fn push(&mut self, name: &OsStr) -> (u32, u32) {
        let units = Self::units(name);
        let offset = self.buf.len() as u32;
        self.buf.extend_from_slice(&units);
        (offset, units.len() as u32)
    }

    fn slice(&self, offset: u32, len: u32) -> &[NameUnit] {
        let start = offset as usize;
        self.buf
            .get(start..start + len as usize)
            .unwrap_or_default()
    }

    pub(crate) fn get(&self, offset: u32, len: u32) -> Cow<'_, OsStr> {
        Self::decode(self.slice(offset, len))
    }

    fn equals(&self, offset: u32, len: u32, other: &OsStr) -> bool {
        self.slice(offset, len) == &*Self::units(other)
    }

    /// Whether the name contains `needle` (already folded with [`fold`]), ignoring the case
    /// of ASCII letters.
    fn contains_folded(&self, offset: u32, len: u32, needle: &[NameUnit]) -> bool {
        let hay = self.slice(offset, len);
        needle.is_empty()
            || hay
                .windows(needle.len())
                .any(|w| w.iter().zip(needle).all(|(a, b)| fold(*a) == *b))
    }
}

/// Lower-cases an ASCII letter stored as a name unit; other units are left as they are.
fn fold(unit: NameUnit) -> NameUnit {
    if (NameUnit::from(b'A')..=NameUnit::from(b'Z')).contains(&unit) {
        unit + 32
    } else {
        unit
    }
}

/// A file or directory in the tree (64 bytes; its name lives in the tree's name buffer).
#[derive(Debug, Clone)]
pub struct Node {
    pub(crate) name_offset: u32,
    pub(crate) name_len: u32,
    pub(crate) parent: u32,
    pub(crate) first_child: u32,
    pub(crate) next_sibling: u32,
    /// Number of non-directory entries inside (1 for a file).
    pub(crate) files: u32,
    pub(crate) kind: NodeKind,
    pub(crate) flags: u8,
    /// Bytes allocated on disk (aggregated for directories).
    pub(crate) size: u64,
    /// Logical length in bytes (aggregated for directories).
    pub(crate) apparent: u64,
    /// Modification time of this entry, Unix seconds, or [`NO_TIME`].
    pub(crate) mtime: i64,
    /// Newest modification time in this subtree, or [`NO_TIME`].
    pub(crate) newest: i64,
}

impl Node {
    /// Kind of entry.
    pub fn kind(&self) -> NodeKind {
        self.kind
    }
    /// Bytes allocated on disk, including everything below a directory.
    pub fn size(&self) -> u64 {
        self.size
    }
    /// Logical size in bytes, including everything below a directory.
    pub fn apparent_size(&self) -> u64 {
        self.apparent
    }
    /// Number of files (non-directories) in this subtree.
    pub fn file_count(&self) -> u64 {
        u64::from(self.files)
    }
    /// Own modification time (Unix seconds).
    pub fn mtime(&self) -> Option<i64> {
        time(self.mtime)
    }
    /// Newest modification time in this subtree (Unix seconds).
    pub fn newest_mtime(&self) -> Option<i64> {
        time(self.newest)
    }
    /// Whether this is a cloud placeholder that was not downloaded.
    pub fn is_cloud_only(&self) -> bool {
        self.flags & flags::CLOUD_ONLY != 0
    }
    /// Whether this is a second hard link to an already counted file.
    pub fn is_hardlink_duplicate(&self) -> bool {
        self.flags & flags::HARDLINK_DUP != 0
    }
    /// Whether part of this directory could not be read.
    pub fn is_incomplete(&self) -> bool {
        self.flags & flags::INCOMPLETE != 0
    }
    /// Whether this directory is a mount point that was not entered.
    pub fn is_mount_point(&self) -> bool {
        self.flags & flags::MOUNT_POINT != 0
    }
    /// Whether the node is a directory.
    pub fn is_dir(&self) -> bool {
        self.kind == NodeKind::Dir
    }
}

/// Totals for a finished scan.
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStats {
    /// Number of non-directory entries.
    pub files: u64,
    /// Number of directories, root included.
    pub dirs: u64,
    /// Number of errors met while scanning.
    pub errors: u64,
    /// Number of cloud-only placeholders found.
    pub cloud_only: u64,
    /// Wall-clock duration of the scan in milliseconds.
    pub duration_ms: u64,
}

/// Result of a scan: a tree of nodes rooted at the scanned path.
#[derive(Debug, Clone)]
pub struct ScanTree {
    pub(crate) root_path: PathBuf,
    pub(crate) nodes: Vec<Node>,
    pub(crate) names: Names,
    pub(crate) issues: Vec<ScanIssue>,
    pub(crate) stats: ScanStats,
}

/// Serializable summary of one node, used by the CLI's JSON output and the app.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeView {
    /// Node id, stable for the lifetime of the tree.
    pub id: NodeId,
    /// Display name (lossy UTF-8).
    pub name: String,
    /// Kind of entry.
    pub kind: NodeKind,
    /// Bytes allocated on disk.
    pub size: u64,
    /// Logical size in bytes.
    pub apparent_size: u64,
    /// Files in this subtree.
    pub files: u64,
    /// Own modification time (Unix seconds).
    pub mtime: Option<i64>,
    /// Newest modification time in the subtree (Unix seconds).
    pub newest_mtime: Option<i64>,
    /// Cloud placeholder not stored locally.
    pub cloud_only: bool,
    /// Second hard link to an already counted file.
    pub hardlink: bool,
    /// Part of the directory could not be read.
    pub incomplete: bool,
    /// Mount point of another file system that was not entered.
    pub mount_point: bool,
    /// Whether the node has children to drill into.
    pub has_children: bool,
}

impl ScanTree {
    /// Path that was scanned.
    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// Totals for the scan.
    pub fn stats(&self) -> ScanStats {
        self.stats
    }

    /// Problems met during the scan (capped, see [`ScanStats::errors`] for the total).
    pub fn issues(&self) -> &[ScanIssue] {
        &self.issues
    }

    /// Number of nodes in the tree.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the tree is empty (never true for a successful scan).
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The node with this id, if it exists.
    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index())
    }

    /// The root node.
    pub fn root(&self) -> Option<&Node> {
        self.get(NodeId::ROOT)
    }

    /// File name of a node (the full root path for the root node).
    pub fn name(&self, id: NodeId) -> Cow<'_, OsStr> {
        match self.get(id) {
            Some(node) => self.names.get(node.name_offset, node.name_len),
            None => Cow::Borrowed(OsStr::new("")),
        }
    }

    /// Parent of a node (`None` for the root).
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.get(id)?.parent;
        (parent != NodeId::NONE).then_some(NodeId(parent))
    }

    /// Children of a node, in no particular order.
    pub fn children(&self, id: NodeId) -> Children<'_> {
        let next = self.get(id).map_or(NodeId::NONE, |n| n.first_child);
        Children { tree: self, next }
    }

    /// Children of a node, largest first (ties broken by name).
    pub fn children_by_size(&self, id: NodeId) -> Vec<NodeId> {
        let mut ids: Vec<NodeId> = self.children(id).collect();
        ids.sort_by(|a, b| {
            let (na, nb) = (&self.nodes[a.index()], &self.nodes[b.index()]);
            nb.size
                .cmp(&na.size)
                .then_with(|| self.name(*a).cmp(&self.name(*b)))
        });
        ids
    }

    /// Ids of all nodes, parents before children.
    pub fn ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        (0..self.nodes.len() as u32).map(NodeId)
    }

    /// Full path of a node, rebuilt from the names of its ancestors.
    pub fn path(&self, id: NodeId) -> PathBuf {
        let mut names = Vec::new();
        let mut current = Some(id);
        while let Some(node_id) = current {
            if node_id == NodeId::ROOT || self.get(node_id).is_none() {
                break;
            }
            names.push(self.name(node_id));
            current = self.parent(node_id);
        }
        let mut path = self.root_path.clone();
        for name in names.iter().rev() {
            path.push(name);
        }
        path
    }

    /// Ancestors of a node from the root down to (and including) the node itself.
    pub fn ancestry(&self, id: NodeId) -> Vec<NodeId> {
        let mut chain = vec![id];
        let mut current = id;
        while let Some(parent) = self.parent(current) {
            chain.push(parent);
            current = parent;
        }
        chain.reverse();
        chain
    }

    /// Finds the node for a path inside the scanned root.
    pub fn find(&self, path: &Path) -> Option<NodeId> {
        let relative = path.strip_prefix(&self.root_path).ok()?;
        let mut current = NodeId::ROOT;
        for component in relative.components() {
            let Component::Normal(name) = component else {
                return None;
            };
            current = self.children(current).find(|child| {
                let node = &self.nodes[child.index()];
                self.names.equals(node.name_offset, node.name_len, name)
            })?;
        }
        Some(current)
    }

    /// Finds nodes by name, largest first, keeping at most `limit`.
    ///
    /// A plain query matches names that contain it, ignoring the case of ASCII letters.
    /// A query with `*` or `?` must match the whole name (`*.mp4`, `IMG_????.HEIC`), with the
    /// file system's usual case rule. The root and removed items are never returned.
    pub fn search(&self, query: &str, limit: usize) -> SearchHits {
        let query = query.trim();
        if query.is_empty() {
            return SearchHits::default();
        }
        let wildcard = crate::rules::glob::has_wildcard(query);
        let needle: Vec<NameUnit> = Names::units(OsStr::new(query))
            .iter()
            .map(|u| fold(*u))
            .collect();
        let mut hits: Vec<NodeId> = self
            .ids()
            .skip(1)
            .filter(|id| {
                let node = &self.nodes[id.index()];
                if wildcard {
                    crate::rules::glob::matches(query, &self.name(*id).to_string_lossy())
                } else {
                    self.names
                        .contains_folded(node.name_offset, node.name_len, &needle)
                }
            })
            .filter(|id| !self.is_removed(*id))
            .collect();
        let total = hits.len();
        let by_size = |a: &NodeId, b: &NodeId| {
            let (na, nb) = (&self.nodes[a.index()], &self.nodes[b.index()]);
            nb.size.cmp(&na.size).then_with(|| a.cmp(b))
        };
        if hits.len() > limit && limit > 0 {
            hits.select_nth_unstable_by(limit - 1, by_size);
        }
        hits.truncate(limit);
        hits.sort_by(by_size);
        SearchHits { ids: hits, total }
    }

    /// Whether a node (or one of its folders) was removed with [`ScanTree::remove_path`].
    pub fn is_removed(&self, id: NodeId) -> bool {
        let mut current = Some(id);
        while let Some(node_id) = current {
            match self.get(node_id) {
                Some(node) if node.flags & flags::REMOVED != 0 => return true,
                Some(_) => current = self.parent(node_id),
                None => return true,
            }
        }
        false
    }

    /// Takes a cleaned path out of the tree and subtracts its size from every folder above
    /// it, so the space map matches the disk without a new scan. Returns `false` when the
    /// path is not in the tree, or is the root.
    pub fn remove_path(&mut self, path: &Path) -> bool {
        let Some(id) = self.find(path) else {
            return false;
        };
        if id == NodeId::ROOT || self.is_removed(id) {
            return false;
        }
        let (size, apparent, files, parent, next) = {
            let n = &self.nodes[id.index()];
            (n.size, n.apparent, n.files, n.parent, n.next_sibling)
        };
        // Unlink from the parent's list of children.
        let p = parent as usize;
        if self.nodes[p].first_child == id.0 {
            self.nodes[p].first_child = next;
        } else {
            let mut cur = self.nodes[p].first_child;
            while cur != NodeId::NONE {
                if self.nodes[cur as usize].next_sibling == id.0 {
                    self.nodes[cur as usize].next_sibling = next;
                    break;
                }
                cur = self.nodes[cur as usize].next_sibling;
            }
        }
        self.nodes[id.index()].flags |= flags::REMOVED;
        self.nodes[id.index()].next_sibling = NodeId::NONE;
        // Update the totals of every ancestor.
        let mut cur = parent;
        while cur != NodeId::NONE {
            let n = &mut self.nodes[cur as usize];
            n.size = n.size.saturating_sub(size);
            n.apparent = n.apparent.saturating_sub(apparent);
            n.files = n.files.saturating_sub(files);
            cur = n.parent;
        }
        self.stats.files = self.stats.files.saturating_sub(u64::from(files));
        true
    }

    /// Serializable view of a node.
    pub fn view(&self, id: NodeId) -> Option<NodeView> {
        let node = self.get(id)?;
        let name = if id == NodeId::ROOT {
            self.root_path.display().to_string()
        } else {
            self.name(id).to_string_lossy().into_owned()
        };
        Some(NodeView {
            id,
            name,
            kind: node.kind,
            size: node.size,
            apparent_size: node.apparent,
            files: node.file_count(),
            mtime: node.mtime(),
            newest_mtime: node.newest_mtime(),
            cloud_only: node.is_cloud_only(),
            hardlink: node.is_hardlink_duplicate(),
            incomplete: node.is_incomplete(),
            mount_point: node.is_mount_point(),
            has_children: node.first_child != NodeId::NONE,
        })
    }
}

/// Result of [`ScanTree::search`].
#[derive(Debug, Clone, Default)]
pub struct SearchHits {
    /// Matching nodes, largest first.
    pub ids: Vec<NodeId>,
    /// Number of matches before `limit` was applied.
    pub total: usize,
}

/// Iterator over the children of a node.
pub struct Children<'a> {
    tree: &'a ScanTree,
    next: u32,
}

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        if self.next == NodeId::NONE {
            return None;
        }
        let id = NodeId(self.next);
        self.next = self.tree.nodes.get(id.index())?.next_sibling;
        Some(id)
    }
}

/// Builds a [`ScanTree`] from entries ordered so that parents come before children.
pub(crate) struct TreeBuilder {
    nodes: Vec<Node>,
    names: Names,
    last_child: Vec<u32>,
}

/// Data for one node to be appended by [`TreeBuilder`].
pub(crate) struct NewNode<'a> {
    pub name: &'a OsStr,
    pub kind: NodeKind,
    pub flags: u8,
    pub size: u64,
    pub apparent: u64,
    pub mtime: Option<i64>,
}

impl TreeBuilder {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            nodes: Vec::with_capacity(capacity),
            names: Names {
                // About 16 units per name on average.
                buf: Vec::with_capacity(capacity.saturating_mul(16)),
            },
            last_child: Vec::with_capacity(capacity),
        }
    }

    /// Appends a node. `parent` must already exist (`None` only for the root).
    pub fn push(&mut self, parent: Option<NodeId>, new: NewNode<'_>) -> NodeId {
        let id = self.nodes.len() as u32;
        let (name_offset, name_len) = self.names.push(new.name);
        let mtime = new.mtime.unwrap_or(NO_TIME);
        self.nodes.push(Node {
            name_offset,
            name_len,
            parent: parent.map_or(NodeId::NONE, |p| p.0),
            first_child: NodeId::NONE,
            next_sibling: NodeId::NONE,
            files: u32::from(new.kind != NodeKind::Dir),
            kind: new.kind,
            flags: new.flags,
            size: new.size,
            apparent: new.apparent,
            mtime,
            newest: mtime,
        });
        self.last_child.push(NodeId::NONE);
        if let Some(parent) = parent {
            let p = parent.index();
            match self.last_child[p] {
                NodeId::NONE => self.nodes[p].first_child = id,
                last => self.nodes[last as usize].next_sibling = id,
            }
            self.last_child[p] = id;
        }
        NodeId(id)
    }

    pub fn add_flags(&mut self, id: NodeId, flags: u8) {
        if let Some(node) = self.nodes.get_mut(id.index()) {
            node.flags |= flags;
        }
    }

    /// Aggregates sizes bottom-up and returns the finished tree.
    pub fn finish(
        mut self,
        root_path: PathBuf,
        issues: Vec<ScanIssue>,
        stats: ScanStats,
    ) -> ScanTree {
        for index in (1..self.nodes.len()).rev() {
            let (size, apparent, files, newest, parent) = {
                let n = &self.nodes[index];
                (n.size, n.apparent, n.files, n.newest, n.parent as usize)
            };
            if let Some(p) = self.nodes.get_mut(parent) {
                p.size += size;
                p.apparent += apparent;
                p.files = p.files.saturating_add(files);
                // NO_TIME is the smallest i64, so `max` ignores missing dates.
                p.newest = p.newest.max(newest);
            }
        }
        // No `shrink_to_fit` here: it would copy the whole tree into a new allocation while
        // the old one is still alive, raising peak memory. The node vector was sized exactly.
        drop(self.last_child);
        ScanTree {
            root_path,
            nodes: self.nodes,
            names: self.names,
            issues,
            stats,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, kind: NodeKind, size: u64) -> NewNode<'_> {
        NewNode {
            name: OsStr::new(name),
            kind,
            flags: 0,
            size,
            apparent: size,
            mtime: Some(size as i64),
        }
    }

    fn sample() -> ScanTree {
        let mut b = TreeBuilder::with_capacity(8);
        let root = b.push(None, node("/r", NodeKind::Dir, 0));
        let a = b.push(Some(root), node("a", NodeKind::Dir, 0));
        b.push(Some(root), node("small.txt", NodeKind::File, 5));
        b.push(Some(a), node("big.bin", NodeKind::File, 100));
        b.push(Some(a), node("mid.bin", NodeKind::File, 50));
        b.finish(PathBuf::from("/r"), Vec::new(), ScanStats::default())
    }

    #[test]
    fn aggregates_sizes_counts_and_newest_mtime() {
        let tree = sample();
        let root = tree.root().unwrap();
        assert_eq!(root.size(), 155);
        assert_eq!(root.file_count(), 3);
        assert_eq!(root.newest_mtime(), Some(100));
        let a = tree.get(NodeId(1)).unwrap();
        assert_eq!(a.size(), 150);
        assert_eq!(a.file_count(), 2);
    }

    #[test]
    fn children_by_size_is_descending() {
        let tree = sample();
        let names: Vec<_> = tree
            .children_by_size(NodeId(1))
            .into_iter()
            .map(|id| tree.name(id).to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["big.bin", "mid.bin"]);
    }

    #[test]
    fn path_and_find_round_trip() {
        let tree = sample();
        for id in tree.ids() {
            let path = tree.path(id);
            assert_eq!(tree.find(&path), Some(id), "path {path:?}");
        }
        assert_eq!(tree.find(Path::new("/elsewhere")), None);
        assert_eq!(tree.find(Path::new("/r/missing")), None);
    }

    #[test]
    fn removing_a_path_updates_every_folder_above_it() {
        let mut tree = sample();
        assert!(tree.remove_path(Path::new("/r/a/big.bin")));
        assert_eq!(tree.root().unwrap().size(), 55);
        assert_eq!(tree.get(NodeId(1)).unwrap().size(), 50);
        assert_eq!(tree.get(NodeId(1)).unwrap().file_count(), 1);
        assert_eq!(tree.children(NodeId(1)).count(), 1);
        assert!(tree.is_removed(NodeId(3)));
        assert!(tree.find(Path::new("/r/a/big.bin")).is_none());
        // Removing a folder removes everything inside it.
        assert!(tree.remove_path(Path::new("/r/a")));
        assert_eq!(tree.root().unwrap().size(), 5);
        assert!(tree.is_removed(NodeId(4)));
        // Unknown paths and the root are left alone.
        assert!(!tree.remove_path(Path::new("/r/missing")));
        assert!(!tree.remove_path(Path::new("/r")));
    }

    #[test]
    fn search_finds_names_largest_first() {
        let mut tree = sample();
        let names = |hits: SearchHits| -> Vec<String> {
            hits.ids.iter().map(|id| tree_name(&tree, *id)).collect()
        };
        fn tree_name(tree: &ScanTree, id: NodeId) -> String {
            tree.name(id).to_string_lossy().into_owned()
        }
        // Substring, ignoring ASCII case; the root never matches.
        assert_eq!(names(tree.search("BIN", 10)), ["big.bin", "mid.bin"]);
        assert_eq!(tree.search(".", 10).total, 3);
        assert_eq!(tree.search("r", 10).total, 0);
        // Limit keeps the largest, total counts all.
        let hits = tree.search(".", 1);
        assert_eq!((hits.ids.len(), hits.total), (1, 3));
        assert_eq!(names(hits), ["big.bin"]);
        // Wildcards match the whole name.
        assert_eq!(names(tree.search("*.txt", 10)), ["small.txt"]);
        assert_eq!(tree.search("*.tx", 10).total, 0);
        assert_eq!(names(tree.search("?id.*", 10)), ["mid.bin"]);
        // Blank queries find nothing; removed items disappear.
        assert_eq!(tree.search("  ", 10).total, 0);
        tree.remove_path(Path::new("/r/a"));
        assert_eq!(tree.search("bin", 10).total, 0);
    }

    #[test]
    fn nodes_stay_compact() {
        assert!(
            std::mem::size_of::<Node>() <= 64,
            "{}",
            std::mem::size_of::<Node>()
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_names_round_trip_exactly() {
        use std::os::unix::ffi::OsStrExt;
        let odd = OsStr::from_bytes(b"caf\xe9.txt");
        let mut b = TreeBuilder::with_capacity(2);
        let root = b.push(None, node("/r", NodeKind::Dir, 0));
        b.push(
            Some(root),
            NewNode {
                name: odd,
                kind: NodeKind::File,
                flags: 0,
                size: 1,
                apparent: 1,
                mtime: None,
            },
        );
        let tree = b.finish(PathBuf::from("/r"), Vec::new(), ScanStats::default());
        assert_eq!(&*tree.name(NodeId(1)), odd);
        assert_eq!(tree.path(NodeId(1)), Path::new("/r").join(odd));
        assert_eq!(tree.find(&Path::new("/r").join(odd)), Some(NodeId(1)));
        assert_eq!(tree.get(NodeId(1)).unwrap().mtime(), None);
    }

    #[test]
    fn ancestry_starts_at_root() {
        let tree = sample();
        assert_eq!(
            tree.ancestry(NodeId(3)),
            vec![NodeId(0), NodeId(1), NodeId(3)]
        );
    }
}
