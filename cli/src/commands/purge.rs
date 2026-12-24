//! `spacerise purge`: deletes for good what a clean moved to the trash.

use std::io::{BufRead, IsTerminal};
use std::process::ExitCode;

use anyhow::{Result, bail};
use clap::Args;
use spacerise_core::clean::journal::Journal;
use spacerise_core::clean::purge::{PurgeReport, purge};
use spacerise_core::clean::restore::nothing_to_restore;
use spacerise_core::safety::SafetyGuard;

use super::undo::{choose, print_preview};
use crate::output::{flush, format_bytes, on_closed_output, plural, safe, short_path};

#[derive(Debug, Args)]
pub struct PurgeArgs {
    /// Which clean, as shown by `spacerise history` (the start of the id is enough).
    /// Default: the last clean.
    pub id: Option<String>,

    /// Do not ask for confirmation.
    #[arg(short = 'y', long)]
    pub yes: bool,
}

pub fn run(args: &PurgeArgs, json: bool) -> Result<ExitCode> {
    // Nothing is deleted if nobody saw what would be.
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
            bail!("refusing to delete without confirmation: add --yes");
        }
        out!(
            "This deletes {} for good. Type \"delete\" to go on: ",
            plural(record.restorable as u64, "item", "items")
        );
        flush();
        let mut answer = String::new();
        std::io::stdin().lock().read_line(&mut answer)?;
        if !answer.trim().eq_ignore_ascii_case("delete") {
            outln!("Cancelled. Nothing was changed.");
            return Ok(ExitCode::SUCCESS);
        }
    }
    flush();
    let report = purge(&journal, record.id(), &SafetyGuard::for_current_user()?)?;
    let failed = !report.problems.is_empty();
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

fn print_report(report: &PurgeReport) {
    outln!(
        "Deleted {} ({}).",
        plural(report.deleted as u64, "item", "items"),
        format_bytes(report.bytes)
    );
    for problem in &report.problems {
        outln!(
            "  still in the trash: {}  ({})",
            short_path(&problem.path.display().to_string()),
            safe(&problem.message)
        );
    }
}
