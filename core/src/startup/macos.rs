//! macOS: LaunchAgents in `~/Library/LaunchAgents` and `/Library/LaunchAgents`.
//! Apple's own agents (`com.apple.*`) are never listed as changeable.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{
    Launch, StartupItem, StartupKind, display_name, parse_launchctl_disabled, parse_launchctl_list,
};
use crate::process::run;
use crate::{Error, Result};

const LAUNCHCTL: &str = "/bin/launchctl";
const TIMEOUT: Duration = Duration::from_secs(15);

/// `gui/<uid>`: the per-user launchd domain.
fn domain() -> Result<String> {
    let home = crate::paths::home_dir().ok_or(Error::NoHome)?;
    let uid = std::fs::metadata(&home)
        .map_err(|e| Error::io(&home, e))?
        .uid();
    Ok(format!("gui/{uid}"))
}

fn launchctl(args: &[&str]) -> Result<String> {
    let out = run(Path::new(LAUNCHCTL), args, TIMEOUT)?;
    if out.success {
        Ok(out.stdout)
    } else {
        Err(Error::Tool {
            tool: "launchctl".into(),
            message: out.stderr.trim().to_string(),
        })
    }
}

struct Agent {
    label: String,
    program: String,
    args: Vec<String>,
    disabled_in_plist: bool,
    path: PathBuf,
}

fn read_agent(path: &Path) -> Option<Agent> {
    let dict = crate::property_list::read_dictionary(path)?;
    let label = dict.get("Label")?.as_string()?.to_string();
    let mut words: Vec<String> = dict
        .get("ProgramArguments")
        .and_then(plist::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_string().map(str::to_string))
        .collect();
    let first = (!words.is_empty()).then(|| words.remove(0));
    let program = dict
        .get("Program")
        .and_then(plist::Value::as_string)
        .map(str::to_string)
        .or(first)
        .unwrap_or_default();
    let disabled_in_plist = dict
        .get("Disabled")
        .and_then(plist::Value::as_boolean)
        .unwrap_or(false);
    Some(Agent {
        label,
        program,
        args: words,
        disabled_in_plist,
        path: path.to_path_buf(),
    })
}

pub(super) fn list() -> Vec<StartupItem> {
    let Ok(domain) = domain() else {
        return Vec::new();
    };
    let disabled = launchctl(&["print-disabled", &domain])
        .map(|o| parse_launchctl_disabled(&o))
        .unwrap_or_default();
    let running = launchctl(&["list"])
        .map(|o| parse_launchctl_list(&o))
        .unwrap_or_default();

    let mut dirs = Vec::new();
    if let Some(home) = crate::paths::home_dir() {
        dirs.push(home.join("Library/LaunchAgents"));
    }
    dirs.push(PathBuf::from("/Library/LaunchAgents"));

    let mut items: Vec<StartupItem> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "plist") {
                continue;
            }
            let Some(agent) = read_agent(&path) else {
                continue;
            };
            if items.iter().any(|i| i.key() == agent.label) {
                continue;
            }
            let enabled = disabled
                .get(&agent.label)
                .map_or(!agent.disabled_in_plist, |d| !d);
            let name = display_name(&agent.program, &agent.label);
            let mut item = StartupItem::new(
                format!("launch-agent:{}", agent.label),
                name,
                StartupKind::LaunchAgent,
                agent.program.clone(),
                enabled,
            );
            item.launch = Launch::new(&agent.program, agent.args);
            item.source = Some(agent.path);
            if let Some(pid) = running.get(&agent.label) {
                item.running = true;
                item.pids = vec![*pid];
            }
            items.push(item);
        }
    }
    items
}

pub(super) fn set_enabled(item: &StartupItem, enabled: bool, stop_now: bool) -> Result<()> {
    set_enabled_with(item, enabled, stop_now, &domain()?, &launchctl)
}

fn set_enabled_with(
    item: &StartupItem,
    enabled: bool,
    stop_now: bool,
    domain: &str,
    launchctl: &dyn Fn(&[&str]) -> Result<String>,
) -> Result<()> {
    let target = format!("{domain}/{}", item.key());
    if enabled {
        launchctl(&["enable", &target])?;
        // Load it again right away; harmless if it is already loaded.
        if let Some(plist) = &item.source {
            let _ = launchctl(&["bootstrap", domain, &plist.to_string_lossy()]);
        }
    } else {
        launchctl(&["disable", &target])?;
        // Not running does not mean idle for good: launchd would start it again at its next
        // interval or change of a file until it is unloaded. One that runs is stopped by the caller.
        if stop_now
            && !item.running
            && let Err(e) = launchctl(&["bootout", &target])
            && !is_not_loaded(&e)
        {
            return Err(e);
        }
    }
    Ok(())
}

/// Whether `bootout` failed only because there was nothing to unload.
fn is_not_loaded(error: &Error) -> bool {
    let text = error.to_string();
    text.contains("No such process") || text.contains("Could not find")
}

/// Stops (unloads) the agent until the next sign-in, or for good if it is also disabled.
pub(super) fn stop(item: &StartupItem) -> Result<()> {
    let target = format!("{}/{}", domain()?, item.key());
    launchctl(&["bootout", &target]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Disables or enables an agent with a stand-in for `launchctl` whose `bootout` answers
    /// `bootout`. Returns the result and the commands that were run.
    fn change(
        enabled: bool,
        stop_now: bool,
        running: bool,
        bootout: Option<&str>,
    ) -> (Result<()>, Vec<String>) {
        let mut item = StartupItem::new(
            "launch-agent:zz.fake".into(),
            "Fake".into(),
            StartupKind::LaunchAgent,
            "/zz/fake".into(),
            !enabled,
        );
        item.running = running;
        let calls = RefCell::new(Vec::new());
        let launchctl = |args: &[&str]| {
            calls.borrow_mut().push(args.join(" "));
            match bootout.filter(|_| args[0] == "bootout") {
                None => Ok(String::new()),
                Some(message) => Err(Error::Tool {
                    tool: "launchctl".into(),
                    message: message.into(),
                }),
            }
        };
        let result = set_enabled_with(&item, enabled, stop_now, "gui/1", &launchctl);
        (result, calls.into_inner())
    }

    #[test]
    fn an_idle_agent_is_unloaded_when_disabled() {
        let both = ["disable gui/1/zz.fake", "bootout gui/1/zz.fake"];
        let (result, calls) = change(false, true, false, None);
        assert!(result.is_ok());
        assert_eq!(calls, both);
        // Nothing was loaded: that is what was wanted.
        for message in [
            "Boot-out failed: 3: No such process",
            "Could not find service \"zz.fake\" in domain for user gui: 1",
        ] {
            let (result, calls) = change(false, true, false, Some(message));
            assert!(result.is_ok(), "{message}");
            assert_eq!(calls, both);
        }
        let (result, _) = change(false, true, false, Some("Operation not permitted"));
        assert!(result.is_err());
    }

    #[test]
    fn agents_are_unloaded_only_when_asked() {
        // A running one is stopped by `stop_item`.
        for (stop_now, running) in [(false, false), (true, true)] {
            let (_, calls) = change(false, stop_now, running, None);
            assert_eq!(calls, ["disable gui/1/zz.fake"]);
        }
        let (_, calls) = change(true, false, false, None);
        assert_eq!(calls, ["enable gui/1/zz.fake"]);
    }

    /// Any program can put a file here, and one like this must not end Spacerise.
    #[test]
    fn a_damaged_agent_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.plist");
        let write = |extra: &str| {
            let text = format!(
                "<plist version=\"1.0\"><dict><key>Label</key><string>a</string>{extra}</dict></plist>"
            );
            std::fs::write(&file, text).unwrap();
        };
        write("");
        assert_eq!(read_agent(&file).unwrap().label, "a");
        let (open, close) = ("<array>".repeat(300_000), "</array>".repeat(300_000));
        write(&format!("<key>x</key>{open}{close}"));
        assert!(read_agent(&file).is_none());
    }
}
