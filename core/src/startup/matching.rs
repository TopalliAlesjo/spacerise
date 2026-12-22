//! Which running processes belong to a startup item.
//!
//! "Stop now" ends processes, so a match has to be certain: the same executable file (full
//! path, not just its name) and, when that file runs many different programs (python, node,
//! powershell, flatpak, ...), the same arguments too. Anything less is reported as uncertain
//! and never stopped.

use std::path::{Path, PathBuf};

/// Programs that run other programs: the executable alone says nothing about what runs.
/// Compared without `.exe` and version numbers (`python3.12` is `python`).
const HOSTS: &[&str] = &[
    "sh",
    "bash",
    "dash",
    "zsh",
    "ksh",
    "fish",
    "csh",
    "tcsh",
    "python",
    "pythonw",
    "py",
    "pyw",
    "pypy",
    "uv",
    "uvx",
    "node",
    "nodejs",
    "npm",
    "npx",
    "deno",
    "bun",
    "ruby",
    "perl",
    "php",
    "lua",
    "luajit",
    "tclsh",
    "wish",
    "gjs",
    "guile",
    "rscript",
    "julia",
    "java",
    "javaw",
    "dotnet",
    "mono",
    "wine",
    "electron",
    "powershell",
    "pwsh",
    "cmd",
    "wscript",
    "cscript",
    "mshta",
    "rundll",
    "regsvr",
    "msiexec",
    "conhost",
    "wsl",
    "osascript",
    "open",
    "env",
    "sudo",
    "nohup",
    "flatpak",
    "snap",
    "bwrap",
    "busybox",
    "toybox",
    "coreutils",
];

/// What a startup item runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Launch {
    /// The program as written (or found on `PATH`).
    program: PathBuf,
    /// The same with symlinks resolved, which is how systems report running programs.
    real: PathBuf,
    args: Vec<String>,
}

/// A running process of the current user.
#[derive(Debug, Clone, Default)]
pub(crate) struct Running {
    pub pid: u32,
    pub memory: u64,
    pub exe: Option<PathBuf>,
    /// Executable name, lowercase and without `.exe`.
    pub name: String,
    /// The whole command line, program included.
    pub command: Vec<String>,
}

/// File name, lowercase and without `.exe`.
pub(crate) fn plain_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

fn is_host(path: &Path) -> bool {
    let name = plain_name(path);
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '_'));
    HOSTS.contains(&name)
}

fn same_file(a: &Path, b: &Path) -> bool {
    // No canonicalize for programs that cannot match: this runs for every process.
    a == b
        || (plain_name(a) == plain_name(b)
            && crate::settings::same_entry(
                &crate::settings::normalize_path(a),
                &crate::settings::normalize_path(b),
            ))
}

impl Launch {
    /// A program and its arguments. `None` when the program cannot be found: without its
    /// full path nothing can be matched.
    pub(crate) fn new(program: &str, args: Vec<String>) -> Option<Launch> {
        let written = Path::new(program);
        let program = if written.is_absolute() {
            written.to_path_buf()
        } else if written.components().count() == 1 {
            crate::process::find_program(program.strip_suffix(".exe").unwrap_or(program))?
        } else {
            return None;
        };
        let real = program.canonicalize().ok()?;
        Some(Launch {
            program,
            real: crate::settings::normalize_path(&real),
            args,
        })
    }

    /// From a full command line, written the way `windows` or freedesktop systems do.
    pub(crate) fn from_command(command: &str, windows: bool) -> Option<Launch> {
        let mut words = if windows {
            split_windows(&expand_variables(command, |name| std::env::var(name).ok()))
        } else {
            split_desktop_exec(command)
        };
        if words.is_empty() {
            return None;
        }
        let program = words.remove(0);
        Launch::new(&program, words)
    }

    /// Whether the arguments are part of the program's identity: always for hosts such as
    /// python, and when one of them names something (a file, a subcommand) instead of being
    /// a plain option.
    fn needs_args(&self) -> bool {
        let option = |a: &String| a.starts_with('-') || (cfg!(windows) && a.starts_with('/'));
        is_host(&self.program) || is_host(&self.real) || !self.args.iter().all(option)
    }

    /// Whether `process` certainly is this program.
    pub(crate) fn runs(&self, process: &Running) -> bool {
        let Some(exe) = &process.exe else {
            return false;
        };
        let command = &process.command;
        if same_file(exe, &self.real) || same_file(exe, &self.program) {
            if !self.needs_args() {
                return true;
            }
            // `busybox a` and `busybox b` differ only in the name they were started with.
            let same_name = command
                .first()
                .is_some_and(|c| plain_name(Path::new(c)) == plain_name(&self.program));
            // A bare `python` or `powershell` could be anyone's.
            return !self.args.is_empty() && same_name && command[1..] == self.args[..];
        }
        // A script: the system runs its interpreter, with the script as the first argument
        // (after at most one option from the `#!` line).
        if !is_host(exe) {
            return false;
        }
        let at = match command.get(1) {
            Some(first) if first.starts_with('-') => 2,
            _ => 1,
        };
        command.get(at).is_some_and(|script| {
            let script = Path::new(script);
            script.is_absolute()
                && (same_file(script, &self.program) || same_file(script, &self.real))
                && (!self.needs_args() || command[at + 1..] == self.args[..])
        })
    }
}

/// Whether an executable belongs to a Windows Store package, given the package family name
/// (`Name_publisher`). Its folder is `Name_version_architecture__publisher`.
pub(crate) fn in_store_package(exe: &Path, family: &str) -> bool {
    let family = family.to_lowercase();
    let Some((name, publisher)) = family.rsplit_once('_') else {
        return false;
    };
    let (start, end) = (format!("{name}_"), format!("_{publisher}"));
    exe.to_string_lossy()
        .to_lowercase()
        .split(['/', '\\'])
        .any(|part| part.starts_with(&start) && part.ends_with(&end))
}

/// Replaces `%NAME%` with the variable's value; unknown names stay as they are.
fn expand_variables(text: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.split_once('%') {
            Some((name, tail)) if !name.is_empty() && value(name).is_some() => {
                out.push_str(&value(name).unwrap_or_default());
                rest = tail;
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Splits a Windows command line like the system does: the program (which may contain
/// spaces without quotes when it ends in `.exe`), then arguments with `"` and `\"`.
fn split_windows(command: &str) -> Vec<String> {
    let command = command.trim();
    // An item of the Startup folder is the path of a shortcut, not a command line.
    let absolute = command.as_bytes().get(1) == Some(&b':') || command.starts_with('\\');
    let lower = command.to_ascii_lowercase();
    if absolute && lower.ends_with(".lnk") && !lower.contains(".exe ") {
        return vec![command.to_string()];
    }
    let (program, rest) = if let Some(quoted) = command.strip_prefix('"') {
        quoted.split_once('"').unwrap_or((quoted, ""))
    } else if let Some(end) = super::unquoted_exe_end(command) {
        command.split_at(end)
    } else {
        command
            .split_once(char::is_whitespace)
            .unwrap_or((command, ""))
    };
    if program.is_empty() {
        return Vec::new();
    }
    let mut words = vec![program.to_string()];
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let mut slashes = 1;
                while chars.next_if_eq(&'\\').is_some() {
                    slashes += 1;
                }
                let word = word.get_or_insert_default();
                if chars.peek() == Some(&'"') {
                    word.push_str(&"\\".repeat(slashes / 2));
                    if slashes % 2 == 1 {
                        chars.next();
                        word.push('"');
                    }
                } else {
                    word.push_str(&"\\".repeat(slashes));
                }
            }
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            c if c.is_whitespace() && !quoted => words.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

/// Splits the `Exec` line of a `.desktop` file: double quotes, backslash escapes, and field
/// codes (`%U`, `%f`, ...), which are empty when the desktop starts the program.
fn split_desktop_exec(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => word.get_or_insert_default().extend(chars.next()),
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            '%' if !quoted => {
                if chars.next() == Some('%') {
                    word.get_or_insert_default().push('%');
                }
            }
            c if c.is_whitespace() && !quoted => words.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    /// Creates an empty file named like a program and returns its real path.
    fn program(dir: &Path, name: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, "").unwrap();
        crate::settings::normalize_path(&path)
    }

    fn launch(program: &Path, args: &[&str]) -> Launch {
        Launch::new(program.to_str().unwrap(), strings(args)).unwrap()
    }

    fn process(exe: &Path, args: &[&str]) -> Running {
        let mut command = vec![exe.to_string_lossy().into_owned()];
        command.extend(strings(args));
        Running {
            pid: 1,
            memory: 1,
            exe: Some(exe.to_path_buf()),
            name: plain_name(exe),
            command,
        }
    }

    #[test]
    fn apps_match_by_full_path_not_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let mine = program(&dir.path().join("a"), "updater.exe");
        let other = program(&dir.path().join("b"), "updater.exe");
        let item = launch(&mine, &["--background"]);
        assert!(item.runs(&process(&mine, &["--background"])));
        assert!(item.runs(&process(&mine, &[])), "options do not matter");
        assert!(!item.runs(&process(&other, &["--background"])));
        // Without a path there is no certainty.
        let mut unknown = process(&mine, &[]);
        unknown.exe = None;
        assert!(!item.runs(&unknown));
    }

    #[test]
    fn interpreters_also_need_the_same_arguments() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["python3.12", "node", "powershell.exe", "flatpak", "bash"] {
            let host = program(dir.path(), name);
            let item = launch(&host, &["/opt/sync.py", "--quiet"]);
            assert!(item.runs(&process(&host, &["/opt/sync.py", "--quiet"])));
            for args in [&[][..], &["/opt/sync.py"], &["/home/me/work.py"]] {
                assert!(!item.runs(&process(&host, args)), "{name} {args:?}");
            }
            // An entry that only names the interpreter matches nothing.
            assert!(!launch(&host, &[]).runs(&process(&host, &[])));
        }
    }

    #[test]
    fn arguments_that_name_something_have_to_match() {
        let dir = tempfile::tempdir().unwrap();
        let tool = program(dir.path(), "tunnel");
        let item = launch(&tool, &["-N", "work"]);
        assert!(item.runs(&process(&tool, &["-N", "work"])));
        assert!(!item.runs(&process(&tool, &["-N", "home"])));
    }

    #[test]
    fn scripts_match_through_their_interpreter() {
        let dir = tempfile::tempdir().unwrap();
        let python = program(dir.path(), "python3");
        let script = program(dir.path(), "applet");
        let other = program(dir.path(), "other");
        let item = launch(&script, &[]);
        let (script, other) = (script.to_str().unwrap(), other.to_str().unwrap());
        assert!(item.runs(&process(&python, &[script])));
        assert!(item.runs(&process(&python, &["-E", script])));
        assert!(!item.runs(&process(&python, &[other])));
        assert!(!item.runs(&process(&python, &[other, script])));
        // An editor that has the script open is not the script.
        let editor = program(dir.path(), "vim");
        assert!(!item.runs(&process(&editor, &[script])));
    }

    #[test]
    fn missing_programs_match_nothing() {
        assert!(Launch::new("/definitely/not/here/app", Vec::new()).is_none());
        assert!(Launch::from_command("", true).is_none());
        assert!(Launch::from_command("", false).is_none());
    }

    #[test]
    fn splits_windows_commands() {
        assert_eq!(
            split_windows(r#""C:\Program Files\A\a.exe" --name "two words" C:\dir\ "q\"x""#),
            strings(&[
                r"C:\Program Files\A\a.exe",
                "--name",
                "two words",
                r"C:\dir\",
                "q\"x"
            ])
        );
        assert_eq!(
            split_windows(r"C:\Program Files\A\a.exe /min"),
            strings(&[r"C:\Program Files\A\a.exe", "/min"])
        );
        assert_eq!(
            split_windows("powershell -File x.ps1"),
            strings(&["powershell", "-File", "x.ps1"])
        );
    }

    #[test]
    fn shortcut_paths_are_not_split() {
        let path =
            r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\My App.lnk";
        assert_eq!(split_windows(path), strings(&[path]));
        assert_eq!(split_windows(&path.replace("lnk", "LNK")).len(), 1);
        assert_eq!(split_windows("tool.exe x.lnk").len(), 2);
    }

    #[test]
    fn splits_desktop_exec_lines() {
        assert_eq!(
            split_desktop_exec(r#""/opt/My App/app" --url=%u %U "a \"b\"" 100%%"#),
            strings(&["/opt/My App/app", "--url=", "a \"b\"", "100%"])
        );
    }

    #[test]
    fn expands_known_variables_only() {
        let value = |n: &str| (n == "LOCAL").then(|| r"C:\L".to_string());
        assert_eq!(
            expand_variables(r"%LOCAL%\a.exe 50% %NOPE%", value),
            r"C:\L\a.exe 50% %NOPE%"
        );
    }

    #[test]
    fn store_packages_match_by_family() {
        let exe = Path::new(
            r"C:\Program Files\WindowsApps\Microsoft.WindowsCalculator_11.2_x64__8wekyb3d8bbwe\CalculatorApp.exe",
        );
        assert!(in_store_package(
            exe,
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe"
        ));
        assert!(!in_store_package(exe, "Microsoft.Windows_8wekyb3d8bbwe"));
        assert!(!in_store_package(
            Path::new(r"C:\Tools\CalculatorApp.exe"),
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe"
        ));
    }
}
