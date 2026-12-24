//! `spacerise changes`: apps installed, updated, removed or grown, and new startup programs.

use anyhow::{Context, Result};
use spacerise_core::analyze::now_secs;
use spacerise_core::apps::list_apps;
use spacerise_core::changes::{ChangeEvent, ChangeKind, ChangeLog};
use spacerise_core::safety::SafetyGuard;
use spacerise_core::scan::CancelToken;
use spacerise_core::settings::Settings;
use spacerise_core::startup::list_startup_items;

use crate::output::{StatusLine, date_time, format_bytes, safe};

fn describe(event: &ChangeEvent) -> String {
    let name = safe(&event.name);
    let (from, to) = [&event.from, &event.to]
        .map(|v| v.as_deref().map(safe).unwrap_or_default())
        .into();
    match event.kind {
        ChangeKind::Installed => format!("installed     {name} {}", to),
        ChangeKind::Updated => format!("updated       {name} {} -> {}", from, to),
        ChangeKind::Removed => format!("removed       {name}"),
        ChangeKind::Grew => format!("grew          {name} +{}", format_bytes(event.bytes)),
        ChangeKind::StartsItself => format!("starts itself {name}"),
    }
}

pub fn run(json: bool) -> Result<()> {
    let log = ChangeLog::open_default().context("no folder for Spacerise's data")?;
    let keep = Settings::load()?.keep_scan_history;
    if keep {
        let guard = SafetyGuard::for_current_user()?;
        let status = StatusLine::new(!json);
        status.update("Measuring apps…");
        let apps = list_apps(&guard, &CancelToken::new());
        status.clear();
        log.record_apps(&apps?, now_secs())?;
        log.record_startup(&list_startup_items(), now_secs())?;
    }
    let changes = log.load(now_secs());
    if json {
        outln!("{}", serde_json::to_string_pretty(&changes)?);
        return Ok(());
    }
    if !keep {
        outln!("Scan history is off in the settings, so Spacerise does not note what changes.");
        return Ok(());
    }
    for event in &changes.events {
        let when = date_time(event.time);
        outln!("{}  {}", when.get(..10).unwrap_or(&when), describe(event));
    }
    if changes.events.is_empty() {
        let since = changes.since.map(date_time).unwrap_or_default();
        outln!("Nothing changed since {since}. Run this again later to see what is new.");
    }
    Ok(())
}
