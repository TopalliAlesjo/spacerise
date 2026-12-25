//! `spacerise apps` lists installed apps; `spacerise uninstall` moves one, with its data, to
//! the trash (macOS), starts its uninstaller (Windows) or says what to do instead (Linux).

use std::io::{BufRead, IsTerminal, Write};
use std::process::ExitCode;

use anyhow::{Result, bail};
use clap::Args;
use spacerise_core::apps::{
    AppEntry, Removal, UninstallStart, find_apps, list_apps, plan_uninstall, reasons,
    start_uninstall,
};
use spacerise_core::safety::SafetyGuard;
use spacerise_core::scan::CancelToken;

use super::clean::{Problems, SafetyArgs, expect_preview, run_prepared};
use crate::output::{
    StatusLine, date_time, format_bytes, middle_ellipsis, on_closed_output, plural, safe,
};

#[derive(Debug, Args)]
pub struct UninstallArgs {
    /// Name of the app, or its id as shown by `spacerise apps`.
    pub app: String,

    /// Remove only the app and keep its settings, caches and other data.
    #[arg(long)]
    pub keep_data: bool,

    /// Show exactly what would be removed, and change nothing.
    #[arg(long)]
    pub dry_run: bool,

    /// Do not ask for confirmation.
    #[arg(short = 'y', long)]
    pub yes: bool,

    /// List every file that would be moved.
    #[arg(long)]
    pub list_files: bool,
}

pub fn run_list(json: bool) -> Result<()> {
    let guard = SafetyGuard::for_current_user()?;
    let status = StatusLine::new(!json);
    status.update("Measuring apps…");
    let apps = list_apps(&guard, &CancelToken::new());
    status.clear();
    let apps = apps?;
    if json {
        outln!("{}", serde_json::to_string_pretty(&apps)?);
        return Ok(());
    }
    if apps.is_empty() {
        outln!("No apps found.");
        return Ok(());
    }
    outln!(
        "{:>9} {:>9} {:>9}  {:<10}  NAME",
        "TOTAL",
        "APP",
        "DATA",
        "LAST USED"
    );
    for app in &apps {
        let used = app.last_used.map(date_time);
        let version = app.version.as_deref().unwrap_or_default();
        outln!(
            "{:>9} {:>9} {:>9}  {:<10}  {} {}{}",
            format_bytes(app.total_size()),
            format_bytes(app.size),
            format_bytes(app.data_size),
            used.as_deref().and_then(|d| d.get(..10)).unwrap_or("-"),
            middle_ellipsis(&safe(&app.name), 48),
            safe(version),
            if app.running { "  [running]" } else { "" }
        );
        outln!("{:44}id: {}", "", safe(&app.id));
        if let Some(reason) = &app.reason {
            outln!("{:44}cannot be removed here: {}", "", safe(reason));
        }
        if let Some(reason) = &app.data_reason {
            outln!("{:44}{}", "", safe(reason));
        }
    }
    outln!();
    outln!(
        "{}, {}. Remove one with: spacerise uninstall <name or id>",
        plural(apps.len() as u64, "app", "apps"),
        format_bytes(apps.iter().map(AppEntry::total_size).sum())
    );
    Ok(())
}

pub fn run_uninstall(args: &UninstallArgs, json: bool) -> Result<ExitCode> {
    let safety = SafetyArgs {
        dry_run: args.dry_run,
        permanent: false,
        yes: args.yes,
        list_files: args.list_files,
        force: false,
    };
    expect_preview(&safety);
    let guard = SafetyGuard::for_current_user()?;
    let apps = find_apps(&guard)?;
    let app = choose(&apps, &args.app)?;
    if matches!(app.removal, Removal::Uninstaller | Removal::Store) {
        let start = || Ok(start_uninstall(&app.id, &guard)?.0);
        return hand_over(app, args, start, json);
    }
    if !cfg!(target_os = "macos") {
        bail!("{}", advice(app));
    }
    let plan = plan_uninstall(&app.id, !args.keep_data, &guard)?;
    if !json {
        outln!("{} ({})", safe(&app.name), safe(&app.id));
        if !app.startup_items.is_empty() {
            outln!(
                "It also has background services, which stay (see `spacerise startup list`): {}",
                safe(&app.startup_items.join(", "))
            );
        }
        // The plan lists doubtful data on its own, with the reason.
        if app.data.is_empty() && app.data_reason.is_none() && !args.keep_data {
            outln!("No data was found that certainly belongs to this app only.");
        }
        outln!();
    }
    run_prepared(
        plan,
        &guard,
        &Problems::default(),
        Vec::new(),
        true,
        &safety,
        json,
    )
}

/// Windows: the app's own uninstaller, or Windows itself, removes it. `start` starts that.
fn hand_over(
    app: &AppEntry,
    args: &UninstallArgs,
    start: impl FnOnce() -> Result<UninstallStart>,
    json: bool,
) -> Result<ExitCode> {
    let name = safe(&app.name);
    let store = app.removal == Removal::Store;
    if args.keep_data {
        bail!("on Windows it is the uninstaller of {name} that decides about its data");
    }
    if !json {
        outln!("{name} ({})", safe(&app.id));
        outln!(
            "{}",
            if store {
                "Windows removes it at once, together with its data. This cannot be undone."
            } else {
                "Its own uninstaller starts. This cannot be undone."
            }
        );
    }
    if args.dry_run {
        if json {
            outln!("{}", serde_json::json!({ "app": app, "result": null }));
        } else {
            outln!("Dry run: nothing was changed.");
        }
        return Ok(ExitCode::SUCCESS);
    }
    if !args.yes {
        if json || !std::io::stdin().is_terminal() {
            bail!("refusing to uninstall without confirmation: add --yes, or --dry-run to look");
        }
        out!("Uninstall it? [y/N] ");
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().lock().read_line(&mut answer)?;
        if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
            outln!("Nothing was changed.");
            return Ok(ExitCode::SUCCESS);
        }
    }
    let result = start()?;
    // It has started: from here a closed output only hides the result.
    on_closed_output(0);
    if json {
        outln!("{}", serde_json::json!({ "app": app, "result": result }));
    } else {
        outln!(
            "{}",
            match result {
                UninstallStart::Removed => "Uninstalled.",
                UninstallStart::Started => "The uninstaller has started.",
                UninstallStart::SystemPage => "Go on in the window that opened.",
            }
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// What to do where Spacerise does not remove apps itself.
fn advice(app: &AppEntry) -> String {
    let name = safe(&app.name);
    match (&app.reason, app.removal) {
        (Some(reason), _) if reason == reasons::NO_SOFTWARE_CENTRE => {
            let package = safe(app.id.split_once(':').map_or("", |(_, p)| p)).into_owned();
            format!("{name}: remove \"{package}\" with your package manager, Flatpak or Snap")
        }
        (Some(reason), _) => format!("{name}: {reason}"),
        (None, Removal::System) if cfg!(windows) => {
            format!("uninstall {name} in Settings > Apps > Installed apps")
        }
        _ => format!("uninstall {name} in your software centre or package manager"),
    }
}

/// The bundle id alone, for a copy whose id also has its path (`com.x.App@/Applications/...`).
fn plain_id(id: &str) -> &str {
    id.split_once('@').map_or(id, |(plain, _)| plain)
}

/// The one app with this name or id. Several matches, or none, are an error that lists what
/// was meant: an app is never guessed.
fn choose<'a>(apps: &'a [AppEntry], wanted: &str) -> Result<&'a AppEntry> {
    let wanted = wanted.trim();
    // Ids are unique, so the exact one is never ambiguous.
    let by_id: Vec<&AppEntry> = apps.iter().filter(|a| a.id == wanted).collect();
    let name = wanted
        .get(wanted.len().saturating_sub(4)..)
        .filter(|end| end.eq_ignore_ascii_case(".app"))
        .map_or(wanted, |_| &wanted[..wanted.len() - 4])
        .to_lowercase();
    let same = |a: &&AppEntry| {
        a.name.to_lowercase() == name || plain_id(&a.id).eq_ignore_ascii_case(wanted)
    };
    let exact: Vec<&AppEntry> = apps.iter().filter(same).collect();
    let list = |found: &[&AppEntry]| {
        let line = |a: &&AppEntry| format!("\n  {}  (id: {})", safe(&a.name), safe(&a.id));
        found.iter().take(10).map(line).collect::<String>()
    };
    let shown = safe(wanted);
    // An app may be *named* like the id of another one.
    if let [only] = by_id[..]
        && (exact.len() <= 1 || wanted.contains('@'))
    {
        return Ok(only);
    }
    match exact[..] {
        [only] => Ok(only),
        [] => {
            let similar: Vec<&AppEntry> = apps
                .iter()
                .filter(|a| !name.is_empty() && a.name.to_lowercase().contains(&name))
                .collect();
            if similar.is_empty() {
                bail!("no installed app is called \"{shown}\": see `spacerise apps`")
            }
            bail!(
                "no installed app is called \"{shown}\". Did you mean one of these?{}",
                list(&similar)
            )
        }
        _ => bail!(
            "several apps match \"{shown}\": use the id of the one you mean{}",
            list(&exact)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str) -> AppEntry {
        AppEntry {
            id: id.into(),
            name: name.into(),
            version: None,
            publisher: None,
            path: None,
            size: 0,
            data_size: 0,
            data: Vec::new(),
            last_used: None,
            running: false,
            removal: Removal::Trash,
            reason: None,
            data_reason: None,
            startup_items: Vec::new(),
        }
    }

    #[test]
    fn a_closed_output_after_the_uninstaller_started_is_no_failure() {
        use crate::output::closed_exit;
        let args = UninstallArgs {
            app: "x".into(),
            keep_data: false,
            dry_run: false,
            yes: true,
            list_files: false,
        };
        let mut app = app("x", "X");
        app.removal = Removal::Uninstaller;
        on_closed_output(1);
        assert!(hand_over(&app, &args, || bail!("no"), true).is_err());
        assert_eq!(closed_exit(), 1, "nothing was started");
        let start = || {
            assert_eq!(closed_exit(), 1, "the preview still has to be seen");
            Ok(UninstallStart::Started)
        };
        assert!(hand_over(&app, &args, start, true).is_ok());
        assert_eq!(closed_exit(), 0);
    }

    #[test]
    fn an_app_is_chosen_by_exact_name_or_id() {
        let apps = [
            app("com.x.Editor", "Editor"),
            app("com.x.Pro", "Editor Pro"),
        ];
        for wanted in [
            "editor",
            "Editor.app",
            "com.x.Editor",
            "COM.X.editor",
            " Editor ",
        ] {
            assert_eq!(
                choose(&apps, wanted).unwrap().id,
                "com.x.Editor",
                "{wanted}"
            );
        }
        for (wanted, hint) in [
            ("Edit", "Did you mean"),
            ("", "see"),
            ("é", "see"),
            (".app", "see"),
        ] {
            let error = choose(&apps, wanted).unwrap_err().to_string();
            assert!(error.contains(hint), "{wanted}: {error}");
        }
    }

    #[test]
    fn ambiguous_names_are_never_guessed() {
        let copies = [
            app("com.x.Editor@/Applications/Editor.app", "Editor"),
            app("com.x.Editor@/Users/me/Applications/Editor.app", "Editor"),
            app("com.y.Tool", "Tool"),
            app("com.z.Trick", "com.y.Tool"),
        ];
        for wanted in ["Editor", "com.x.Editor", "com.y.Tool"] {
            let error = choose(&copies, wanted).unwrap_err().to_string();
            assert!(error.contains("several apps"), "{wanted}: {error}");
        }
        assert_eq!(choose(&copies, &copies[1].id).unwrap().id, copies[1].id);
        assert_eq!(choose(&copies, "com.z.Trick").unwrap().id, "com.z.Trick");
        assert_eq!(choose(&copies, "tool").unwrap().id, "com.y.Tool");
    }
}
