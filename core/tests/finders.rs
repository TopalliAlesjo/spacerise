//! Large files, old files and duplicates, on generated temp folders.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use spacerise_core::analyze::now_secs;
use spacerise_core::finders::duplicates::{DuplicateOptions, find_duplicates};
use spacerise_core::finders::{find_large, find_old};
use spacerise_core::scan::{CancelToken, ScanOptions, scan};

/// Deterministic pseudo-random content, so files are not trivially compressible or equal.
fn content(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x & 0xff) as u8
        })
        .collect()
}

fn write(path: &Path, data: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

#[test]
fn duplicates_are_confirmed_by_full_hash() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let data = content(1, 300_000);
    write(&root.join("a/photo.jpg"), &data);
    write(&root.join("b/photo-copy.jpg"), &data);
    // Same size, same first and last 16 kB, different middle: only the full hash can tell.
    let mut near = data.clone();
    near[150_000] ^= 0xff;
    write(&root.join("c/almost.jpg"), &near);
    // Small identical files: the partial hash covers them completely.
    write(&root.join("small/1.txt"), b"same small content");
    write(&root.join("small/2.txt"), b"same small content");
    // Empty files are never duplicates.
    write(&root.join("e1"), b"");
    write(&root.join("e2"), b"");

    let options = DuplicateOptions {
        root: root.to_path_buf(),
        min_size: 1,
    };
    let report = find_duplicates(&options, &CancelToken::new(), |_| {}).unwrap();
    assert_eq!(report.groups.len(), 2, "{:#?}", report.groups);
    let big = &report.groups[0];
    assert_eq!(big.size, 300_000);
    assert_eq!(big.files.len(), 2);
    assert!(big.files.iter().all(|f| !f.path.ends_with("almost.jpg")));
    assert_eq!(big.wasted, 300_000);
    // The hash shown is the one of the whole content, not the partial one.
    let full = blake3::hash(&data).to_hex().to_string();
    assert_eq!(big.hash, full[..16]);
    assert_eq!(report.wasted, 300_000 + 18);
}

#[test]
fn duplicates_respect_min_size() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("x/1"), b"tiny but equal");
    write(&dir.path().join("x/2"), b"tiny but equal");
    let options = DuplicateOptions {
        root: dir.path().to_path_buf(),
        min_size: 1_000,
    };
    let report = find_duplicates(&options, &CancelToken::new(), |_| {}).unwrap();
    assert!(report.groups.is_empty());
}

#[cfg(unix)]
#[test]
fn hard_links_are_not_duplicates() {
    let dir = tempfile::tempdir().unwrap();
    let data = content(7, 100_000);
    write(&dir.path().join("orig.bin"), &data);
    fs::hard_link(dir.path().join("orig.bin"), dir.path().join("link.bin")).unwrap();
    let options = DuplicateOptions {
        root: dir.path().to_path_buf(),
        min_size: 1,
    };
    let report = find_duplicates(&options, &CancelToken::new(), |_| {}).unwrap();
    assert!(report.groups.is_empty(), "{:#?}", report.groups);
}

#[test]
fn duplicate_search_can_be_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("a"), &content(3, 10_000));
    let cancel = CancelToken::new();
    cancel.cancel();
    let options = DuplicateOptions {
        root: dir.path().to_path_buf(),
        min_size: 1,
    };
    assert!(matches!(
        find_duplicates(&options, &cancel, |_| {}),
        Err(spacerise_core::Error::Cancelled)
    ));
}

#[test]
fn large_files_are_listed_largest_first() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("movies/film.mkv"), &content(1, 800_000));
    write(&dir.path().join("iso/disk.iso"), &content(2, 500_000));
    write(&dir.path().join("notes.txt"), &content(3, 1_000));
    let tree = scan(&ScanOptions::new(dir.path()), &CancelToken::new(), |_| {}).unwrap();
    let large = find_large(&tree, 100_000, 10, None);
    assert_eq!(large.len(), 2);
    assert!(large[0].path.ends_with("film.mkv"));
    assert!(large[1].path.ends_with("disk.iso"));
    assert_eq!(find_large(&tree, 100_000, 1, None).len(), 1);
    // Only disk images.
    let isos = find_large(
        &tree,
        1,
        10,
        Some(spacerise_core::finders::types::FileType::DiskImage),
    );
    assert_eq!(isos.len(), 1);
    assert!(isos[0].path.ends_with("disk.iso"));
    assert_eq!(
        large[0].file_type,
        spacerise_core::finders::types::FileType::Video
    );
}

#[test]
fn old_files_use_the_later_of_access_and_modification_time() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("old-installer.dmg");
    let recent = dir.path().join("today.pdf");
    write(&old, &content(1, 50_000));
    write(&recent, &content(2, 50_000));
    let year_ago = SystemTime::now() - Duration::from_secs(365 * 86_400);
    let times = fs::FileTimes::new()
        .set_accessed(year_ago)
        .set_modified(year_ago);
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_times(times)
        .unwrap();

    let found = find_old(
        &[dir.path().to_path_buf()],
        180,
        1,
        now_secs(),
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].path.ends_with("old-installer.dmg"));
}
