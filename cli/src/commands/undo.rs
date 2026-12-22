//! `spacerise undo`: puts back what a clean moved to the trash.

use std::io::{BufRead, IsTerminal};
use std::process::ExitCode;

use anyhow::{Result, anyhow, bail};
use clap::Args;
use spacerise_core::clean::Outcome;
use spacerise_core::clean::journal::{Journal, Record};
use spacerise_core::clean::restore::{RestoreReport, RestoreStatus, nothing_to_restore, restore};
use spacerise_core::safety::SafetyGuard;

use crate::output::{date_time, flush, format_bytes, on_closed_output, plural, safe, short_path};

#[derive(Debug, Args)]
pub struct UndoArgs {
    /// Which clean, as shown by `spacerise history` (the start of the id is enough).
    /// Default: the last clean.
    pub id: Option<String>,

    /// Do not ask for confirmation.
    #[arg(short = 'y', long)]
    pub yes: bool,
}

/// The clean the user means: the last one, or the only one whose id starts like this.
fn choose<'a>(records: &'a [Record], id: Option<&str>) -> Result<&'a Record> {
    let Some(id) = id else {
        return records
            .first()
            .ok_or_else(|| anyhow!("no cleans yet: there is nothing to undo"));
    };
    let wanted = id.to_ascii_lowercase();
    let mut matches = records
        .iter()
        .filter(|r| !wanted.is_empty() && r.id().starts_with(&wanted));
    let first = matches
        .next()
        .ok_or_else(|| anyhow!("no clean with id {id:?}: see spacerise history"))?;
    if matches.any(|r| r.id() != first.id()) {
        bail!("several cleans have an id that starts with {id:?}: write more of it");
    }
    Ok(first)
}

pub fn run(args: &UndoArgs, json: bool) -> Result<ExitCode> {
    // Nothing is put back if nobody saw what would be.
    on_closed_output(1);
    let journal = Journal::default_location()?;
    let records = journal.read_all()?;
    let record = choose(&records, args.id.as_deref())?;
    if record.restorable == 0 {
        bail!("{}", nothing_to_restore(record));
    }
    if !json {
        print_preview(record);
    }
    if !args.yes {
        if json || !std::io::stdin().is_terminal() {
            bail!("refusing to undo without confirmation: add --yes");
        }
        out!(
            "Put {} back? [y/N] ",
            plural(record.restorable as u64, "item", "items")
        );
        let mut answer = String::new();
        std::io::stdin().lock().read_line(&mut answer)?;
        if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            outln!("Cancelled. Nothing was changed.");
            return Ok(ExitCode::SUCCESS);
        }
    }
    flush();
    let guard = SafetyGuard::for_current_user()?;
    let report = restore(&journal, record.id(), &guard)?;
    let failed = report.failed > 0 || report.restored == 0;
    on_closed_output(u8::from(failed));
    if json {
        outln!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_report(&report);
    }
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn print_preview(record: &Record) {
    outln!(
        "Clean of {} ({}):",
        date_time(record.report.started_at),
        record.id()
    );
    for result in &record.report.results {
        if result.outcome == Outcome::Trashed && !result.restored {
            // Where it goes, not its label: the log is only a file, and the two could differ.
            let path = result.path.as_ref().map(|p| p.display().to_string());
            outln!(
                "  {:>9}  {}",
                format_bytes(result.size),
                short_path(path.as_deref().unwrap_or(&result.label))
            );
        }
    }
    outln!();
}

fn print_report(report: &RestoreReport) {
    outln!(
        "Put back {} ({}).",
        plural(report.restored as u64, "item", "items"),
        format_bytes(report.bytes)
    );
    for result in &report.results {
        let status = match result.status {
            RestoreStatus::Restored => continue,
            RestoreStatus::Missing => "missing",
            RestoreStatus::Occupied => "occupied",
            RestoreStatus::Failed => "failed",
        };
        outln!(
            "  {status}: {}  ({})",
            short_path(&result.path.display().to_string()),
            safe(result.message.as_deref().unwrap_or_default())
        );
    }
}
