//! `spacerise history`: the local log of past cleans.

use anyhow::Result;
use clap::Args;
use spacerise_core::clean::Mode;
use spacerise_core::clean::journal::Journal;

use crate::output::{date_time, format_bytes};

#[derive(Debug, Args)]
pub struct HistoryArgs {
    /// How many cleans to show.
    #[arg(short = 'n', long, default_value_t = 20)]
    pub limit: usize,
}

pub fn run(args: &HistoryArgs, json: bool) -> Result<()> {
    let journal = Journal::default_location()?;
    let records = journal.read_all()?;
    if json {
        let shown: Vec<_> = records.into_iter().take(args.limit).collect();
        outln!("{}", serde_json::to_string_pretty(&shown)?);
        return Ok(());
    }
    if records.is_empty() {
        outln!(
            "No cleans yet. The log is kept at {}",
            journal.path().display()
        );
        return Ok(());
    }
    outln!(
        "{:<22} {:<10} {:>9} {:>8} {:>7}  SOURCE",
        "WHEN",
        "MODE",
        "SIZE",
        "ITEMS",
        "FAILED"
    );
    for record in records.iter().take(args.limit) {
        let report = &record.report;
        let mode = match report.mode {
            Mode::Trash => "trash",
            Mode::Permanent => "permanent",
            Mode::DryRun => "dry run",
        };
        outln!(
            "{:<22} {:<10} {:>9} {:>8} {:>7}  {}",
            date_time(report.started_at),
            mode,
            format_bytes(report.freed_bytes),
            report.cleaned,
            report.failed,
            record.source
        );
    }
    outln!();
    outln!("Log file: {}", journal.path().display());
    Ok(())
}
