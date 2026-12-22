//! What the bundled rules find on fake computers. The rules of every system are tried on
//! every system: only the folders differ.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use spacerise_core::analyze::{Analysis, AnalyzeOptions, analyze, now_secs};
use spacerise_core::rules::{BUNDLED, PathVars, Risk, Rule, parse_rules};
use spacerise_core::safety::SafetyGuard;
use spacerise_core::scan::CancelToken;

struct Computer {
    _dir: tempfile::TempDir,
    home: PathBuf,
    vars: PathVars,
    rules: Vec<Rule>,
}

impl Computer {
    fn new(os: &str) -> Computer {
        let dir = tempfile::tempdir().unwrap();
        let home = if cfg!(unix) {
            dir.path().canonicalize().unwrap()
        } else {
            dir.path().to_path_buf()
        };
        let folders: &[(&str, &str)] = match os {
            "macos" => &[
                ("library", "Library"),
                ("cache", "Library/Caches"),
                ("config", "Library/Application Support"),
                ("data", "Library/Application Support"),
                ("data_local", "Library/Application Support"),
            ],
            "windows" => &[
                ("cache", "AppData/Local"),
                ("localappdata", "AppData/Local"),
                ("data_local", "AppData/Local"),
                ("config", "AppData/Roaming"),
                ("data", "AppData/Roaming"),
                ("appdata", "AppData/Roaming"),
            ],
            _ => &[
                ("cache", ".cache"),
                ("config", ".config"),
                ("data", ".local/share"),
                ("data_local", ".local/share"),
                ("state", ".local/state"),
            ],
        };
        let mut vars = PathVars::default();
        vars.set("home", &home);
        vars.set("downloads", &home.join("Downloads"));
        for (name, folder) in folders {
            vars.set(name, &home.join(folder));
        }
        let file = format!("{os}.toml");
        let rules = BUNDLED
            .iter()
            .filter(|(name, _)| *name == "common.toml" || *name == file)
            .flat_map(|(name, text)| parse_rules(name, text).unwrap())
            .collect();
        Computer {
            _dir: dir,
            home,
            vars,
            rules,
        }
    }

    fn file(&self, path: &str) {
        let path = self.home.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![b'x'; 5_000]).unwrap();
    }

    fn analyze(&self, guard: Option<SafetyGuard>) -> Analysis {
        let options = AnalyzeOptions {
            vars: self.vars.clone(),
            project_roots: vec![self.home.clone()],
            now: now_secs() + 400 * 86_400,
            providers: false,
            guard: guard.map(Arc::new),
        };
        analyze(&self.rules, &options, &CancelToken::new(), |_| {}).unwrap()
    }

    /// `(rule, path below home, risk)` of everything offered.
    fn offered(&self) -> Vec<(String, String, Risk)> {
        self.analyze(None)
            .items()
            .map(|i| {
                let path = i.path().unwrap().strip_prefix(&self.home).unwrap();
                let path = path.to_string_lossy().replace('\\', "/");
                (i.rule_id.clone(), path, i.risk)
            })
            .collect()
    }
}

/// Whether one path is the other, or inside it.
fn covers(outer: &str, inner: &str) -> bool {
    Path::new(inner).starts_with(outer)
}

/// Data of a browser profile that nobody may ever offer.
const PROFILE_DATA: &[&str] = &[
    "Bookmarks",
    "Cookies",
    "Network/Cookies",
    "Extensions/abc/manifest.json",
    "Favicons",
    "History",
    "IndexedDB/https_a_0/x",
    "Local Extension Settings/a/x",
    "Local Storage/leveldb/x",
    "Login Data",
    "Preferences",
    "Service Worker/CacheStorage/a/x",
    "Session Storage/x",
    "Sessions/Tabs_1",
    "Sync Data/x",
    "Web Data",
    "blob_storage/x",
    "databases/x",
];

const FIREFOX_DATA: &[&str] = &[
    "bookmarkbackups/x",
    "cookies.sqlite",
    "extensions/x.xpi",
    "key4.db",
    "logins.json",
    "places.sqlite",
    "sessionstore-backups/recovery.jsonlz4",
    "storage/default/https+++a/cache/x",
    "webappsstore.sqlite",
];

#[test]
fn browser_caches_are_offered_and_profiles_never() {
    let chromium: &[(&str, &[&str])] = &[
        (
            "macos",
            &[
                "Library/Application Support/Google/Chrome",
                "Library/Application Support/Microsoft Edge",
                "Library/Application Support/BraveSoftware/Brave-Browser",
                "Library/Application Support/com.operasoftware.Opera",
                "Library/Application Support/Vivaldi",
                "Library/Application Support/Arc/User Data",
            ],
        ),
        (
            "linux",
            &[
                ".config/google-chrome",
                ".config/chromium",
                ".config/microsoft-edge",
                ".config/BraveSoftware/Brave-Browser",
                ".config/opera",
                ".config/vivaldi",
            ],
        ),
        (
            "windows",
            &[
                "AppData/Local/Google/Chrome/User Data",
                "AppData/Local/Microsoft/Edge/User Data",
                "AppData/Local/BraveSoftware/Brave-Browser/User Data",
                "AppData/Local/Vivaldi/User Data",
                "AppData/Local/Opera Software/Opera Stable",
                "AppData/Roaming/Opera Software/Opera Stable",
            ],
        ),
    ];
    let firefox = [
        (
            "macos",
            "Library/Application Support/Firefox",
            "Library/Caches/Firefox",
        ),
        ("linux", ".mozilla/firefox", ".cache/mozilla/firefox"),
        (
            "windows",
            "AppData/Roaming/Mozilla/Firefox",
            "AppData/Local/Mozilla/Firefox",
        ),
    ];
    for (os, browsers) in chromium {
        let pc = Computer::new(os);
        let mut data: Vec<String> = Vec::new();
        let mut caches: Vec<String> = Vec::new();
        for browser in *browsers {
            data.push(format!("{browser}/Local State"));
            for profile in ["Default", "Profile 1", "Guest Profile"] {
                data.extend(
                    PROFILE_DATA
                        .iter()
                        .map(|d| format!("{browser}/{profile}/{d}")),
                );
                if profile == "Guest Profile" {
                    continue;
                }
                match *os {
                    "macos" => caches.push(format!(
                        "{}/{profile}/Cache/f",
                        browser.replace("Application Support", "Caches")
                    )),
                    "linux" => caches.push(format!(
                        "{}/{profile}/Cache/f",
                        browser.replace(".config", ".cache")
                    )),
                    _ if browser.contains("Opera") => {}
                    _ => caches.push(format!("{browser}/{profile}/Cache/f")),
                }
            }
        }
        if *os == "windows" {
            caches.push("AppData/Local/Opera Software/Opera Stable/Default/Cache/f".into());
        }
        let (_, profiles, cached) = firefox.iter().find(|(o, ..)| o == os).unwrap();
        data.extend(
            FIREFOX_DATA
                .iter()
                .map(|d| format!("{profiles}/Profiles/ab12.default-release/{d}")),
        );
        caches.push(format!("{cached}/Profiles/ab12.default-release/cache2/f"));
        for file in data.iter().chain(&caches) {
            pc.file(file);
        }

        let offered = pc.offered();
        for (rule, path, _) in &offered {
            for file in &data {
                assert!(
                    !covers(path, file),
                    "{os}: {rule} offers {path} with {file}"
                );
            }
        }
        for file in &caches {
            assert!(
                offered
                    .iter()
                    .any(|(rule, path, risk)| rule == &format!("{os}.browser-caches")
                        && *risk == Risk::Safe
                        && covers(path, file)),
                "{os}: {file} is not offered"
            );
        }
    }
}

#[test]
fn app_caches_are_offered_without_the_data_next_to_them() {
    for (os, config, cache) in [
        ("macos", "Library/Application Support", "Library/Caches"),
        ("linux", ".config", ".cache"),
        ("windows", "AppData/Roaming", "AppData/Local"),
    ] {
        let pc = Computer::new(os);
        let mut kept: Vec<String> = Vec::new();
        let mut wanted: Vec<(&str, String)> = Vec::new();
        for (rule, app) in [
            ("common.slack-cache", "Slack"),
            ("common.discord-cache", "discord"),
            ("common.teams-cache", "Microsoft/Teams"),
            ("common.vscode-cache", "Code"),
            ("common.cursor-cache", "Cursor"),
        ] {
            wanted.push((rule, format!("{config}/{app}/Cache/f")));
            wanted.push((rule, format!("{config}/{app}/Code Cache/js/f")));
            for data in [
                "Cookies",
                "Local Storage/x",
                "Service Worker/CacheStorage/x",
                "storage/x",
            ] {
                kept.push(format!("{config}/{app}/{data}"));
            }
        }
        for app in ["Code", "Cursor"] {
            for data in [
                "Backups/1/x",
                "User/settings.json",
                "User/History/a/b",
                "Workspaces/x",
            ] {
                kept.push(format!("{config}/{app}/{data}"));
            }
        }
        for ide in ["JetBrains/IntelliJIdea2025.3", "Google/AndroidStudio2025.1"] {
            wanted.push((
                "common.jetbrains-logs",
                format!("{cache}/{ide}/log/idea.log"),
            ));
        }
        // Local history keeps its contents in `caches`: without them it starts again, empty.
        for ide in [
            "JetBrains/IntelliJIdea2025.3",
            "Google/AndroidStudio2025.1",
            "IntelliJIdea2019.3",
            "IdeaIC2019.3",
            "PyCharmCE2019.3",
            "AndroidStudio3.6",
        ] {
            for data in ["LocalHistory/changes.storageData", "caches/f", "index/f"] {
                kept.push(format!("{cache}/{ide}/{data}"));
            }
        }
        let spotify = if os == "macos" {
            "com.spotify.client"
        } else {
            "spotify"
        };
        // `Spotify` on Windows; the exact case matters where the disk of the test cares.
        let spotify = if os == "windows" { "Spotify" } else { spotify };
        kept.push(format!("{cache}/{spotify}/Storage/song"));
        wanted.push(("spotify", format!("{cache}/{spotify}/Data/f")));
        kept.extend(
            [
                ".cache/huggingface/token",
                ".cache/huggingface/stored_tokens",
                ".ollama/id_ed25519",
                ".lmstudio/conversations/x",
                ".android/avd/Pixel.avd/userdata-qemu.img",
                ".android/avd/Pixel.ini",
                ".gradle/gradle.properties",
            ]
            .map(String::from),
        );
        for (rule, file) in [
            (
                "common.huggingface-models",
                ".cache/huggingface/hub/models--a--b/blobs/x",
            ),
            ("common.ollama-models", ".ollama/models/blobs/x"),
            ("common.lmstudio-models", ".lmstudio/models/pub/m/x.gguf"),
            (
                "common.lmstudio-models",
                ".cache/lm-studio/models/pub/m/x.gguf",
            ),
            ("common.torch-hub", ".cache/torch/hub/checkpoints/x.pth"),
            (
                "common.android-emulator-snapshots",
                ".android/avd/Pixel.avd/snapshots/q/ram.bin",
            ),
            (
                "common.gradle-daemon-logs",
                ".gradle/daemon/8.1/daemon-1.out.log",
            ),
        ] {
            wanted.push((rule, file.into()));
        }
        if os == "linux" {
            let shaders = ".local/share/Steam/steamapps/shadercache/70/fozmediav1/f";
            wanted.push(("linux.steam-shader-cache", shaders.into()));
        }
        for file in kept.iter().chain(wanted.iter().map(|(_, f)| f)) {
            pc.file(file);
        }
        let offered = pc.offered();
        for (rule, path, _) in &offered {
            for file in &kept {
                assert!(
                    !covers(path, file),
                    "{os}: {rule} offers {path} with {file}"
                );
            }
        }
        for (rule, file) in &wanted {
            assert!(
                offered
                    .iter()
                    .any(|(id, path, _)| id.contains(rule) && covers(path, file)),
                "{os}: {file} is not offered by {rule}"
            );
        }
        // Whatever is not recreated by itself is never pre-selected.
        for (rule, path, risk) in &offered {
            let models = [
                "huggingface",
                "ollama",
                "lmstudio",
                "torch",
                "snapshots",
                "steam",
                "spotify",
            ];
            if models.iter().any(|m| rule.contains(m)) {
                assert_eq!(*risk, Risk::Review, "{rule} {path}");
            }
        }
    }
}

#[test]
fn device_backups_are_never_offered() {
    // A backup of a lost phone may be the only copy of its photos.
    for (os, folder) in [
        ("macos", "Library/Application Support/MobileSync"),
        ("windows", "Apple/MobileSync"),
        ("windows", "AppData/Roaming/Apple Computer/MobileSync"),
    ] {
        let pc = Computer::new(os);
        pc.file(&format!("{folder}/Backup/00008030-A/Manifest.db"));
        assert!(pc.offered().is_empty(), "{os} {folder}");
    }
}
