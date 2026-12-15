//! End-to-end tests that run the real `spacerise` binary on generated folders.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

/// Runs the binary with its own data and config folders, so tests never touch the user's.
fn spacerise(args: &[&str]) -> Output {
    static DIRS: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let dirs = DIRS.get_or_init(|| tempfile::tempdir().unwrap());
    Command::new(env!("CARGO_BIN_EXE_spacerise"))
        .args(args)
        .env("SPACERISE_DATA_DIR", dirs.path().join("data"))
        .env("SPACERISE_CONFIG_DIR", dirs.path().join("config"))
        .output()
        .expect("binary runs")
}

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("big/movie.bin"), 300_000);
    write(&dir.path().join("small/note.txt"), 1_000);
    dir
}

#[test]
fn scan_prints_largest_folder_first() {
    let dir = fixture();
    let out = spacerise(&["scan", dir.path().to_str().unwrap()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let big = text.find("big").expect("big listed");
    let small = text.find("small").expect("small listed");
    assert!(big < small, "output:\n{text}");
}

#[test]
fn scan_json_is_valid_and_complete() {
    let dir = fixture();
    let out = spacerise(&[
        "scan",
        dir.path().to_str().unwrap(),
        "--json",
        "--depth",
        "2",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["stats"]["files"], 2);
    assert_eq!(value["tree"]["apparentSize"], 301_000);
    let first = &value["tree"]["children"][0];
    assert_eq!(first["name"], "big");
    assert_eq!(first["children"][0]["name"], "movie.bin");
}

#[test]
fn scan_find_lists_matches_largest_first() {
    let dir = fixture();
    write(&dir.path().join("small/Movie-copy.bin"), 10_000);
    let out = spacerise(&["scan", dir.path().to_str().unwrap(), "--find", "MOVIE"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let big = text.find("movie.bin").expect("movie listed");
    let copy = text.find("Movie-copy.bin").expect("copy listed");
    assert!(big < copy, "output:\n{text}");
    assert!(text.contains("2 matches"), "output:\n{text}");
    assert!(!text.contains("note.txt"));

    let out = spacerise(&[
        "scan",
        dir.path().to_str().unwrap(),
        "--find",
        "*.txt",
        "--json",
    ]);
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["matches"]["total"], 1);
    assert_eq!(value["matches"]["entries"][0]["name"], "note.txt");
}

#[test]
fn second_scan_shows_what_changed() {
    let dir = fixture();
    let data = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    let first = spacerise_with_data(&["scan", path, "--json"], data.path());
    let value: serde_json::Value = serde_json::from_slice(&first.stdout).unwrap();
    assert!(
        value.get("changes").is_none(),
        "first scan has nothing to compare"
    );
    write(&dir.path().join("grown/huge.bin"), 30 << 20);
    let second = spacerise_with_data(&["scan", path, "--json"], data.path());
    let value: serde_json::Value = serde_json::from_slice(&second.stdout).unwrap();
    let grew = &value["changes"]["grew"][0];
    assert!(grew["path"].as_str().unwrap().ends_with("grown"), "{value}");
    assert_eq!(grew["before"], 0);
    // --no-history neither compares nor records.
    let third = spacerise_with_data(&["scan", path, "--json", "--no-history"], data.path());
    let value: serde_json::Value = serde_json::from_slice(&third.stdout).unwrap();
    assert!(value.get("changes").is_none());
}

#[test]
fn scan_of_missing_path_fails_cleanly() {
    let out = spacerise(&["scan", "/definitely/not/here/spacerise"]);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("could not scan"), "stderr: {err}");
}

#[test]
fn disks_json_is_an_array() {
    let out = spacerise(&["disks", "--json"]);
    assert!(out.status.success());
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(value.is_array());
}

fn spacerise_with_data(args: &[&str], data: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_spacerise"))
        .args(args)
        .env("SPACERISE_DATA_DIR", data)
        .output()
        .expect("binary runs")
}

#[test]
fn remove_dry_run_keeps_files() {
    let dir = fixture();
    let data = tempfile::tempdir().unwrap();
    let target = dir.path().join("big/movie.bin");
    let out = spacerise_with_data(
        &["remove", target.to_str().unwrap(), "--dry-run"],
        data.path(),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(target.exists());
    assert!(String::from_utf8_lossy(&out.stdout).contains("Dry run"));
}

#[test]
fn remove_without_confirmation_refuses_when_not_interactive() {
    let dir = fixture();
    let data = tempfile::tempdir().unwrap();
    let target = dir.path().join("big/movie.bin");
    let out = spacerise_with_data(&["remove", target.to_str().unwrap()], data.path());
    assert!(!out.status.success());
    assert!(target.exists());
}

#[test]
fn remove_permanent_with_yes_deletes_and_logs() {
    let dir = fixture();
    let data = tempfile::tempdir().unwrap();
    let target = dir.path().join("big");
    let out = spacerise_with_data(
        &[
            "remove",
            target.to_str().unwrap(),
            "--permanent",
            "--yes",
            "--json",
        ],
        data.path(),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!target.exists());
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["report"]["cleaned"], 1);

    let history = spacerise_with_data(&["history", "--json"], data.path());
    let records: serde_json::Value = serde_json::from_slice(&history.stdout).unwrap();
    assert_eq!(records.as_array().unwrap().len(), 1);
    assert_eq!(records[0]["source"], "cli");
}

#[cfg(unix)]
#[test]
fn system_files_are_refused_even_with_yes() {
    let data = tempfile::tempdir().unwrap();
    let out = spacerise_with_data(
        &["remove", "/etc/hosts", "--permanent", "--yes", "--json"],
        data.path(),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["plan"]["entries"].as_array().unwrap().len(), 0);
    assert_eq!(value["plan"]["refused"].as_array().unwrap().len(), 1);
    assert!(Path::new("/etc/hosts").exists());
}

#[test]
fn clean_accepts_short_rule_names() {
    let data = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let out = spacerise_with_data(
        &[
            "clean",
            "--category",
            "node_modules",
            "--root",
            root.path().to_str().unwrap(),
            "--no-providers",
            "--dry-run",
        ],
        data.path(),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn protected_folders_are_never_removed() {
    let dir = fixture();
    let config = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_spacerise"))
            .args(args)
            // Keep the test's settings away from the real ones on every OS.
            .env("SPACERISE_CONFIG_DIR", config.path())
            .env("SPACERISE_DATA_DIR", data.path())
            .output()
            .unwrap()
    };
    let big = dir.path().join("big");
    assert!(
        run(&["protect", "add", big.to_str().unwrap()])
            .status
            .success()
    );
    let out = run(&[
        "remove",
        big.to_str().unwrap(),
        "--permanent",
        "--yes",
        "--json",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["plan"]["entries"].as_array().unwrap().len(), 0);
    assert_eq!(
        value["plan"]["refused"][0]["reason"]["kind"],
        "userProtected"
    );
    assert!(big.exists());
    assert!(
        run(&["protect", "remove", big.to_str().unwrap()])
            .status
            .success()
    );
}
