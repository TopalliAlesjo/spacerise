//! `spacerise clean` (Smart Clean categories) and `spacerise remove` (paths you choose).
//!
//! Both always show the exact plan first. Files go to the trash unless `--permanent` is
//! given, and nothing happens without confirmation (or `--yes`).

use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Args;
use serde::Serialize;
use spacerise_core::analyze::Item;
use spacerise_core::clean::journal::Journal;
use spacerise_core::clean::{
    CleanOptions, CleanPlan, CleanReport, Mode, Outcome, PlanSummary, execute, items_for_paths,
};
use spacerise_core::rules::Risk;
use spacerise_core::safety::{Origin, SafetyGuard};
use spacerise_core::scan::CancelToken;

use super::analyze::{AnalyzeArgs, run_analysis};
use crate::output::{StatusLine, count, format_bytes, short_path};

/// Options shared by `clean` and `remove`.
#[derive(Debug, Args, Clone)]
pub struct SafetyArgs {
    /// Show exactly what would be cleaned, and change nothing.
    #[arg(long)]
    pub dry_run: bool,

    /// Delete permanently instead of moving to the trash. Also enables actions that are
    /// always permanent (Docker prune, emptying the trash). Asks you to type "delete".
    #[arg(long)]
    pub permanent: bool,

    /// Do not ask for confirmation.
    #[arg(short = 'y', long)]
    pub yes: bool,

    /// List every file that would be removed.
    #[arg(long)]
    pub list_files: bool,

    /// Also clean items skipped by soft protections (git work, app data, changed or
    /// cloud-only files). System folders, other users, key folders, credentials and
    /// protected folders are never cleaned.
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct CleanArgs {
    #[command(flatten)]
    pub analyze: AnalyzeArgs,

    #[command(flatten)]
    pub safety: SafetyArgs,

    /// Also clean items marked Review.
    #[arg(long)]
    pub include_review: bool,

    /// Also clean items marked Caution (implies --include-review).
    #[arg(long)]
    pub include_caution: bool,
}

#[derive(Debug, Args)]
pub struct RemoveArgs {
    /// Files or folders to remove.
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,

    #[command(flatten)]
    pub safety: SafetyArgs,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonOutput<'a> {
    plan: PlanSummary,
    dry_run: bool,
    report: Option<&'a CleanReport>,
}

pub fn run_clean(args: &CleanArgs, json: bool) -> Result<()> {
    let analysis = run_analysis(&args.analyze, json)?;
    let max_risk = if args.include_caution {
        Risk::Caution
    } else if args.include_review {
        Risk::Review
    } else {
        Risk::Safe
    };
    let items: Vec<Item> = analysis
        .items()
        .filter(|i| i.risk <= max_risk)
        .filter(|i| !i.permanent || args.safety.permanent)
        .cloned()
        .collect();
    let left_out = analysis.items().count() - items.len();
    if left_out > 0 && !json {
        println!(
            "{} item(s) not selected (Review/Caution risk or permanent actions). Use --include-review, --include-caution or --permanent to add them.",
            left_out
        );
        println!();
    }
    run_plan(items, Origin::Rule, &args.safety, json)
}

pub fn run_remove(args: &RemoveArgs, json: bool) -> Result<()> {
    let paths: Vec<PathBuf> = args
        .paths
        .iter()
        .map(std::path::absolute)
        .collect::<std::io::Result<_>>()
        .context("invalid path")?;
    let items = items_for_paths(&paths, &CancelToken::new());
    if items.len() < paths.len() && !json {
        eprintln!("warning: some paths do not exist and were left out");
    }
    run_plan(items, Origin::User, &args.safety, json)
}

fn run_plan(items: Vec<Item>, origin: Origin, safety: &SafetyArgs, json: bool) -> Result<()> {
    let guard = SafetyGuard::for_current_user()?;
    let mut plan = CleanPlan::build(items, origin, &guard);
    if safety.force {
        plan.force(&guard);
    }
    let summary = plan.summary();
    let mode = if safety.dry_run {
        Mode::DryRun
    } else if safety.permanent {
        Mode::Permanent
    } else {
        Mode::Trash
    };

    if !json {
        print_plan(&plan, &summary, mode, safety.list_files)?;
    }
    if plan.is_empty() {
        if json {
            print_json(summary, safety.dry_run, None)?;
        } else {
            println!("Nothing to clean.");
        }
        return Ok(());
    }
    if mode == Mode::DryRun {
        if json {
            print_json(summary, true, None)?;
        } else {
            println!("Dry run: nothing was changed.");
        }
        return Ok(());
    }
    if !safety.yes {
        if json || !std::io::stdin().is_terminal() {
            bail!("refusing to clean without confirmation: add --yes, or --dry-run to preview");
        }
        if !confirm(&summary, mode)? {
            println!("Cancelled. Nothing was changed.");
            return Ok(());
        }
    }

    let options = CleanOptions {
        mode,
        confirm_permanent: safety.permanent,
    };
    let status = StatusLine::new(!json);
    let report = execute(&plan, options, &guard, &CancelToken::new(), |p| {
        status.update(&format!(
            "Cleaning {}/{}… {}",
            p.done + 1,
            p.total,
            short_path(&p.current)
        ));
    });
    status.clear();
    if let Err(e) = Journal::default_location().and_then(|j| j.append("cli", &report)) {
        eprintln!("warning: could not write the clean log: {e}");
    }
    if json {
        print_json(summary, false, Some(&report))?;
    } else {
        print_report(&report);
    }
    Ok(())
}

fn print_json(plan: PlanSummary, dry_run: bool, report: Option<&CleanReport>) -> Result<()> {
    let out = JsonOutput {
        plan,
        dry_run,
        report,
    };
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

fn print_plan(plan: &CleanPlan, summary: &PlanSummary, mode: Mode, list_files: bool) -> Result<()> {
    let action = match mode {
        Mode::DryRun => "would be moved to the trash (dry run)",
        Mode::Trash => "will be moved to the trash",
        Mode::Permanent => "will be DELETED PERMANENTLY",
    };
    if !plan.is_empty() {
        println!("These items {action}:");
        for (index, entry) in plan.entries().iter().enumerate() {
            let item = entry.item();
            let mut note = String::new();
            if entry.is_permanent() {
                note.push_str("  [permanent]");
            }
            if entry.is_forced() {
                note.push_str("  [forced]");
            }
            println!(
                "  {:>9}  {}{note}",
                format_bytes(item.size),
                short_path(&item.label)
            );
            if list_files {
                let (files, truncated) = plan.list_files(index, usize::MAX)?;
                for file in files {
                    println!("               {}", short_path(&file.display().to_string()));
                }
                if truncated {
                    println!("               …");
                }
            }
        }
        println!();
    }
    if !plan.refused().is_empty() {
        println!("Skipped for safety:");
        for refused in plan.refused() {
            println!("  {}  ({})", short_path(&refused.label), refused.message);
        }
        if plan.refused().iter().any(|r| r.overridable) {
            println!("Add --force to clean the items whose protection can be overridden.");
        }
        println!();
    }
    println!(
        "Total: {} items, {}{}",
        count(summary.entries.len() as u64),
        format_bytes(summary.total_bytes),
        if summary.permanent_bytes > 0 {
            format!(" ({} permanent)", format_bytes(summary.permanent_bytes))
        } else {
            String::new()
        }
    );
    Ok(())
}

fn confirm(summary: &PlanSummary, mode: Mode) -> Result<bool> {
    let mut stdout = std::io::stdout();
    let permanent = mode == Mode::Permanent || summary.permanent_bytes > 0;
    if permanent {
        print!(
            "This permanently deletes {} and cannot be undone. Type \"delete\" to continue: ",
            format_bytes(if mode == Mode::Permanent {
                summary.total_bytes
            } else {
                summary.permanent_bytes
            })
        );
    } else {
        print!(
            "Move {} items ({}) to the trash? [y/N] ",
            summary.entries.len(),
            format_bytes(summary.total_bytes)
        );
    }
    stdout.flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    let answer = answer.trim().to_ascii_lowercase();
    Ok(if permanent {
        answer == "delete"
    } else {
        answer == "y" || answer == "yes"
    })
}

fn print_report(report: &CleanReport) {
    println!(
        "Freed {} ({} cleaned, {} skipped, {} failed).",
        format_bytes(report.freed_bytes),
        report.cleaned,
        report.skipped,
        report.failed
    );
    for result in &report.results {
        match &result.outcome {
            Outcome::Failed { error } => {
                println!("  failed:  {}  ({error})", short_path(&result.label));
            }
            Outcome::Skipped { reason } => {
                println!("  skipped: {}  ({reason})", short_path(&result.label));
            }
            Outcome::Trashed | Outcome::Deleted => {}
        }
    }
    if report.mode == Mode::Trash && report.cleaned > 0 {
        println!("Items are in the trash: you can restore them from there.");
    }
}
