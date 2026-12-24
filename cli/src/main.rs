//! Spacerise command-line interface.
//!
//! Exit codes: 0 when the command did what was asked, 1 when it failed (including a clean
//! where something failed or nothing could be cleaned), 2 for wrong arguments.

// `println!` panics when the output is closed (`| head`): use `outln!` and `errln!`.
#![deny(clippy::print_stdout, clippy::print_stderr)]

#[macro_use]
mod output;
mod commands;

use std::process::ExitCode;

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
    /// List installed apps with their size and data, largest first.
    Apps,
    /// Move an app and its data to the trash (macOS), always previewed first.
    Uninstall(commands::apps::UninstallArgs),
    /// Show apps installed, updated, removed or grown, and new startup programs.
    Changes,
    /// Find files with identical content.
    Duplicates(commands::finders::DuplicatesArgs),
    /// List the largest files.
    Large(commands::finders::LargeArgs),
    /// List files not used for months (default: in Downloads and Desktop).
    Old(commands::finders::OldArgs),
    /// List old screenshots on the Desktop, in Pictures and in Downloads.
    Screenshots(commands::finders::ScreenshotsArgs),
    /// List folders with nothing in them (default: in your home folder).
    Empty(commands::empty::EmptyArgs),
    /// Show who a DLL or driver belongs to, and which programs near it use it.
    Inspect(commands::inspect::InspectArgs),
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
    /// Put back what a clean moved to the trash (the last clean, or one from `history`).
    Undo(commands::undo::UndoArgs),
    /// Free the space of a clean: delete for good what it moved to the trash, and nothing else.
    Purge(commands::purge::PurgeArgs),
    /// Show information about this build of the Spacerise engine.
    Info,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    run(&cli).unwrap_or_else(|e| {
        errln!("Error: {}", output::safe_lines(&error_text(&e)));
        ExitCode::FAILURE
    })
}

/// An error and its causes on one line, leaving out causes that a message already includes.
fn error_text(error: &anyhow::Error) -> String {
    let mut text = String::new();
    for cause in error.chain().map(ToString::to_string) {
        if text.is_empty() {
            text = cause;
        } else if !text.contains(&cause) {
            text = format!("{text}: {cause}");
        }
    }
    text
}

fn run(cli: &Cli) -> Result<ExitCode> {
    match &cli.command {
        Command::Clean(args) => return commands::clean::run_clean(args, cli.json),
        Command::Remove(args) => return commands::clean::run_remove(args, cli.json),
        Command::Undo(args) => return commands::undo::run(args, cli.json),
        Command::Purge(args) => return commands::purge::run(args, cli.json),
        Command::Uninstall(args) => return commands::apps::run_uninstall(args, cli.json),
        Command::Apps => commands::apps::run_list(cli.json),
        Command::Changes => commands::changes::run(cli.json),
        Command::Scan(args) => commands::scan::run(args, cli.json),
        Command::Disks => commands::disks::run(cli.json),
        Command::Rules(args) => commands::rules::run(args, cli.json),
        Command::Analyze(args) => commands::analyze::run(args, cli.json),
        Command::Duplicates(args) => commands::finders::run_duplicates(args, cli.json),
        Command::Large(args) => commands::finders::run_large(args, cli.json),
        Command::Old(args) => commands::finders::run_old(args, cli.json),
        Command::Screenshots(args) => commands::finders::run_screenshots(args, cli.json),
        Command::Empty(args) => commands::empty::run(args, cli.json),
        Command::Inspect(args) => commands::inspect::run(args, cli.json),
        Command::Memory(args) => commands::memory::run(args, cli.json),
        Command::Protect(command) => commands::protect::run(command, cli.json),
        Command::Startup(command) => commands::startup::run(command, cli.json),
        Command::History(args) => commands::history::run(args, cli.json),
        Command::Info => print_info(cli.json),
    }?;
    Ok(ExitCode::SUCCESS)
}

fn print_info(json: bool) -> Result<()> {
    let info = spacerise_core::engine_info();
    if json {
        outln!("{}", serde_json::to_string_pretty(&info)?);
    } else {
        outln!("Spacerise engine {} ({})", info.version, info.os);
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
    fn errors_name_each_cause_once() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "no such file");
        let error =
            anyhow::Error::new(spacerise_core::Error::io("/x", io)).context("could not scan /x");
        assert_eq!(
            error_text(&error),
            "could not scan /x: I/O error at /x: no such file"
        );
    }

    #[test]
    fn json_flag_is_global() {
        let cli = Cli::try_parse_from(["spacerise", "info", "--json"]).unwrap();
        assert!(cli.json);
    }
}
