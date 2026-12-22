//! `spacerise history`: the local log of past cleans.

use anyhow::Result;
use clap::Args;
use spacerise_core::clean::Mode;
use spacerise_core::clean::journal::{Journal, Record};

use crate::output::{count, date_time, format_bytes, safe};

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
        "{:<16}  {:<22} {:<10} {:>9} {:>8} {:>7}  {:<6}  UNDO",
        "ID",
        "WHEN",
        "MODE",
        "SIZE",
        "ITEMS",
        "FAILED",
        "SOURCE"
    );
    for record in records.iter().take(args.limit) {
        let report = &record.report;
        let mode = match report.mode {
            Mode::Trash => "trash",
            Mode::Permanent => "permanent",
            Mode::DryRun => "dry run",
        };
        outln!(
            "{:<16}  {:<22} {:<10} {:>9} {:>8} {:>7}  {:<6}  {}",
            record.id(),
            date_time(report.started_at),
            mode,
            format_bytes(report.freed_bytes),
            report.cleaned,
            report.failed,
            safe(&record.source),
            undo_text(record)
        );
    }
    outln!();
    if records.iter().take(args.limit).any(|r| r.restorable > 0) {
        outln!("To put a clean back: spacerise undo <ID>");
    }
    outln!("Log file: {}", journal.path().display());
    Ok(())
}

/// What an undo can still do, or what one did.
fn undo_text(record: &Record) -> String {
    let results = &record.report.results;
    let back = results.iter().filter(|r| r.restored).count() as u64;
    let text = match (record.restorable as u64, back) {
        (0, 0) => "-".into(),
        (0, back) => format!("{} put back", count(back)),
        (left, 0) => format!("{} in the trash", count(left)),
        (left, back) => format!("{} in the trash, {} put back", count(left), count(back)),
    };
    if record.unfinished {
        format!("{text} (cut short)")
    } else {
        text
    }
}
