//! Spacerise command-line interface.

mod commands;
mod output;

use anyhow::Result;
use clap::{Parser, Subcommand};

/// See what fills your disk and free space safely. 100% offline, no telemetry.
#[derive(Debug, Parser)]
#[command(name = "spacerise", version, about, long_about = None)]
struct Cli {
    /// Print machine-readable JSON instead of human-readable text.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Show what takes up space in a folder.
    Scan(commands::scan::ScanArgs),
    /// Show total, used and free space of each disk.
    Disks,
    /// List the cleaning rules for this OS.
    Rules(commands::rules::RulesArgs),
    /// Show what Smart Clean could free, by category. Deletes nothing.
    Analyze(commands::analyze::AnalyzeArgs),
    /// Clean Smart Clean categories (to the trash by default, always previewed first).
    Clean(commands::clean::CleanArgs),
    /// Remove files or folders you choose (to the trash by default, previewed first).
    Remove(commands::clean::RemoveArgs),
    /// Find files with identical content.
    Duplicates(commands::finders::DuplicatesArgs),
    /// List the largest files.
    Large(commands::finders::LargeArgs),
    /// List files not used for months (default: in Downloads and Desktop).
    Old(commands::finders::OldArgs),
    /// Show RAM use and the apps using the most memory.
    Memory(commands::memory::MemoryArgs),
    /// Programs that start by themselves: list, disable, enable, stop.
    #[command(subcommand)]
    Startup(commands::startup::StartupCommand),
    /// Manage folders Spacerise must never clean.
    #[command(subcommand)]
    Protect(commands::protect::ProtectCommand),
    /// Show the log of past cleans.
    History(commands::history::HistoryArgs),
    /// Show information about this build of the Spacerise engine.
    Info,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match &cli.command {
        Command::Scan(args) => commands::scan::run(args, cli.json),
        Command::Disks => commands::disks::run(cli.json),
        Command::Rules(args) => commands::rules::run(args, cli.json),
        Command::Analyze(args) => commands::analyze::run(args, cli.json),
        Command::Clean(args) => commands::clean::run_clean(args, cli.json),
        Command::Remove(args) => commands::clean::run_remove(args, cli.json),
        Command::Duplicates(args) => commands::finders::run_duplicates(args, cli.json),
        Command::Large(args) => commands::finders::run_large(args, cli.json),
        Command::Old(args) => commands::finders::run_old(args, cli.json),
        Command::Memory(args) => commands::memory::run(args, cli.json),
        Command::Protect(command) => commands::protect::run(command, cli.json),
        Command::Startup(command) => commands::startup::run(command, cli.json),
        Command::History(args) => commands::history::run(args, cli.json),
        Command::Info => print_info(cli.json),
    }
}

fn print_info(json: bool) -> Result<()> {
    let info = spacerise_core::engine_info();
    if json {
        println!("{}", serde_json::to_string_pretty(&info)?);
    } else {
        println!("Spacerise engine {} ({})", info.version, info.os);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn json_flag_is_global() {
        let cli = Cli::try_parse_from(["spacerise", "info", "--json"]).unwrap();
        assert!(cli.json);
    }
}
