//! End-to-end tests that run the real `spacerise` binary on generated folders.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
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
        // Never the user's real settings.
        .env("SPACERISE_CONFIG_DIR", data.join("config"))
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
    assert_eq!(out.status.code(), Some(1), "every item was refused");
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
    assert_eq!(out.status.code(), Some(1), "every item was refused");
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

/// A folder with its own data and settings, where commands run from `work/`.
struct Sandbox {
    root: PathBuf,
    _dir: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Sandbox {
        let dir = tempfile::tempdir().unwrap();
        // On macOS the temporary folder is behind a symlink; commands see the real path.
        let root = if cfg!(windows) {
            dir.path().to_path_buf()
        } else {
            dir.path().canonicalize().unwrap()
        };
        fs::create_dir_all(root.join("work")).unwrap();
        Sandbox { root, _dir: dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_spacerise"));
        command
            .args(args)
            .current_dir(self.path("work"))
            .env("SPACERISE_DATA_DIR", self.path("data"))
            .env("SPACERISE_CONFIG_DIR", self.path("config"))
            // The safety guard only lets rules clean in the home and temporary folders.
            .env("TMPDIR", &self.root)
            .env("TEMP", &self.root)
            .env("TMP", &self.root);
        command
    }

    fn run(&self, args: &[&str]) -> Ran {
        Ran::from(self.command(args).output().unwrap())
    }

    /// Runs with an output nobody reads, like `| head` after it has seen enough.
    fn run_closed(&self, args: &[&str]) -> Ran {
        use std::io::Write;
        let (reader, mut writer) = std::io::pipe().unwrap();
        drop(reader);
        // On macOS a program started by another test at the same moment can inherit the reading
        // end. Wait until it is gone, or the output would not be closed yet.
        while writer.write(b"x").is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let child = self
            .command(args)
            .stdout(writer)
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        Ran::from(child.wait_with_output().unwrap())
    }

    /// A `node_modules` rule match, just created.
    fn node_project(&self, name: &str) -> PathBuf {
        write(&self.path(name).join("package.json"), 2);
        write(&self.path(name).join("node_modules/a/index.js"), 5_000);
        self.path(name).join("node_modules")
    }

    /// Adds a cleaning rule of its own, without an age limit.
    fn add_review_rule(&self) {
        fs::create_dir_all(self.path("config/rules")).unwrap();
        fs::write(
            self.path("config/rules/test.toml"),
            r#"
[[rule]]
id = "test.review-me"
name = "Review me"
description = "Test rule"
category = "dev-artifacts"
risk = "review"
dir_name = "review-me"
"#,
        )
        .unwrap();
    }
}

struct Ran {
    code: Option<i32>,
    out: String,
    err: String,
}

impl Ran {
    fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.out).unwrap_or_else(|e| panic!("{e}: {}{}", self.out, self.err))
    }
}

impl From<Output> for Ran {
    fn from(output: Output) -> Ran {
        Ran {
            code: output.status.code(),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}

#[test]
fn protect_accepts_any_way_of_writing_a_path() {
    let s = Sandbox::new();
    write(&s.path("keep/a.txt"), 10);
    let added = s.run(&["protect", "add", "../keep", "--json"]);
    assert_eq!(added.code, Some(0), "{}", added.err);
    let value = added.json();
    assert_eq!(value["changed"], true);
    assert_eq!(value["exists"], true);
    let saved = value["protected"][0].as_str().unwrap();
    // Saved as written: what a link or a missing folder means can change later. Windows itself
    // drops `..` from a path before looking at the disk, so there it is already gone.
    let written = if cfg!(windows) { "keep" } else { "../keep" };
    assert!(Path::new(saved).ends_with(written), "{saved}");

    // Every way of writing it is the same folder.
    let keep = s.path("keep");
    let again = s.run(&["protect", "add", keep.to_str().unwrap()]);
    assert!(again.out.contains("Already protected"), "{}", again.out);
    let refused = s.run(&["remove", "../keep/a.txt", "--permanent", "--yes"]);
    assert_eq!(refused.code, Some(1));
    assert!(keep.join("a.txt").exists());

    let removed = s.run(&["protect", "remove", "../work/../keep/", "--json"]);
    assert_eq!(removed.json()["changed"], true);
    assert_eq!(removed.json()["protected"], serde_json::json!([]));
}

#[test]
fn dotted_entries_saved_by_older_versions_still_protect() {
    let s = Sandbox::new();
    write(&s.path("keep/a.txt"), 10);
    fs::create_dir_all(s.path("config")).unwrap();
    // The folder in the middle no longer exists.
    let saved = s.path("gone").join("..").join("keep");
    fs::write(
        s.path("config/settings.json"),
        serde_json::json!({ "protected": [saved] }).to_string(),
    )
    .unwrap();
    let refused = s.run(&["remove", "../keep", "--permanent", "--yes", "--json"]);
    assert_eq!(refused.code, Some(1));
    assert_eq!(
        refused.json()["plan"]["refused"][0]["reason"]["kind"],
        "userProtected"
    );
    let removed = s.run(&["protect", "remove", "../keep"]);
    assert!(
        removed.out.contains("No longer protected"),
        "{}",
        removed.out
    );
}

#[cfg(unix)]
#[test]
fn a_folder_protected_through_a_link_stays_protected_when_the_link_moves() {
    let s = Sandbox::new();
    write(&s.path("v1/p/a.txt"), 10);
    write(&s.path("v2/p/b.txt"), 10);
    let link = s.path("cur");
    std::os::unix::fs::symlink(s.path("v1"), &link).unwrap();
    s.run(&["protect", "add", "../cur/p"]);
    let refused = |path: &str| {
        let ran = s.run(&["remove", path, "--permanent", "--yes", "--json"]);
        ran.json()["plan"]["refused"][0]["reason"]["kind"] == "userProtected"
    };
    assert!(refused("../cur/p") && refused("../v1/p"));
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(s.path("v2"), &link).unwrap();
    assert!(refused("../cur/p") && refused("../v2/p"));
    let removed = s.run(&["protect", "remove", "../v2/p", "--json"]);
    assert_eq!(removed.json()["changed"], true);
}

#[test]
fn protecting_a_missing_path_warns() {
    let s = Sandbox::new();
    let added = s.run(&["protect", "add", "../typo"]);
    assert_eq!(added.code, Some(0));
    assert!(added.err.contains("does not exist"), "{}", added.err);
    assert!(added.out.contains("Protected"), "{}", added.out);
}

#[test]
fn remove_permanent_deletes_only_what_was_given() {
    let s = Sandbox::new();
    write(&s.path("a/x.bin"), 2_000);
    write(&s.path("b/y.bin"), 2_000);
    let ran = s.run(&["remove", "../a", "--permanent", "--yes"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(!s.path("a").exists());
    assert!(s.path("b/y.bin").exists() && s.path("work").exists());
    assert!(
        ran.out.contains("will be DELETED PERMANENTLY"),
        "{}",
        ran.out
    );
    assert!(ran.out.contains("Total: 1 item,"), "{}", ran.out);
    assert!(ran.out.contains("Freed"), "{}", ran.out);
}

#[cfg(unix)]
#[test]
fn removing_a_link_with_a_trailing_slash_keeps_its_target() {
    let s = Sandbox::new();
    write(&s.path("target/data.bin"), 2_000);
    std::os::unix::fs::symlink(s.path("target"), s.path("link")).unwrap();
    let ran = s.run(&["remove", "../link/", "--permanent", "--yes", "--json"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(fs::symlink_metadata(s.path("link")).is_err());
    assert!(s.path("target/data.bin").exists());

    // `..` after a link starts from the link's target, as in a shell.
    write(&s.path("deep/er/in.bin"), 10);
    write(&s.path("deep/x"), 10);
    write(&s.path("x"), 10);
    std::os::unix::fs::symlink(s.path("deep/er"), s.path("hop")).unwrap();
    let ran = s.run(&["remove", "../hop/../x", "--permanent", "--yes"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(!s.path("deep/x").exists());
    assert!(s.path("x").exists());
}

#[cfg(unix)]
#[test]
fn control_characters_in_names_are_escaped() {
    let s = Sandbox::new();
    let name = "evil\n  9.9 GB  fake\x1b[2K\rhidden";
    write(&s.path("files").join(name), 2_000);
    let target = s.path("files").join(name);
    for args in [
        vec!["scan", "../files", "--no-history"],
        vec!["scan", "../files", "--no-history", "--find", "evil"],
        vec!["remove", target.to_str().unwrap(), "--dry-run"],
        vec!["remove", "../files", "--dry-run", "--list-files"],
        vec!["large", "../files", "--min-size", "1kB"],
    ] {
        let ran = s.run(&args);
        assert_eq!(ran.code, Some(0), "{args:?} {}", ran.err);
        assert!(!ran.out.contains(['\x1b', '\r']), "{args:?}: {:?}", ran.out);
        assert!(
            ran.out.contains("evil\\n  9.9 GB  fake\\u{1b}[2K\\rhidden"),
            "{args:?}: {}",
            ran.out
        );
    }
    // JSON keeps the real name.
    let json = s
        .run(&["scan", "../files", "--no-history", "--json"])
        .json();
    assert_eq!(json["tree"]["children"][0]["name"], name);
}

#[test]
fn a_closed_output_ends_quietly() {
    let s = Sandbox::new();
    for args in [&["rules"][..], &["scan", "."], &["disks", "--json"]] {
        let ran = s.run_closed(args);
        assert_eq!(ran.code, Some(0), "{args:?}: {}", ran.err);
        assert_eq!(ran.err, "", "{args:?}");
    }
}

#[test]
fn a_clean_with_an_unseen_preview_does_not_start() {
    let s = Sandbox::new();
    write(&s.path("a/x.bin"), 2_000);
    let ran = s.run_closed(&["remove", "../a", "--permanent", "--yes"]);
    assert_eq!(ran.code, Some(1), "{}", ran.err);
    assert!(ran.err.contains("nothing was changed"), "{}", ran.err);
    assert!(s.path("a/x.bin").exists());
}

#[test]
fn missing_paths_are_named_and_fail_when_nothing_is_left() {
    let s = Sandbox::new();
    write(&s.path("a/x.bin"), 2_000);
    let ran = s.run(&["remove", "../nope", "../nada", "--permanent", "--yes"]);
    assert_eq!(ran.code, Some(1));
    assert!(
        ran.err.contains("nope does not exist") && ran.err.contains("nada does not exist"),
        "{}",
        ran.err
    );
    // One of two missing: the other is cleaned, and the missing one is reported.
    let ran = s.run(&[
        "remove",
        "../nope",
        "../a",
        "--permanent",
        "--yes",
        "--json",
    ]);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    let value = ran.json();
    assert_eq!(value["report"]["cleaned"], 1);
    assert_eq!(value["permanent"], true);
    let missing = value["missing"].as_array().unwrap();
    assert_eq!(missing.len(), 1);
    assert!(missing[0].as_str().unwrap().ends_with("nope"));
}

#[cfg(unix)]
#[test]
fn a_failed_clean_exits_with_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let s = Sandbox::new();
    write(&s.path("locked/x.bin"), 2_000);
    let locked = s.path("locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    // Administrators ignore permissions: nothing to test then.
    let enforced = fs::write(locked.join("probe"), "").is_err();
    let ran = s.run(&["remove", "../locked/x.bin", "--permanent", "--yes"]);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    if enforced {
        assert_eq!(ran.code, Some(1), "{}", ran.out);
        assert!(ran.out.contains("Nothing was cleaned"), "{}", ran.out);
        assert!(ran.out.contains("failed:"), "{}", ran.out);
        assert!(locked.join("x.bin").exists());
    }
}

#[test]
fn a_permanent_dry_run_says_so() {
    let s = Sandbox::new();
    write(&s.path("a/x.bin"), 2_000);
    let ran = s.run(&["remove", "../a", "--dry-run", "--permanent"]);
    assert_eq!(ran.code, Some(0));
    assert!(
        ran.out.contains("would be DELETED PERMANENTLY"),
        "{}",
        ran.out
    );
    assert!(!ran.out.contains("trash"), "{}", ran.out);
    let ran = s.run(&["remove", "../a", "--dry-run"]);
    assert!(
        ran.out.contains("would be moved to the trash"),
        "{}",
        ran.out
    );
    assert!(s.path("a/x.bin").exists());
}

#[test]
fn the_same_folder_is_counted_once() {
    let s = Sandbox::new();
    write(&s.path("n/x.bin"), 2_000);
    // Another letter case names the same folder only where the disk ignores case.
    let same = s.path("N").exists();
    let mut args = vec!["remove", "../n", "../n/", "../work/../n", "../n/x.bin"];
    if same {
        args.extend(["../N", "../N/x.bin"]);
    }
    args.extend(["--dry-run", "--json"]);
    let value = s.run(&args).json();
    assert_eq!(
        value["plan"]["entries"].as_array().unwrap().len(),
        1,
        "{value}"
    );
}

#[test]
fn dlls_are_listed_apart_and_never_cleaned() {
    let s = Sandbox::new();
    s.add_review_rule();
    for i in 0..5 {
        write(&s.path(&format!("proj/review-me/bin/lib{i}.dll")), 5_000);
    }
    let analyze = [
        "analyze",
        "--root",
        "..",
        "--no-providers",
        "-c",
        "review-me",
    ];
    let clean = clean_args(&["-c", "review-me", "--include-review"]);
    // Alone, and next to something that can be cleaned.
    for others in [false, true] {
        if others {
            write(&s.path("other/review-me/x.bin"), 2_000);
        }
        for args in [&analyze[..], &clean] {
            let ran = s.run(args);
            assert_eq!(ran.code, Some(0), "{}", ran.err);
            for text in [
                "To verify",
                "(5 DLL or driver files)",
                "lib2.dll",
                "… 2 more",
                "never removes DLLs",
            ] {
                assert!(ran.out.contains(text), "{args:?} {text}: {}", ran.out);
            }
            assert!(!ran.out.contains("lib3.dll"), "{}", ran.out);
            assert_eq!(ran.out.contains("Nothing to clean"), !others, "{}", ran.out);
        }
    }
    let mut json = analyze.to_vec();
    json.push("--json");
    let value = s.run(&json).json();
    let verify = &value["findings"][0]["toVerify"];
    assert_eq!(verify[0]["count"], 5);
    assert_eq!(value["skippedProtected"], 0);
    let mut json = clean.clone();
    json.push("--json");
    let value = s.run(&json).json();
    assert_eq!(value["toVerify"][0]["count"], 5, "{value}");
    assert_eq!(
        value["toVerify"][0]["examples"].as_array().unwrap().len(),
        3
    );
    assert_eq!(value["plan"]["entries"].as_array().unwrap().len(), 1);
}

#[test]
fn removing_a_dll_says_why_not() {
    let s = Sandbox::new();
    write(&s.path("tool/bin/x.DLL"), 2_000);
    for target in ["../tool", "../tool/bin/x.DLL"] {
        let args = ["remove", target, "--permanent", "--yes", "--force"];
        let ran = s.run(&args);
        assert_eq!(ran.code, Some(1), "{}", ran.out);
        assert!(ran.out.contains("(1 DLL or driver file)"), "{}", ran.out);
        assert!(ran.out.contains("never removes DLLs"), "{}", ran.out);
        assert!(!ran.out.contains("Skipped for safety"), "{}", ran.out);
        let mut json = args.to_vec();
        json.push("--json");
        let value = s.run(&json).json();
        assert_eq!(value["toVerify"][0]["count"], 1);
        let refused = &value["plan"]["refused"][0];
        assert_eq!(refused["reason"]["kind"], "needsVerification");
        assert_eq!(refused["overridable"], false);
    }
    assert!(s.path("tool/bin/x.DLL").exists());
}

/// Only Linux allows such names.
#[cfg(target_os = "linux")]
#[test]
fn json_keeps_names_that_are_not_unicode() {
    use std::os::unix::ffi::OsStrExt;
    let s = Sandbox::new();
    let odd = s.path("odd");
    write(&odd.join(std::ffi::OsStr::from_bytes(b"caf\xe9/x.dll")), 10);
    let args = ["remove", "../odd", "--dry-run", "--json"];
    let value = s.run(&args).json();
    let example = value["toVerify"][0]["examples"][0].as_str().unwrap();
    assert!(example.ends_with("caf\0e9/x.dll"), "{example:?}");
}

#[test]
fn finders_mark_dlls_and_do_not_count_them() {
    let s = Sandbox::new();
    write(&s.path("files/a.dll"), 40_000);
    let only = s.run(&["large", "../files", "--min-size", "1kB"]);
    assert!(only.out.contains("a.dll  [to verify]"), "{}", only.out);
    assert!(!only.out.contains("spacerise remove"), "{}", only.out);

    write(&s.path("files/b.DLL"), 40_000);
    let args = ["duplicates", "../files", "--min-size", "1kB"];
    let ran = s.run(&args);
    assert_eq!(ran.out.matches("[to verify]").count(), 2, "{}", ran.out);
    assert!(
        ran.out.contains("1 group, 0 B could be freed"),
        "{}",
        ran.out
    );
    assert!(!ran.out.contains("keep?"), "{}", ran.out);

    // The DLLs stay, so the copy with another name can go.
    write(&s.path("files/c.bak"), 40_000);
    let mut json = args.to_vec();
    json.push("--json");
    let value = s.run(&json).json();
    assert_eq!(value["removable"], value["groups"][0]["size"], "{value}");
    let files = value["groups"][0]["files"].as_array().unwrap();
    let marked = files.iter().filter(|f| f["toVerify"] == true).count();
    assert_eq!((files.len(), marked), (3, 2));

    let value = s
        .run(&["large", "../files", "--min-size", "1kB", "--json"])
        .json();
    for file in value.as_array().unwrap() {
        let is_dll = !file["path"].as_str().unwrap().ends_with("bak");
        assert_eq!(file["toVerify"], is_dll, "{file}");
    }
}

#[cfg(unix)]
#[test]
fn old_files_leave_dlls_out_of_the_total() {
    let s = Sandbox::new();
    for name in ["files/old.sys", "files/old.bin"] {
        write(&s.path(name), 40_000);
        let touched = Command::new("touch")
            .args(["-t", "202001010000"])
            .arg(s.path(name))
            .status()
            .unwrap();
        assert!(touched.success());
    }
    let ran = s.run(&["old", "../files", "--min-size", "1kB"]);
    assert!(ran.out.contains("1 file ("), "{}", ran.out);
    assert!(
        ran.out.contains(") and 1 to verify not used"),
        "{}",
        ran.out
    );
    assert!(ran.out.contains("old.sys  [to verify]"), "{}", ran.out);
    assert!(!ran.out.contains("old.bin  [to verify]"), "{}", ran.out);
}

#[cfg(unix)]
#[test]
fn names_to_verify_are_escaped() {
    let s = Sandbox::new();
    s.add_review_rule();
    write(&s.path("proj/review-me/evil\n\x1b[2Kx.dll"), 5_000);
    let analyze = [
        "analyze",
        "--root",
        "..",
        "--no-providers",
        "-c",
        "review-me",
    ];
    let remove = ["remove", "../proj", "--dry-run"];
    let large = ["large", "../proj", "--min-size", "1kB"];
    for args in [&analyze[..], &remove, &large] {
        let ran = s.run(args);
        assert!(!ran.out.contains('\x1b'), "{args:?}: {:?}", ran.out);
        assert!(
            ran.out.contains("evil\\n\\u{1b}[2Kx.dll"),
            "{args:?}: {}",
            ran.out
        );
    }
}

fn clean_args<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["clean", "--root", "..", "--no-providers", "--dry-run"];
    args.extend(extra);
    args
}

#[test]
fn recent_and_protected_items_are_counted_when_nothing_is_found() {
    let s = Sandbox::new();
    let modules = s.node_project("one");
    s.node_project("two");
    s.run(&["protect", "add", modules.to_str().unwrap()]);
    let analyze = [
        "analyze",
        "--root",
        "..",
        "--no-providers",
        "-c",
        "node_modules",
    ];
    for args in [&analyze[..], &clean_args(&["-c", "node_modules"])] {
        let ran = s.run(args);
        assert_eq!(ran.code, Some(0), "{}", ran.err);
        assert!(
            ran.out.contains("1 modified recently, 1 protected"),
            "{args:?}: {}",
            ran.out
        );
    }
    let empty = Sandbox::new();
    let ran = empty.run(&analyze);
    assert!(
        ran.out.contains("Nothing to clean was found"),
        "{}",
        ran.out
    );
}

#[test]
fn review_items_alone_suggest_the_option() {
    let s = Sandbox::new();
    s.add_review_rule();
    write(&s.path("proj/review-me/x.bin"), 2_000);
    let ran = s.run(&clean_args(&["-c", "review-me"]));
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert!(ran.out.contains("add --include-review"), "{}", ran.out);
    let ran = s.run(&clean_args(&["-c", "review-me", "--include-review"]));
    assert!(ran.out.contains("Total: 1 item,"), "{}", ran.out);
    assert!(!ran.out.contains("not selected"), "{}", ran.out);
}

#[test]
fn searching_a_missing_folder_is_an_error() {
    let s = Sandbox::new();
    for args in [
        &["old", "../nope"][..],
        &["old", "..", "../nope", "--json"],
        &["large", "../nope"],
        &["duplicates", "../nope"],
        &["analyze", "--root", "../nope", "--no-providers"],
    ] {
        let ran = s.run(args);
        assert_eq!(ran.code, Some(1), "{args:?}: {}", ran.out);
        assert!(
            ran.err.contains("nope does not exist"),
            "{args:?}: {}",
            ran.err
        );
    }
}

#[test]
fn unknown_categories_suggest_close_names() {
    let s = Sandbox::new();
    let ran = s.run(&["clean", "-c", "node_module", "--dry-run"]);
    assert_eq!(ran.code, Some(1));
    assert!(ran.err.contains("did you mean node-modules"), "{}", ran.err);
}

#[test]
fn sizes_with_a_decimal_comma_are_accepted() {
    let s = Sandbox::new();
    write(&s.path("files/x.bin"), 40_000);
    let ran = s.run(&["large", "../files", "--min-size", "1,5kB"]);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert!(ran.out.contains("x.bin"), "{}", ran.out);
}

#[test]
fn errors_show_their_cause_once() {
    let s = Sandbox::new();
    let ran = s.run(&["scan", "../nope"]);
    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.err.matches("os error").count(), 1, "{}", ran.err);
}

#[test]
fn values_that_make_no_sense_are_wrong_arguments() {
    let s = Sandbox::new();
    for (args, message) in [
        (&["large", ".", "--min-size", "big"][..], "big"),
        (&["old", ".", "--min-size", "1,500MB"], "1500MB"),
        (&["duplicates", ".", "--min-size", "big"], "big"),
        (&["large", ".", "--type", "nope"], "disk-image"),
    ] {
        let ran = s.run(args);
        assert_eq!(ran.code, Some(2), "{args:?}: {}", ran.err);
        assert!(ran.err.contains(message), "{args:?}: {}", ran.err);
    }
}

#[test]
fn folders_protected_at_the_same_time_are_all_kept() {
    let s = Sandbox::new();
    let children: Vec<_> = (0..16)
        .map(|i| {
            let mut command = s.command(&["protect", "add", &format!("../keep{i}")]);
            command
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            command.spawn().unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let list = s.run(&["protect", "list", "--json"]).json();
    assert_eq!(list.as_array().unwrap().len(), 16, "{list}");
}

#[test]
fn damaged_settings_do_not_turn_the_history_on() {
    let s = Sandbox::new();
    let snapshots = || {
        let data = fs::read_dir(s.path("data"));
        data.map_or(0, Iterator::count)
    };
    fs::create_dir_all(s.path("config")).unwrap();
    for text in [
        "{ \"keepScanHistory\": false",
        "{ \"keepScanHistory\": false }",
    ] {
        fs::write(s.path("config/settings.json"), text).unwrap();
        assert_eq!(s.run(&["scan", "."]).code, Some(0));
        assert_eq!(snapshots(), 0, "{text}");
    }
    // No settings at all is the default: on.
    fs::remove_file(s.path("config/settings.json")).unwrap();
    assert_eq!(s.run(&["scan", "."]).code, Some(0));
    assert_ne!(snapshots(), 0);
}

/// With a stand-in for `docker` that always fails: the real one is never called.
#[cfg(unix)]
#[test]
fn a_category_that_cannot_be_checked_is_reported() {
    use std::os::unix::fs::PermissionsExt;
    let s = Sandbox::new();
    s.add_review_rule();
    write(&s.path("proj/review-me/x.bin"), 2_000);
    let docker = s.path("bin/docker");
    fs::create_dir_all(s.path("bin")).unwrap();
    fs::write(&docker, "#!/bin/sh\necho 'no daemon' >&2\nexit 1\n").unwrap();
    fs::set_permissions(&docker, fs::Permissions::from_mode(0o755)).unwrap();
    let clean = |extra: &[&str]| {
        let mut args = vec!["clean", "--root", "..", "--dry-run", "-c", "docker"];
        args.extend(extra);
        let path = format!("{}:/usr/bin:/bin", s.path("bin").display());
        Ran::from(s.command(&args).env("PATH", path).output().unwrap())
    };
    let review = ["-c", "review-me"];
    let both = ["-c", "review-me", "--include-review"];
    // Alone, next to something that is not selected, and next to something that is.
    for (extra, code) in [(&[][..], 1), (&review, 1), (&both, 0)] {
        let text = clean(extra);
        assert_eq!(text.code, Some(code), "{extra:?}: {}{}", text.out, text.err);
        assert!(text.out.contains("not responding"), "{}", text.out);
        let mut args = extra.to_vec();
        args.push("--json");
        let json = clean(&args);
        assert_eq!(json.code, Some(code), "{extra:?}: {}", json.err);
        let errors = &json.json()["errors"];
        assert_eq!(errors.as_array().unwrap().len(), 1, "{errors}");
        assert_eq!(errors[0]["ruleId"], "common.docker");
        assert!(errors[0]["error"].as_str().unwrap().contains("docker"));
    }
}

/// A disabled entry that is a link to a file elsewhere, with the switch of GNOME off.
#[cfg(target_os = "linux")]
#[test]
fn an_autostart_entry_is_changed_without_touching_what_it_links_to() {
    use std::os::unix::fs::PermissionsExt;
    let s = Sandbox::new();
    let entry = s.path("xdg/autostart/zz-demo.desktop");
    let shared = s.path("shared.desktop");
    let text = "[Desktop Entry]\nName=Demo\nExec=/zz/demo\nX-GNOME-Autostart-enabled=false\n";
    fs::create_dir_all(entry.parent().unwrap()).unwrap();
    fs::write(&shared, text).unwrap();
    std::os::unix::fs::symlink(&shared, &entry).unwrap();
    // The real `systemctl` is never called.
    fs::create_dir_all(s.path("bin")).unwrap();
    fs::write(s.path("bin/systemctl"), "#!/bin/sh\nexit 1\n").unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(s.path("bin/systemctl"), mode).unwrap();
    for (action, enabled) in [("enable", true), ("disable", false), ("enable", true)] {
        let out = s
            .command(&["startup", action, "autostart:zz-demo.desktop", "--json"])
            .env("PATH", format!("{}:/usr/bin:/bin", s.path("bin").display()))
            .env("XDG_CONFIG_HOME", s.path("xdg"))
            .env("XDG_CONFIG_DIRS", s.path("xdg-system"))
            .output()
            .unwrap();
        let ran = Ran::from(out);
        assert_eq!(ran.code, Some(0), "{action}: {}", ran.err);
        let item = ran.json();
        assert_eq!(item["id"], "autostart:zz-demo.desktop");
        assert_eq!(item["enabled"], enabled, "after {action}: {item}");
    }
    assert_eq!(fs::read_to_string(&shared).unwrap(), text);
    assert!(fs::symlink_metadata(&entry).unwrap().is_file());
    let files = fs::read_dir(entry.parent().unwrap()).unwrap().count();
    assert_eq!(files, 1, "nothing else is left there");
}

/// A stand-in for `systemctl` that remembers what is enabled: the real one is never called.
#[cfg(target_os = "linux")]
#[test]
fn a_disabled_systemd_service_can_be_enabled_again() {
    use std::os::unix::fs::PermissionsExt;
    let s = Sandbox::new();
    let bin = s.path("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(s.path("state"), "enabled").unwrap();
    let state = s.path("state").display().to_string();
    let script = format!(
        r#"#!/bin/sh
shift
case "$1" in
  list-unit-files)
    now=$(cat "{state}")
    case "$*" in *"$now"*) echo "demo-sync.service $now enabled" ;; esac ;;
  enable) echo enabled > "{state}" ;;
  disable) echo disabled > "{state}" ;;
esac
"#
    );
    fs::write(bin.join("systemctl"), script).unwrap();
    fs::set_permissions(bin.join("systemctl"), fs::Permissions::from_mode(0o755)).unwrap();
    let startup = |action: &[&str]| {
        let mut args = vec!["startup"];
        args.extend(action);
        let out = s
            .command(&args)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("XDG_CONFIG_HOME", s.path("xdg"))
            .env("XDG_CONFIG_DIRS", s.path("xdg-system"))
            .output()
            .unwrap();
        Ran::from(out)
    };
    let id = "systemd:demo-sync.service";
    for (action, enabled) in [("disable", false), ("enable", true)] {
        let ran = startup(&[action, id]);
        assert_eq!(ran.code, Some(0), "{action}: {}", ran.err);
        let items = startup(&["list", "--json"]).json();
        assert_eq!(items[0]["id"], id);
        assert_eq!(items[0]["enabled"], enabled, "after {action}");
    }
    let stopped = startup(&["stop", id, "--json"]);
    assert_eq!(stopped.code, Some(0), "{}", stopped.err);
    assert_eq!(
        stopped.json(),
        serde_json::json!({ "id": id, "stopped": true })
    );
}

/// Puts a clean in the log that moved `file` to a trash folder that is not one.
fn log_clean(s: &Sandbox, file: &Path, trashed: serde_json::Value) {
    let record = serde_json::json!({
        "version": 1, "source": "cli", "mode": "trash", "startedAt": 5, "durationMs": 1,
        "freedBytes": 3, "cleaned": 1, "skipped": 0, "failed": 0,
        "results": [{
            "label": file, "path": file, "size": 3, "ruleId": "user",
            "outcome": {"status": "trashed"}, "trashed": trashed,
        }],
    });
    fs::create_dir_all(s.path("data")).unwrap();
    fs::write(s.path("data/clean-log.jsonl"), format!("{record}\n")).unwrap();
}

#[test]
fn undo_explains_what_cannot_be_undone() {
    let s = Sandbox::new();
    let nothing = s.run(&["undo", "--yes"]);
    assert_eq!(nothing.code, Some(1));
    assert!(nothing.err.contains("no cleans yet"), "{}", nothing.err);

    write(&s.path("work/a.bin"), 10);
    let removed = s.run(&["remove", "a.bin", "--permanent", "--yes", "--json"]);
    assert_eq!(removed.code, Some(0), "{}", removed.err);
    // Nothing to offer an undo for, but the log still names the clean.
    assert_eq!(removed.json()["report"]["id"], serde_json::Value::Null);
    let history = s.run(&["history", "--json"]).json();
    let id = history[0]["id"].as_str().unwrap().to_string();
    assert_eq!((id.len(), &history[0]["restorable"]), (16, &0.into()));
    assert!(s.run(&["history"]).out.contains(&id));
    for args in [vec!["undo", "--yes"], vec!["undo", &id[..6], "--yes"]] {
        let undo = s.run(&args);
        assert_eq!(undo.code, Some(1));
        assert!(undo.err.contains("deleted permanently"), "{}", undo.err);
    }
    let unknown = s.run(&["undo", "zzzz", "--yes"]);
    assert!(unknown.err.contains("no clean with id"), "{}", unknown.err);
}

#[test]
fn a_forged_log_moves_nothing() {
    let s = Sandbox::new();
    write(&s.path("private/diary.txt"), 3);
    let trashed = serde_json::json!({
        "location": s.path("private/diary.txt"), "folder": s.path("work"),
        "identity": {"kind": "file", "mtime": null, "len": 3, "inode": 1},
    });
    log_clean(&s, &s.path("work/diary.txt"), trashed);
    let undo = s.run(&["undo", "--yes", "--json"]);
    assert_eq!(undo.code, Some(1));
    let purge = s.run(&["purge", "--yes", "--json"]);
    assert_eq!(purge.code, Some(1));
    assert!(s.path("private/diary.txt").exists());
    assert!(!s.path("work/diary.txt").exists());
}

#[test]
fn inspect_reports_files_that_are_not_libraries() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("fake.dll");
    fs::write(&file, b"MZ but nothing else").unwrap();
    let out = spacerise(&["inspect", file.to_str().unwrap(), "--json"]);
    assert!(out.status.success());
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["signed"], "unknown");
    assert_eq!(value["hint"], "unknown");
    assert!(value["architecture"].is_null());
    assert_eq!(value["usedBy"], serde_json::json!([]));

    let out = spacerise(&["inspect", file.to_str().unwrap()]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("never removes DLLs"), "{text}");

    let missing = dir.path().join("missing.dll");
    let out = spacerise(&["inspect", missing.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
}

#[cfg(unix)]
#[test]
fn empty_lists_old_empty_folders() {
    // Nothing is offered inside a hidden folder, as the usual name (`.tmp...`) is.
    let dir = tempfile::Builder::new().prefix("empty").tempdir().unwrap();
    let root = dir.path();
    let old = root.join("stuff/old");
    fs::create_dir_all(&old).unwrap();
    fs::create_dir_all(root.join("stuff/new")).unwrap();
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    fs::File::open(&old)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    let out = spacerise(&["empty", root.to_str().unwrap(), "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["folders"].as_array().unwrap().len(), 1, "{value}");
    assert_eq!(value["folders"][0]["path"], old.to_str().unwrap());
    assert_eq!(value["folders"][0]["folders"], 0);
    assert_eq!(value["folders"][0]["modified"], 1_700_000_000);
    assert_eq!(value["truncated"], false);

    let out = spacerise(&["empty", root.to_str().unwrap()]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("1 empty folder."), "{text}");
    assert!(old.exists());
}

#[test]
fn screenshots_lists_only_old_ones() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("Screenshot old.png");
    write(&old, 5_000);
    write(&dir.path().join("Screenshot new.png"), 5_000);
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    let file = fs::File::options().write(true).open(&old).unwrap();
    file.set_modified(long_ago).unwrap();
    let out = spacerise(&["screenshots", dir.path().to_str().unwrap(), "--json"]);
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value.as_array().unwrap().len(), 1, "{value}");
    assert!(
        value[0]["path"]
            .as_str()
            .unwrap()
            .ends_with("Screenshot old.png")
    );
    let out = spacerise(&[
        "screenshots",
        dir.path().to_str().unwrap(),
        "--days",
        "9000",
    ]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("No screenshots older than"), "{text}");
}

/// Uninstalling, always as a dry run or refused: these tests never reach the real trash.
#[cfg(target_os = "macos")]
mod uninstall {
    use super::*;

    fn app(home: &Path, name: &str, id: &str) -> PathBuf {
        let app = home.join("Applications").join(name);
        write(&app.join("Contents/MacOS/main"), 10_000);
        let info = format!(
            "<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key>\
             <string>{id}</string></dict></plist>"
        );
        fs::write(app.join("Contents/Info.plist"), info).unwrap();
        app
    }

    fn run(home: &Path, args: &[&str]) -> (bool, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_spacerise"))
            .args(args)
            .env("HOME", home)
            .env("SPACERISE_DATA_DIR", home.join("data"))
            .env("SPACERISE_CONFIG_DIR", home.join("config"))
            .output()
            .expect("binary runs");
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (out.status.success(), text(out.stdout), text(out.stderr))
    }

    #[test]
    fn the_preview_lists_the_app_and_its_data() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let editor = app(&home, "Zz Fake Editor.app", "zz.fake.Editor");
        let cache = home.join("Library/Caches/zz.fake.Editor");
        write(&cache.join("file"), 5_000);

        let (ok, out, err) = run(&home, &["uninstall", "zz fake editor", "--dry-run"]);
        assert!(ok, "{err}");
        assert!(out.contains("Library/Caches/zz.fake.Editor"), "{out}");
        assert!(out.contains("Dry run: nothing was changed."), "{out}");

        let args = [
            "uninstall",
            "zz.fake.Editor",
            "--keep-data",
            "--dry-run",
            "--json",
        ];
        let (ok, out, _) = run(&home, &args);
        let value: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(ok);
        assert_eq!(value["plan"]["entries"].as_array().unwrap().len(), 1);
        assert_eq!(value["plan"]["trashOnly"], true);

        // Without a terminal nobody can confirm.
        let (ok, _, err) = run(&home, &["uninstall", "zz.fake.Editor"]);
        assert!(!ok && err.contains("--yes"), "{err}");
        assert!(editor.exists() && cache.exists());
    }

    #[test]
    fn refusals_and_ambiguous_names_change_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let first = app(&home, "Zz Fake Twin.app", "zz.fake.One");
        let second = app(&home, "Folder/Zz Fake Twin.app", "zz.fake.Two");
        let library = app(&home, "Zz Fake Dll.app", "zz.fake.Dll");
        write(&library.join("Contents/x.dll"), 10);

        let (ok, _, err) = run(&home, &["uninstall", "Zz Fake Twin", "--yes"]);
        assert!(
            !ok && err.contains("zz.fake.One") && err.contains("zz.fake.Two"),
            "{err}"
        );
        let (ok, _, err) = run(&home, &["uninstall", "Zz Fake", "--yes"]);
        assert!(!ok && err.contains("Did you mean"), "{err}");
        let (ok, out, _) = run(&home, &["uninstall", "zz.fake.Dll", "--yes"]);
        assert!(!ok && out.contains("Nothing to clean."), "{out}");
        assert!(first.exists() && second.exists() && library.join("Contents/x.dll").exists());
    }
}
