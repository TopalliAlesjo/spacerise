//! Scan commands: start, cancel, and browse the resulting tree.

use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use spacerise_core::Error;
use spacerise_core::path_serde::JsonPath;
use spacerise_core::scan::{
    IssueKind, NodeId, NodeKind, NodeView, ScanOptions, ScanProgress, ScanStats, ScanTree, scan,
};
use spacerise_core::settings::Settings;
use spacerise_core::snapshot::{self, Changes};
use tauri::State;
use tauri::ipc::Channel;

use super::{CmdResult, err};
use crate::state::{AppState, lock};

/// Summary returned when a scan finishes.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    /// Which scan this is: node ids only mean something within one.
    scan_id: u64,
    root: NodeView,
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    root_path: PathBuf,
    stats: ScanStats,
    permission_denied: usize,
    /// What changed since an earlier scan of the same folder, if there was one.
    changes: Option<Changes>,
}

fn summary(scan_id: u64, tree: &ScanTree, changes: Option<Changes>) -> CmdResult<ScanSummary> {
    Ok(ScanSummary {
        scan_id,
        changes,
        root: tree.view(NodeId::ROOT).ok_or("empty scan")?,
        root_path: tree.root_path().to_path_buf(),
        stats: tree.stats(),
        permission_denied: tree
            .issues()
            .iter()
            .filter(|i| i.kind == IssueKind::PermissionDenied)
            .count(),
    })
}

/// Scans `path`, streaming progress through `on_progress`. Resolves when the scan is
/// done; rejects with `"cancelled"` if [`cancel_operation`] was called.
#[tauri::command]
pub async fn start_scan(
    state: State<'_, AppState>,
    path: JsonPath,
    cross_filesystems: bool,
    on_progress: Channel<ScanProgress>,
) -> CmdResult<ScanSummary> {
    let cancel = state.begin_operation()?;
    let mut options = ScanOptions::new(path.0);
    options.cross_filesystems = cross_filesystems;
    let worker_cancel = cancel.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let tree = scan(&options, &worker_cancel, |p| {
            // A closed channel only means the window went away; keep scanning.
            let _ = on_progress.send(p.clone());
        })?;
        let keep = Settings::keeps_history();
        let changes = keep
            .then(|| snapshot::record_scan(&tree, unix_now()))
            .flatten();
        Ok::<_, Error>((tree, changes))
    })
    .await
    .map_err(err)?;
    match result {
        Ok((tree, changes)) => {
            let tree = Arc::new(tree);
            let id = state.finish(&cancel, || {
                state.store_scan(Arc::clone(&tree), changes.clone())
            })?;
            summary(id, &tree, changes)
        }
        Err(Error::Cancelled) => Err("cancelled".into()),
        Err(e) => Err(err(e)),
    }
}

/// Cancels the scan (or other long operation) in progress.
#[tauri::command]
pub fn cancel_operation(state: State<'_, AppState>) {
    state.cancel_operation();
}

/// Summary of the last finished scan, if any (used when the window reloads).
#[tauri::command]
pub fn current_scan(state: State<'_, AppState>) -> Option<ScanSummary> {
    let (id, tree) = state.numbered_tree()?;
    let changes = lock(&state.changes).clone();
    summary(id, &tree, changes).ok()
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Matches of a search, largest first.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    results: Vec<SearchResult>,
    /// Matches found before `limit` was applied.
    total: usize,
}

/// One match: the node, its folder and its path.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    #[serde(flatten)]
    view: NodeView,
    parent: Option<NodeId>,
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    path: PathBuf,
}

/// Finds files and folders of the current scan by name (`*` and `?` allowed).
#[tauri::command]
pub async fn search_scan(
    state: State<'_, AppState>,
    query: String,
    limit: usize,
) -> CmdResult<SearchResults> {
    let tree = state.tree()?;
    tauri::async_runtime::spawn_blocking(move || {
        let hits = tree.search(&query, limit.clamp(1, 1000));
        SearchResults {
            results: hits
                .ids
                .iter()
                .filter_map(|id| {
                    Some(SearchResult {
                        view: tree.view(*id)?,
                        parent: tree.parent(*id),
                        path: tree.path(*id),
                    })
                })
                .collect(),
            total: hits.total,
        }
    })
    .await
    .map_err(err)
}

/// The node of the current scan at `path`, if it is there.
#[tauri::command]
pub fn find_node(state: State<'_, AppState>, path: JsonPath) -> CmdResult<Option<NodeId>> {
    let tree = state.tree()?;
    Ok(tree.find(&path.0).filter(|id| !tree.is_removed(*id)))
}

/// Writes what is inside a node, three levels deep, to a CSV file chosen in the save dialog.
/// Returns the number of rows. Refused when `scan_id` is not the current scan.
#[tauri::command]
pub async fn export_scan(
    state: State<'_, AppState>,
    scan_id: u64,
    id: NodeId,
    path: PathBuf,
) -> CmdResult<u64> {
    let Some((_, tree)) = state.numbered_tree().filter(|(now, _)| *now == scan_id) else {
        return Err("Another scan took the place of this one. Export again.".into());
    };
    tauri::async_runtime::spawn_blocking(move || {
        spacerise_core::export::export_scan(&tree, id, &path)
    })
    .await
    .map_err(err)?
    .map_err(err)
}

/// A node with its full path.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeDetail {
    #[serde(flatten)]
    view: NodeView,
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    path: PathBuf,
}

/// Children of a node, largest first, capped at `limit`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    node: NodeDetail,
    /// Ancestors from the root down to the node, for breadcrumbs.
    ancestry: Vec<NodeView>,
    children: Vec<NodeView>,
    /// Children left out because of `limit`.
    omitted_count: usize,
    omitted_size: u64,
}

#[tauri::command]
pub fn list_children(state: State<'_, AppState>, id: NodeId, limit: usize) -> CmdResult<Listing> {
    let tree = state.tree()?;
    if tree.is_removed(id) {
        return Err("removed".into());
    }
    let view = tree.view(id).ok_or("unknown node")?;
    let ids = tree.children_by_size(id);
    let omitted = ids.get(limit..).unwrap_or_default();
    Ok(Listing {
        node: NodeDetail {
            view,
            path: tree.path(id),
        },
        ancestry: tree
            .ancestry(id)
            .into_iter()
            .filter_map(|a| tree.view(a))
            .collect(),
        children: ids
            .iter()
            .take(limit)
            .filter_map(|c| tree.view(*c))
            .collect(),
        omitted_count: omitted.len(),
        omitted_size: omitted
            .iter()
            .filter_map(|c| tree.get(*c))
            .map(|n| n.size())
            .sum(),
    })
}

/// Full path of a node.
#[tauri::command]
pub fn node_path(state: State<'_, AppState>, id: NodeId) -> CmdResult<JsonPath> {
    let tree = state.tree()?;
    tree.get(id).ok_or("unknown node")?;
    Ok(JsonPath(tree.path(id)))
}

/// Node of the treemap: a real node, or a bucket of small siblings (`id = null`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreemapNode {
    id: Option<NodeId>,
    name: String,
    size: u64,
    kind: NodeKind,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    children: Vec<TreemapNode>,
}

/// Nested data for the treemap, `depth` levels below `id`.
///
/// At each level the largest `max_children` entries are kept and the rest are merged into
/// one "smaller items" block, so the payload stays small even for huge folders.
#[tauri::command]
pub fn treemap(
    state: State<'_, AppState>,
    id: NodeId,
    depth: usize,
    max_children: usize,
) -> CmdResult<TreemapNode> {
    let tree = state.tree()?;
    tree.get(id).ok_or("unknown node")?;
    if tree.is_removed(id) {
        return Err("removed".into());
    }
    Ok(treemap_node(
        &tree,
        id,
        depth.min(3),
        max_children.clamp(1, 500),
    ))
}

fn treemap_node(tree: &ScanTree, id: NodeId, depth: usize, max_children: usize) -> TreemapNode {
    let node = tree.get(id);
    let name = if id == NodeId::ROOT {
        tree.root_path().display().to_string()
    } else {
        node.map(|_| tree.name(id).to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let mut children = Vec::new();
    if depth > 0 {
        let ids = tree.children_by_size(id);
        for child in ids.iter().take(max_children) {
            if tree.get(*child).is_some_and(|n| n.size() > 0) {
                children.push(treemap_node(tree, *child, depth - 1, max_children));
            }
        }
        if ids.len() > max_children {
            let rest = &ids[max_children..];
            let size = rest
                .iter()
                .filter_map(|c| tree.get(*c))
                .map(|n| n.size())
                .sum();
            if size > 0 {
                children.push(TreemapNode {
                    id: None,
                    name: format!("{} smaller items", rest.len()),
                    size,
                    kind: NodeKind::Other,
                    children: Vec::new(),
                });
            }
        }
    }
    // A directory with children gets its size from them; keep its own blocks separately
    // so the layout still adds up.
    let own = node.map_or(0, |n| n.size());
    let children_total: u64 = children.iter().map(|c| c.size).sum();
    if !children.is_empty() && own > children_total {
        children.push(TreemapNode {
            id: None,
            name: "(folder metadata)".into(),
            size: own - children_total,
            kind: NodeKind::Other,
            children: Vec::new(),
        });
    }
    TreemapNode {
        id: Some(id),
        name,
        size: own,
        kind: node.map_or(NodeKind::Other, |n| n.kind()),
        children,
    }
}
