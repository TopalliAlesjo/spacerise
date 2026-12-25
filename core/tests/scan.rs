//! Integration tests for the scanner. Everything runs in throw-away temp folders.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::Path;
use std::sync::Mutex;
#[cfg(unix)]
use std::sync::atomic::{AtomicUsize, Ordering};

use spacerise_core::Error;
use spacerise_core::scan::{CancelToken, NodeKind, ScanOptions, ScanProgress, ScanTree, scan};

fn write(path: &Path, bytes: usize) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

fn scan_dir(path: &Path) -> ScanTree {
    scan(&ScanOptions::new(path), &CancelToken::new(), |_| {}).unwrap()
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join("a/one.bin"), 10_000);
    write(&root.join("a/two.bin"), 20_000);
    write(&root.join("a/deep/three.bin"), 30_000);
    write(&root.join("b/four.txt"), 4_000);
    write(&root.join("five.txt"), 500);
    fs::create_dir_all(root.join("empty")).unwrap();
    dir
}

#[test]
fn counts_files_dirs_and_apparent_size() {
    let dir = fixture();
    let tree = scan_dir(dir.path());
    let root = tree.root().unwrap();
    assert_eq!(root.kind(), NodeKind::Dir);
    assert_eq!(root.apparent_size(), 64_500);
    assert_eq!(root.file_count(), 5);
    assert_eq!(tree.stats().files, 5);
    assert_eq!(tree.stats().dirs, 5); // root, a, a/deep, b, empty
    assert_eq!(tree.stats().errors, 0);
    // Allocated size is at least the logical size for non-sparse files.
    assert!(root.size() >= 64_500 || cfg!(windows));
}

#[test]
fn children_are_sorted_largest_first() {
    let dir = fixture();
    let tree = scan_dir(dir.path());
    let names: Vec<String> = tree
        .children_by_size(spacerise_core::scan::NodeId::ROOT)
        .into_iter()
        .map(|id| tree.name(id).to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.first().map(String::as_str), Some("a"));
    assert!(names.contains(&"empty".to_string()));
}

#[test]
fn paths_resolve_back_to_nodes() {
    let dir = fixture();
    let tree = scan_dir(dir.path());
    let deep = dir.path().join("a/deep/three.bin");
    let id = tree.find(&deep).expect("file is in the tree");
    assert_eq!(tree.path(id), deep);
    let node = tree.get(id).unwrap();
    assert_eq!(node.kind(), NodeKind::File);
    assert_eq!(node.apparent_size(), 30_000);
}

#[test]
fn scanning_a_single_file_works() {
    let dir = fixture();
    let tree = scan_dir(&dir.path().join("five.txt"));
    assert_eq!(tree.len(), 1);
    assert_eq!(tree.root().unwrap().kind(), NodeKind::File);
    assert_eq!(tree.root().unwrap().apparent_size(), 500);
}

#[test]
fn skip_list_excludes_subtrees() {
    let dir = fixture();
    let mut options = ScanOptions::new(dir.path());
    options.skip.push(dir.path().join("a"));
    let tree = scan(&options, &CancelToken::new(), |_| {}).unwrap();
    assert_eq!(tree.root().unwrap().apparent_size(), 4_500);
    assert!(tree.find(&dir.path().join("a")).is_none());
}

#[test]
fn cancelled_scan_returns_cancelled() {
    let dir = fixture();
    let token = CancelToken::new();
    token.cancel();
    let result = scan(&ScanOptions::new(dir.path()), &token, |_| {});
    assert!(matches!(result, Err(Error::Cancelled)));
}

/// Each folder holds two links to the next one, so a few links make a walk that lasts far longer
/// than the time between two progress reports.
#[cfg(unix)]
#[test]
fn cancelling_from_progress_callback_stops_a_scan() {
    let dir = tempfile::tempdir().unwrap();
    let level = |n: usize| dir.path().join(format!("level-{n}"));
    for n in 0..=17 {
        fs::create_dir(level(n)).unwrap();
        for name in ["a", "b"].iter().filter(|_| n > 0) {
            std::os::unix::fs::symlink(level(n), level(n - 1).join(name)).unwrap();
        }
    }
    let options = ScanOptions {
        follow_symlinks: true,
        threads: 1,
        ..ScanOptions::new(level(0))
    };
    let token = CancelToken::new();
    let reports = AtomicUsize::new(0);
    let result = scan(&options, &token, |_| {
        reports.fetch_add(1, Ordering::Relaxed);
        token.cancel();
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    // The whole walk would give many more.
    let reports = reports.into_inner();
    assert!(reports <= 5, "{reports}");
}

#[test]
fn progress_reports_final_totals() {
    let dir = fixture();
    let last = Mutex::new(ScanProgress::default());
    scan(&ScanOptions::new(dir.path()), &CancelToken::new(), |p| {
        *last.lock().unwrap() = p.clone();
    })
    .unwrap();
    let last = last.lock().unwrap().clone();
    assert_eq!(last.files, 5);
    assert_eq!(last.dirs, 5);
    // A folder being read is reported for display.
    assert!(last.current.is_some_and(|p| p.starts_with(dir.path())));
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn symlinks_are_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        write(&outside.join("huge.bin"), 100_000);
        let scanned = dir.path().join("scanned");
        write(&scanned.join("small.txt"), 10);
        symlink(&outside, scanned.join("link-to-outside")).unwrap();
        symlink(outside.join("huge.bin"), scanned.join("link-to-file")).unwrap();

        let tree = scan_dir(&scanned);
        let link = tree.find(&scanned.join("link-to-outside")).unwrap();
        assert_eq!(tree.get(link).unwrap().kind(), NodeKind::Symlink);
        assert!(tree.children(link).next().is_none(), "link was entered");
        // Only the small file and the two links themselves (a few bytes each) are counted.
        assert!(tree.root().unwrap().apparent_size() < 1_000);
    }

    #[test]
    fn symlink_loops_do_not_hang() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        fs::create_dir_all(&a).unwrap();
        symlink(dir.path(), a.join("back-to-root")).unwrap();
        let tree = scan_dir(dir.path());
        assert_eq!(tree.stats().dirs, 2);
    }

    #[test]
    fn hard_links_are_counted_once() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("a/original.bin");
        write(&original, 50_000);
        fs::create_dir_all(dir.path().join("b")).unwrap();
        fs::hard_link(&original, dir.path().join("b/link.bin")).unwrap();

        let tree = scan_dir(dir.path());
        assert_eq!(tree.root().unwrap().apparent_size(), 50_000);
        let a = tree.get(tree.find(&original).unwrap()).unwrap();
        let b = tree
            .get(tree.find(&dir.path().join("b/link.bin")).unwrap())
            .unwrap();
        // "a/original.bin" sorts first, so it keeps the size.
        assert!(!a.is_hardlink_duplicate());
        assert!(b.is_hardlink_duplicate());
        assert_eq!(b.size(), 0);
    }

    #[test]
    fn unreadable_directories_are_reported_and_scan_continues() {
        if fs::read_dir("/root").is_ok() {
            return; // running as root: permissions are not enforced
        }
        let dir = fixture();
        let locked = dir.path().join("locked");
        write(&locked.join("secret.bin"), 1_000);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

        let tree = scan_dir(dir.path());
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

        assert!(tree.stats().errors >= 1);
        let issue = &tree.issues()[0];
        assert_eq!(
            issue.kind,
            spacerise_core::scan::IssueKind::PermissionDenied
        );
        let node = tree.get(tree.find(&locked).unwrap()).unwrap();
        assert!(node.is_incomplete());
        // The rest of the tree is still there.
        assert_eq!(tree.root().unwrap().file_count(), 5);
    }
}

/// Windows: paths longer than 260 characters must scan without errors.
#[cfg(windows)]
#[test]
fn long_paths_are_supported_on_windows() {
    let dir = tempfile::tempdir().unwrap();
    let mut deep = dir.path().to_path_buf();
    while deep.as_os_str().len() < 400 {
        deep.push("a-rather-long-folder-name-for-testing");
    }
    write(&deep.join("file.bin"), 1_234);
    let tree = scan_dir(dir.path());
    assert_eq!(tree.stats().errors, 0, "{:?}", tree.issues());
    assert_eq!(tree.root().unwrap().apparent_size(), 1_234);
    assert!(tree.find(&deep.join("file.bin")).is_some());
}

/// Many entries spread over several worker batches: every name and path must match the disk.
#[test]
fn names_and_paths_are_exact_across_many_batches() {
    let dir = tempfile::tempdir().unwrap();
    let mut expected = std::collections::BTreeSet::new();
    for i in 0..12_000 {
        let path = dir
            .path()
            .join(format!("d{}/sub{}/file-{i}.bin", i % 37, i % 5));
        write(&path, 1);
        expected.insert(path);
    }
    let tree = scan_dir(dir.path());
    assert_eq!(tree.stats().files, 12_000);
    let mut found = std::collections::BTreeSet::new();
    for id in tree.ids() {
        let node = tree.get(id).unwrap();
        if node.kind() == NodeKind::File {
            let path = tree.path(id);
            assert_eq!(tree.find(&path), Some(id));
            found.insert(path);
        }
    }
    assert_eq!(found, expected);
}
