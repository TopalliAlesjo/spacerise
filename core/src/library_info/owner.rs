//! Who a file belongs to, judged from its path. Names are compared the way Windows writes
//! them, on every system, because Windows folders are also found on other disks and in Wine.

use std::path::{Path, PathBuf};

use super::Hint;

/// What a path says about the owner of a file.
#[derive(Debug, PartialEq, Eq)]
pub struct Owner {
    /// App, tool or project.
    pub app: Option<String>,
    /// Kind of place.
    pub hint: Hint,
    /// Folder of the installed app, when known.
    pub root: Option<PathBuf>,
}

/// Folders of `C:\Windows` that hold its libraries. A folder merely named `Windows` may be
/// anything.
const WINDOWS_FOLDERS: &[&str] = &[
    "system32",
    "syswow64",
    "sysarm32",
    "winsxs",
    "assembly",
    "microsoft.net",
    "systemapps",
    "immersivecontrolpanel",
    "servicing",
    "softwaredistribution",
    "installer",
];

/// Package managers and other developer tools with a folder of their own in app data.
const TOOLS: &[&str] = &[
    "npm",
    "npm-cache",
    "nuget",
    "pnpm",
    "yarn",
    "pip",
    "uv",
    "pypoetry",
    "node-gyp",
    "electron",
    "go-build",
    "deno",
    "ms-playwright",
];

/// Folders of developer tools in the home folder.
const TOOL_FOLDERS: &[(&str, &str)] = &[
    (".cargo", "Cargo"),
    (".rustup", "Rust"),
    (".gradle", "Gradle"),
    (".m2", "Maven"),
    (".dotnet", ".NET"),
    (".npm", "npm"),
    (".conan", "Conan"),
    (".conan2", "Conan"),
];

/// Reads the owner from the path, and from the project folder around it as a last resort.
pub fn owner(path: &Path) -> Owner {
    let mut owner = from_path(path);
    let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
    if cfg!(windows) && windows.is_some_and(|w| w.is_absolute() && path.starts_with(w)) {
        return system();
    }
    if owner.hint == Hint::Unknown
        && owner.app.is_none()
        && let Some(repo) = path
            .ancestors()
            .skip(1)
            .find(|d| std::fs::symlink_metadata(d.join(".git")).is_ok())
    {
        owner.app = repo.file_name().map(|n| n.to_string_lossy().into_owned());
        owner.hint = Hint::Development;
    }
    owner
}

fn system() -> Owner {
    Owner {
        app: Some("Windows".into()),
        hint: Hint::System,
        root: None,
    }
}

/// The outermost folder that means something decides: `node_modules` inside an installed app
/// belongs to the app, and an app inside `node_modules` to the project.
fn from_path(path: &Path) -> Owner {
    let folder = path.parent().unwrap_or(path);
    let parts: Vec<_> = folder.components().collect();
    let names: Vec<String> = parts
        .iter()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let low = |i: usize| lower.get(i).map_or("", String::as_str);
    let name = |i: usize| names.get(i).cloned();
    // Names start after the root and, on Windows, the drive.
    let first = parts
        .iter()
        .position(|c| matches!(c, std::path::Component::Normal(_)))
        .unwrap_or(parts.len());
    let app = |i: usize, name: Option<String>| Owner {
        hint: if name.is_some() {
            Hint::InstalledApp
        } else {
            Hint::Unknown
        },
        // A file directly in a folder of extensions or apps has no folder of its own there.
        root: name
            .as_ref()
            .and_then(|_| parts.get(..=i))
            .map(|folders| folders.iter().collect()),
        app: name,
    };
    let development = |name: Option<String>| Owner {
        app: name,
        hint: Hint::Development,
        root: None,
    };
    // The project around a dependency or build folder.
    let project = |i: usize| (i > first).then(|| names[i - 1].clone());

    for i in first..names.len() {
        let next = low(i + 1);
        match low(i) {
            "windows" if WINDOWS_FOLDERS.contains(&next) => {
                if i > 0 && low(i - 1) == "drive_c" {
                    return app(i, Some("Wine".into()));
                }
                return system();
            }
            "program files" | "program files (x86)" | "program files (arm)" => {
                return match next {
                    "windowsapps" => app(i + 2, name(i + 2).map(|n| package_name(&n))),
                    "common files" => app(i + 2, name(i + 2)),
                    "steam" if low(i + 2) == "steamapps" && low(i + 3) == "common" => {
                        app(i + 4, name(i + 4))
                    }
                    // The shared runtime of many programs, not an app of its own.
                    "dotnet" => app(i + 1, Some(".NET".into())),
                    _ => app(i + 1, name(i + 1)),
                };
            }
            "programdata" if i == first => {
                return Owner {
                    app: name(i + 1).filter(|_| next != "package cache"),
                    hint: Hint::Unknown,
                    root: None,
                };
            }
            "appdata" if matches!(next, "local" | "roaming" | "locallow") => {
                return in_app_data(&names, &lower, i + 2, &app);
            }
            "steamapps" if next == "common" => return app(i + 2, name(i + 2)),
            ".vscode" | ".vscode-insiders" if next == "extensions" => {
                return app(i + 2, Some("Visual Studio Code".into()));
            }
            ".cursor" if next == "extensions" => return app(i + 2, Some("Cursor".into())),
            ".nuget" if next == "packages" => return development(name(i + 2)),
            "node_modules" | ".venv" | "venv" | ".tox" => return development(project(i)),
            "site-packages" => return development(name(i + 1)),
            // Build output: `target/debug`, `target/x86_64-pc-windows-msvc/release`, `bin/Debug`.
            "target" if [next, low(i + 2)].iter().any(|n| is_build_kind(n)) => {
                return development(project(i));
            }
            "bin" | "obj" if is_build_kind(next) => return development(project(i)),
            "cellar" | "caskroom" => return app(i + 1, name(i + 1)),
            "usr" if i == first => {
                // `/usr/lib/<app>`, `/usr/local/share/<app>`
                let mut at = i + 2 + usize::from(next == "local");
                // `/usr/lib/x86_64-linux-gnu/<app>`
                at += usize::from(low(at).contains("-linux-gnu"));
                return app(at, name(at));
            }
            "opt" if i == first && next != "homebrew" => return app(i + 1, name(i + 1)),
            "snap" if i == first => return app(i + 1, name(i + 1)),
            part => {
                if let Some((_, tool)) = TOOL_FOLDERS.iter().find(|(f, _)| *f == part) {
                    return development(Some((*tool).to_string()));
                }
                for bundle in [".app", ".framework"] {
                    if let Some(stem) = part.strip_suffix(bundle).filter(|s| !s.is_empty()) {
                        let shown = names[i].get(..stem.len()).unwrap_or(stem);
                        return app(i, Some(shown.to_string()));
                    }
                }
            }
        }
    }
    Owner {
        app: None,
        hint: Hint::Unknown,
        root: None,
    }
}

fn is_build_kind(name: &str) -> bool {
    matches!(name, "debug" | "release")
}

/// `Microsoft.WindowsStore_22.1_x64__8wekyb3d8bbwe` → `Microsoft.WindowsStore`.
fn package_name(folder: &str) -> String {
    folder.split('_').next().unwrap_or(folder).to_string()
}

/// `AppData\Local\...`, from the folder at `at`. Data can outlive its app, so a name alone
/// does not mean the app is still installed; a program folder does.
fn in_app_data(
    names: &[String],
    lower: &[String],
    at: usize,
    app: &dyn Fn(usize, Option<String>) -> Owner,
) -> Owner {
    let low = |i: usize| lower.get(i).map_or("", String::as_str);
    let name = |i: usize| names.get(i).cloned();
    let unknown = |app: Option<String>| Owner {
        app,
        hint: Hint::Unknown,
        root: None,
    };
    match low(at) {
        "programs" => app(at + 1, name(at + 1)),
        "temp" => unknown(None),
        "packages" => unknown(name(at + 1).map(|n| package_name(&n))),
        tool if TOOLS.contains(&tool) => Owner {
            app: name(at),
            hint: Hint::Development,
            root: None,
        },
        // Slack, Discord and others install themselves as `<app>\app-<version>`.
        _ if low(at + 1)
            .strip_prefix("app-")
            .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())) =>
        {
            app(at, name(at))
        }
        _ => unknown(name(at)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows paths written with `/`, so that they split the same way on every system.
    fn check(path: &str, app: Option<&str>, hint: Hint) {
        let owner = from_path(Path::new(path));
        assert_eq!((owner.app.as_deref(), owner.hint), (app, hint), "{path}");
    }

    #[test]
    fn windows_and_installed_programs() {
        use Hint::{InstalledApp, System, Unknown};
        check("/c/Windows/System32/user32.dll", Some("Windows"), System);
        check("/c/WINDOWS/WinSxS/a/b.dll", Some("Windows"), System);
        check("/c/Projects/windows/x.dll", None, Unknown);
        check("/c/Program Files/7-Zip/7z.dll", Some("7-Zip"), InstalledApp);
        check(
            "/c/Program Files (x86)/Foo/bin/x.dll",
            Some("Foo"),
            InstalledApp,
        );
        check("/c/Program Files/x.dll", None, Unknown);
        check(
            "/c/Program Files/Common Files/Adobe/x.dll",
            Some("Adobe"),
            InstalledApp,
        );
        check(
            "/c/Program Files/WindowsApps/Vendor.App_1.0_x64__abc/x.dll",
            Some("Vendor.App"),
            InstalledApp,
        );
        check(
            "/c/Program Files (x86)/Steam/steamapps/common/Game/x.dll",
            Some("Game"),
            InstalledApp,
        );
        check(
            "/d/Steam/steamapps/common/My Game/x.dll",
            Some("My Game"),
            InstalledApp,
        );
        let owner = from_path(Path::new("/c/Program Files/Foo/bin/x.dll"));
        assert_eq!(owner.root, Some(PathBuf::from("/c/Program Files/Foo")));
    }

    #[test]
    fn app_data_names_the_app_without_calling_it_installed() {
        use Hint::{Development, InstalledApp, Unknown};
        let at = |rest: &str| format!("/c/Users/me/AppData/{rest}/x.dll");
        check(&at("Local/Programs/Editor"), Some("Editor"), InstalledApp);
        check(&at("Local/slack/app-4.1.0"), Some("slack"), InstalledApp);
        check(&at("Local/Old Game/data"), Some("Old Game"), Unknown);
        check(&at("Local/Temp/abc"), None, Unknown);
        check(
            &at("Local/Packages/Vendor.App_abc/LocalCache"),
            Some("Vendor.App"),
            Unknown,
        );
        check(
            &at("Roaming/npm/node_modules/esbuild"),
            Some("npm"),
            Development,
        );
    }

    #[test]
    fn a_file_directly_in_an_extensions_folder() {
        for (folder, app) in [
            (".vscode", "Visual Studio Code"),
            (".vscode-insiders", "Visual Studio Code"),
            (".cursor", "Cursor"),
        ] {
            let path = format!("/h/me/{folder}/extensions/x.dll");
            check(&path, Some(app), Hint::InstalledApp);
            assert_eq!(from_path(Path::new(&path)).root, None);
            let path = format!("/h/me/{folder}/extensions/a.b-1/bin/x.dll");
            let root = format!("/h/me/{folder}/extensions/a.b-1");
            check(&path, Some(app), Hint::InstalledApp);
            assert_eq!(from_path(Path::new(&path)).root, Some(PathBuf::from(root)));
        }
    }

    #[test]
    fn projects_and_tools() {
        use Hint::{Development, InstalledApp};
        check(
            "/w/shop/node_modules/sharp/lib/x.dll",
            Some("shop"),
            Development,
        );
        check("/w/tool/target/debug/deps/x.dll", Some("tool"), Development);
        check(
            "/w/tool/target/x86_64-pc-windows-msvc/release/x.dll",
            Some("tool"),
            Development,
        );
        check("/w/Api/bin/Debug/net9.0/x.dll", Some("Api"), Development);
        check(
            "/w/ml/.venv/Lib/site-packages/numpy/x.dll",
            Some("ml"),
            Development,
        );
        check(
            "/h/me/.nuget/packages/serilog/4.0/x.dll",
            Some("serilog"),
            Development,
        );
        check(
            "/h/me/.rustup/toolchains/a/x.dll",
            Some("Rust"),
            Development,
        );
        // The outermost folder wins.
        check(
            "/c/Program Files/Chat/resources/node_modules/a/x.dll",
            Some("Chat"),
            InstalledApp,
        );
        check(
            "/w/shop/node_modules/electron/dist/Electron.app/x.dll",
            Some("shop"),
            Development,
        );
    }

    #[test]
    fn macos_linux_and_wine() {
        use Hint::{InstalledApp, Unknown};
        check(
            "/Applications/Unity Hub.app/Contents/a/x.dll",
            Some("Unity Hub"),
            InstalledApp,
        );
        check(
            "/Library/Frameworks/Mono.framework/a/x.dll",
            Some("Mono"),
            InstalledApp,
        );
        check("/usr/lib/mono/4.5/x.dll", Some("mono"), InstalledApp);
        check(
            "/usr/local/share/dotnet/x.dll",
            Some("dotnet"),
            InstalledApp,
        );
        check("/opt/jellyfin/x.dll", Some("jellyfin"), InstalledApp);
        check(
            "/opt/homebrew/Cellar/dotnet/9/x.dll",
            Some("dotnet"),
            InstalledApp,
        );
        check(
            "/h/me/.wine/drive_c/windows/system32/x.dll",
            Some("Wine"),
            InstalledApp,
        );
        check("/h/me/Downloads/x.dll", None, Unknown);
        check("/x.dll", None, Unknown);
    }

    #[test]
    fn a_git_repository_is_a_project() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("game-mod");
        std::fs::create_dir_all(project.join(".git")).unwrap();
        std::fs::create_dir_all(project.join("libs")).unwrap();
        let owner = owner(&project.join("libs/x.dll"));
        assert_eq!(owner.app.as_deref(), Some("game-mod"));
        assert_eq!(owner.hint, Hint::Development);
    }
}
