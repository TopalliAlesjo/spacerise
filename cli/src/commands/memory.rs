//! `spacerise memory`: RAM use and the apps using the most memory.

use anyhow::Result;
use clap::Args;
use spacerise_core::memory::memory_report;

use crate::output::{bar, format_bytes, percent};

#[derive(Debug, Args)]
pub struct MemoryArgs {
    /// How many apps to show.
    #[arg(short = 'n', long, default_value_t = 15)]
    pub top: usize,
}

pub fn run(args: &MemoryArgs, json: bool) -> Result<()> {
    let report = memory_report(args.top);
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    let s = report.status;
    println!(
        "RAM   {} of {} used  {}  {}",
        format_bytes(s.used),
        format_bytes(s.total),
        percent(s.used, s.total),
        bar(s.used, s.total)
    );
    if s.swap_total > 0 {
        println!(
            "Swap  {} of {} used",
            format_bytes(s.swap_used),
            format_bytes(s.swap_total)
        );
    }
    println!();
    println!("Apps using the most memory:");
    for app in &report.apps {
        let count = app.pids.len();
        println!(
            "  {:>9}  {}{}",
            format_bytes(app.memory),
            app.name,
            if count > 1 {
                format!("  ({count} processes)")
            } else {
                String::new()
            }
        );
    }
    if report.other_memory > 0 {
        println!(
            "  {:>9}  everything else",
            format_bytes(report.other_memory)
        );
    }
    println!();
    println!("To free memory, quit apps you are not using (the desktop app can do it for you).");
    println!("Spacerise never force-quits: apps can still ask you to save your work.");
    Ok(())
}
