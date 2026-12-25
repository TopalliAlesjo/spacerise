//! `spacerise scan`: what takes up space in a folder.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;
use serde::Serialize;
use spacerise_core::scan::{
    CancelToken, IssueKind, NodeId, NodeView, ScanIssue, ScanOptions, ScanStats, ScanTree, scan,
};

use spacerise_core::finders::types::{TypeTotal, type_summary};
use spacerise_core::settings::Settings;
use spacerise_core::snapshot::{self, Change, Changes};

use crate::output::{
    StatusLine, bar, count, date_time, format_bytes, middle_ellipsis, percent, plural, safe,
    short_path,
};

#[derive(Debug, Args)]
pub struct ScanArgs {
    /// Folder to scan (default: current folder).
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// How many levels of folders to show.
    #[arg(short, long, default_value_t = 1)]
    pub depth: usize,

    /// How many entries to show per folder.
    #[arg(short = 'n', long, default_value_t = 20)]
    pub top: usize,

    /// Also enter other file systems mounted inside the folder.
    #[arg(long)]
    pub cross_fs: bool,

    /// Follow symbolic links (off by default).
    #[arg(long)]
    pub follow_symlinks: bool,

    /// Also show what kinds of files fill the folder (videos, images, archives, ...).
    #[arg(long)]
    pub types: bool,

    /// List files and folders whose name contains this text instead of the folder tree.
    /// `*` and `?` match the whole name, for example `--find '*.mp4'`.
    #[arg(short, long, value_name = "NAME")]
    pub find: Option<String>,

    /// Do not record this scan to show what changed next time (and do not compare).
    #[arg(long)]
    pub no_history: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonNode {
    #[serde(flatten)]
    view: NodeView,
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    path: PathBuf,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    children: Vec<JsonNode>,
    /// Entries not listed because of `--top`.
    #[serde(skip_serializing_if = "Option::is_none")]
    omitted: Option<Omitted>,
}

#[derive(Serialize)]
struct Omitted {
    entries: usize,
    size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonReport<'a> {
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    root: PathBuf,
    stats: ScanStats,
    tree: JsonNode,
    issues: &'a [ScanIssue],
    #[serde(skip_serializing_if = "Option::is_none")]
    types: Option<Vec<TypeTotal>>,
    /// What changed since an earlier scan of the same folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    changes: Option<Changes>,
    /// With `--find`: matches, largest first.
    #[serde(skip_serializing_if = "Option::is_none")]
    matches: Option<Matches>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Matches {
    query: String,
    total: usize,
    entries: Vec<JsonMatch>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonMatch {
    #[serde(flatten)]
    view: NodeView,
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    path: PathBuf,
}

fn find_matches(tree: &ScanTree, query: &str, top: usize) -> Matches {
    let hits = tree.search(query, top);
    Matches {
        query: query.to_string(),
        total: hits.total,
        entries: hits
            .ids
            .iter()
            .filter_map(|id| {
                Some(JsonMatch {
                    view: tree.view(*id)?,
                    path: tree.path(*id),
                })
            })
            .collect(),
    }
}

pub fn run(args: &ScanArgs, json: bool) -> Result<()> {
    let root = std::path::absolute(&args.path)
        .with_context(|| format!("invalid path {}", args.path.display()))?;
    let mut options = ScanOptions::new(&root);
    options.cross_filesystems = args.cross_fs;
    options.follow_symlinks = args.follow_symlinks;

    let status = StatusLine::new(!json);
    let cancel = CancelToken::new();
    let tree = scan(&options, &cancel, |p| {
        let folder = p
            .current
            .as_deref()
            .map(|c| middle_ellipsis(&short_path(&c.display().to_string()), 40))
            .unwrap_or_default();
        status.update(&format!(
            "Scanning… {} files · {} · {}s  {folder}",
            count(p.files),
            format_bytes(p.bytes),
            p.elapsed_ms / 1000
        ));
    });
    status.clear();
    let tree = tree.with_context(|| format!("could not scan {}", root.display()))?;

    let keep_history = !args.no_history && Settings::keeps_history();
    let changes = if keep_history {
        snapshot::record_scan(&tree, unix_now())
    } else {
        None
    };
    let matches = args
        .find
        .as_deref()
        .map(|q| find_matches(&tree, q, args.top));

    if json {
        let report = JsonReport {
            root: tree.root_path().to_path_buf(),
            stats: tree.stats(),
            tree: json_node(&tree, NodeId::ROOT, args.depth, args.top),
            issues: &tree.issues()[..tree.issues().len().min(100)],
            types: args.types.then(|| type_summary(&tree, NodeId::ROOT)),
            changes,
            matches,
        };
        outln!("{}", serde_json::to_string_pretty(&report)?);
    } else if let Some(matches) = matches {
        print_matches(&tree, &matches);
    } else {
        print_human(&tree, args);
        if let Some(changes) = &changes {
            print_changes(changes);
        }
    }
    Ok(())
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn print_matches(tree: &ScanTree, matches: &Matches) {
    if matches.total == 0 {
        outln!(
            "Nothing named like {:?} in {}.",
            matches.query,
            safe(&tree.root_path().display().to_string())
        );
        return;
    }
    let total: u64 = matches.entries.iter().map(|m| m.view.size).sum();
    for m in &matches.entries {
        let mut path = short_path(&m.path.display().to_string());
        if m.view.kind == spacerise_core::scan::NodeKind::Dir {
            path.push(std::path::MAIN_SEPARATOR);
        }
        outln!("{:>9}  {path}", format_bytes(m.view.size));
    }
    outln!();
    if matches.total > matches.entries.len() {
        outln!(
            "{} matches; the {} largest are listed ({}). Use --top to see more.",
            count(matches.total as u64),
            matches.entries.len(),
            format_bytes(total)
        );
    } else {
        outln!(
            "{}, {} in total.",
            plural(matches.total as u64, "match", "matches"),
            format_bytes(total)
        );
    }
}

fn signed_bytes(delta: i64) -> String {
    let sign = if delta < 0 { '-' } else { '+' };
    format!("{sign}{}", format_bytes(delta.unsigned_abs()))
}

fn print_changes(changes: &Changes) {
    let delta = i128::from(changes.after) - i128::from(changes.before);
    outln!();
    let total = if delta.unsigned_abs() < 1 << 20 {
        "about the same size".to_string()
    } else {
        format!(
            "{} ({} → {})",
            signed_bytes(i64::try_from(delta).unwrap_or(0)),
            format_bytes(changes.before),
            format_bytes(changes.after)
        )
    };
    outln!("Since the scan of {}: {total}", date_time(changes.since));
    let line = |c: &Change| {
        outln!(
            "  {:>10}  {}",
            signed_bytes(c.delta()),
            short_path(&c.path.display().to_string())
        );
    };
    if !changes.grew.is_empty() {
        outln!("Grew:");
        changes.grew.iter().take(8).for_each(line);
    }
    if !changes.shrank.is_empty() {
        outln!("Shrank:");
        changes.shrank.iter().take(8).for_each(line);
    }
    if changes.grew.is_empty() && changes.shrank.is_empty() {
        outln!("  No folder changed by much.");
    }
}

fn json_node(tree: &ScanTree, id: NodeId, depth: usize, top: usize) -> JsonNode {
    let view = tree.view(id).unwrap_or_else(|| unreachable_view(id));
    let mut children = Vec::new();
    let mut omitted = None;
    if depth > 0 {
        let ids = tree.children_by_size(id);
        if ids.len() > top {
            let size = ids[top..]
                .iter()
                .filter_map(|c| tree.get(*c))
                .map(|n| n.size())
                .sum();
            omitted = Some(Omitted {
                entries: ids.len() - top,
                size,
            });
        }
        children = ids
            .into_iter()
            .take(top)
            .map(|c| json_node(tree, c, depth - 1, top))
            .collect();
    }
    JsonNode {
        view,
        path: tree.path(id),
        children,
        omitted,
    }
}

/// Ids always come from the tree itself, so a missing node is a logic error; render a
/// placeholder instead of panicking in production code.
fn unreachable_view(id: NodeId) -> NodeView {
    NodeView {
        id,
        name: "?".into(),
        kind: spacerise_core::scan::NodeKind::Other,
        size: 0,
        apparent_size: 0,
        files: 0,
        mtime: None,
        newest_mtime: None,
        cloud_only: false,
        hardlink: false,
        incomplete: false,
        mount_point: false,
        has_children: false,
    }
}

fn print_human(tree: &ScanTree, args: &ScanArgs) {
    let Some(root) = tree.root() else { return };
    let stats = tree.stats();
    outln!(
        "{}  {}  ({}, {}, {:.1}s)",
        safe(&tree.root_path().display().to_string()),
        format_bytes(root.size()),
        plural(stats.files, "file", "files"),
        plural(stats.dirs, "folder", "folders"),
        stats.duration_ms as f64 / 1000.0
    );
    outln!();
    print_children(tree, NodeId::ROOT, root.size(), args.depth, args.top, 1);

    if args.types {
        outln!();
        outln!("By type:");
        for t in type_summary(tree, NodeId::ROOT) {
            outln!(
                "  {:>9}  {}  {}  {:<12} ({})",
                format_bytes(t.size),
                percent(t.size, root.size()),
                bar(t.size, root.size()),
                t.file_type.label(),
                plural(t.files, "file", "files")
            );
        }
    }

    if stats.cloud_only > 0 {
        outln!();
        outln!(
            "Not downloaded, so taking no space on this disk: {}.",
            plural(stats.cloud_only, "cloud-only item", "cloud-only items")
        );
    }
    if stats.errors > 0 {
        let denied = tree
            .issues()
            .iter()
            .filter(|i| i.kind == IssueKind::PermissionDenied)
            .count();
        outln!();
        outln!(
            "Could not read {} ({} permission denied). Their size is not included.",
            plural(stats.errors, "entry", "entries"),
            count(denied as u64)
        );
        if denied > 0 && cfg!(target_os = "macos") {
            outln!(
                "Tip: give your terminal Full Disk Access in System Settings › Privacy & Security."
            );
        }
    }
}

fn print_children(tree: &ScanTree, id: NodeId, total: u64, depth: usize, top: usize, level: usize) {
    if depth == 0 {
        return;
    }
    let ids = tree.children_by_size(id);
    let indent = "  ".repeat(level);
    for child in ids.iter().take(top) {
        let Some(node) = tree.get(*child) else {
            continue;
        };
        let mut name = safe(&tree.name(*child).to_string_lossy()).into_owned();
        if node.is_dir() {
            name.push(std::path::MAIN_SEPARATOR);
        }
        let mut notes = Vec::new();
        if node.is_cloud_only() {
            notes.push("cloud only");
        }
        if node.is_mount_point() {
            notes.push("other disk, not scanned");
        }
        if node.is_incomplete() {
            notes.push("partly unreadable");
        }
        if node.is_hardlink_duplicate() {
            notes.push("hard link, counted once");
        }
        let notes = if notes.is_empty() {
            String::new()
        } else {
            format!("  [{}]", notes.join(", "))
        };
        outln!(
            "{indent}{:>9}  {}  {}  {name}{notes}",
            format_bytes(node.size()),
            percent(node.size(), total),
            bar(node.size(), total),
        );
        if node.is_dir() {
            print_children(tree, *child, total, depth - 1, top, level + 1);
        }
    }
    if ids.len() > top {
        let rest: u64 = ids[top..]
            .iter()
            .filter_map(|c| tree.get(*c))
            .map(|n| n.size())
            .sum();
        outln!(
            "{indent}{:>9}  … and {}",
            format_bytes(rest),
            plural((ids.len() - top) as u64, "more entry", "more entries")
        );
    }
}
