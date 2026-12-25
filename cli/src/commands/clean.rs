//! `spacerise clean` (Smart Clean categories) and `spacerise remove` (paths you choose).
//!
//! Both always show the exact plan first. Files go to the trash unless `--permanent` is
//! given, and nothing happens without confirmation (or `--yes`).

use std::io::{BufRead, ErrorKind, IsTerminal};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::Args;
use serde::Serialize;
use spacerise_core::analyze::Item;
use spacerise_core::clean::journal::Journal;
use spacerise_core::clean::{
    CleanOptions, CleanPlan, CleanProgress, CleanReport, Mode, Outcome, PlanSummary,
    execute_logged, items_for_paths,
};
use spacerise_core::rules::Risk;
use spacerise_core::safety::{Origin, SafetyGuard};
use spacerise_core::scan::CancelToken;
use spacerise_core::settings::{normalize_path, resolve_dots, same_entry};

use super::analyze::{AnalyzeArgs, print_nothing_found, run_analysis};
use super::verify;
use crate::output::{
    StatusLine, count, flush, format_bytes, on_closed_output, plural, safe, short_path,
};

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
    /// cloud-only files). System folders, other users, key folders, credentials, DLLs and
    /// drivers, and protected folders are never cleaned.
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
    /// Whether this deletes for good instead of using the trash.
    permanent: bool,
    /// Paths given to `remove` that do not exist or cannot be read.
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    missing: &'a [PathBuf],
    /// Categories that could not be checked, such as Docker when it is not running.
    errors: &'a [RuleError],
    /// DLLs, drivers and folders that hold some: never cleaned, for the user to check.
    to_verify: &'a [verify::Row],
    report: Option<&'a CleanReport>,
}

/// A cleaning rule that could not find out what there is to clean.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RuleError {
    rule_id: String,
    name: String,
    error: String,
}

/// What was asked for and cannot be cleaned, known before there is a plan.
#[derive(Default)]
pub(super) struct Problems<'a> {
    missing: &'a [PathBuf],
    errors: &'a [RuleError],
    /// Whether the user chose the categories, so that an error in one is a failure.
    requested: bool,
}

impl Problems<'_> {
    /// Whether it is a failure when nothing can be cleaned.
    fn fail(&self) -> bool {
        !self.missing.is_empty() || (self.requested && !self.errors.is_empty())
    }
}

pub fn run_clean(args: &CleanArgs, json: bool) -> Result<ExitCode> {
    expect_preview(&args.safety);
    let analysis = run_analysis(&args.analyze, json)?;
    let max_risk = if args.include_caution {
        Risk::Caution
    } else if args.include_review {
        Risk::Review
    } else {
        Risk::Safe
    };
    let (chosen, left_out): (Vec<Item>, Vec<Item>) = analysis
        .items()
        .cloned()
        .partition(|i| i.risk <= max_risk && (!i.permanent || args.safety.permanent));
    let to_verify = verify::from_analysis(&analysis);
    let errors: Vec<RuleError> = analysis
        .findings
        .iter()
        .filter_map(|f| {
            Some(RuleError {
                rule_id: f.rule.id.clone(),
                name: f.rule.name.clone(),
                error: f.error.clone()?,
            })
        })
        .collect();
    let problems = Problems {
        missing: &[],
        errors: &errors,
        requested: !args.analyze.categories.is_empty(),
    };
    if !json {
        for error in &errors {
            outln!("{}: {}", safe(&error.name), safe(&error.error));
        }
        if chosen.is_empty() && left_out.is_empty() {
            print_nothing_found(&analysis);
            if !to_verify.is_empty() {
                outln!();
            }
            verify::print_section(&to_verify, args.analyze.all);
            return Ok(exit_code(problems.fail()));
        }
        print_left_out(
            &left_out,
            max_risk,
            args.safety.permanent,
            chosen.is_empty(),
        );
    }
    let all = json || args.analyze.all;
    run_plan(
        Request {
            items: chosen,
            problems,
            to_verify,
            all,
            origin: Origin::Rule,
        },
        &args.safety,
        json,
    )
}

/// Until a real clean starts, output nobody reads means a preview nobody saw: that ends the
/// program with an error, before anything is changed.
pub(super) fn expect_preview(safety: &SafetyArgs) {
    on_closed_output(u8::from(!safety.dry_run));
}

/// Says which items were not selected and which option adds them.
fn print_left_out(items: &[Item], max_risk: Risk, permanent: bool, nothing_chosen: bool) {
    if items.is_empty() {
        return;
    }
    outln!(
        "{}{} not selected:",
        if nothing_chosen {
            "Nothing is selected by default here. "
        } else {
            ""
        },
        plural(items.len() as u64, "item", "items")
    );
    for risk in [Risk::Safe, Risk::Review, Risk::Caution] {
        for needs_permanent in [false, true] {
            let group: Vec<&Item> = items
                .iter()
                .filter(|i| i.risk == risk && (i.permanent && !permanent) == needs_permanent)
                .collect();
            if group.is_empty() {
                continue;
            }
            let mut options = Vec::new();
            if risk > max_risk {
                options.push(if risk == Risk::Caution {
                    "--include-caution"
                } else {
                    "--include-review"
                });
            }
            if needs_permanent {
                options.push("--permanent");
            }
            outln!(
                "  {:>9}  {} {}: add {}",
                format_bytes(group.iter().map(|i| i.size).sum()),
                count(group.len() as u64),
                risk.label(),
                options.join(" ")
            );
        }
    }
    outln!();
}

pub fn run_remove(args: &RemoveArgs, json: bool) -> Result<ExitCode> {
    expect_preview(&args.safety);
    let (paths, mut missing) = resolve_paths(&args.paths)?;
    let items = items_for_paths(&paths, &CancelToken::new());
    // Paths that exist but could not be measured are not silently dropped either.
    missing.extend(
        paths
            .into_iter()
            .filter(|p| !items.iter().any(|i| i.path() == Some(p))),
    );
    if !json {
        for path in &missing {
            let problem = match std::fs::symlink_metadata(path) {
                Err(e) if e.kind() == ErrorKind::NotFound => "does not exist".to_string(),
                Err(e) => format!("cannot be read: {e}"),
                Ok(_) => "cannot be read".to_string(),
            };
            errln!(
                "warning: {} {problem}",
                short_path(&path.display().to_string())
            );
        }
    }
    run_plan(
        Request {
            items,
            problems: Problems {
                missing: &missing,
                ..Problems::default()
            },
            to_verify: Vec::new(),
            all: true,
            origin: Origin::User,
        },
        &args.safety,
        json,
    )
}

/// What `clean` or `remove` wants to clean, and what it already knows it will not.
struct Request<'a> {
    items: Vec<Item>,
    problems: Problems<'a>,
    /// Found by the analysis; what the plan refuses for the same reason is added.
    to_verify: Vec<verify::Row>,
    /// Whether to list everything to verify, however long.
    all: bool,
    origin: Origin,
}

/// Turns the paths the user typed into absolute ones without `..` or a trailing separator
/// (so `link/` is the link, never its target), each file or folder once. Returns the paths
/// that exist and those that do not.
fn resolve_paths(given: &[PathBuf]) -> Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let mut found: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut missing = Vec::new();
    for path in given {
        let path: PathBuf = std::path::absolute(path)
            .with_context(|| format!("invalid path {:?}", path.display().to_string()))?
            .components()
            .collect();
        // Asked before resolving `..`, so `missing/../x` is missing, as for any other tool.
        if std::fs::symlink_metadata(&path).is_err() {
            missing.push(path);
            continue;
        }
        let path = resolve_dots(&path);
        let location = normalize_path(&path);
        if !found.iter().any(|(_, other)| same_entry(other, &location)) {
            found.push((path, location));
        }
    }
    // Something inside another chosen folder goes with it, even through another name.
    let locations: Vec<PathBuf> = found.iter().map(|(_, l)| l.clone()).collect();
    let paths = found
        .into_iter()
        .filter(|(_, l)| !locations.iter().any(|o| o != l && l.starts_with(o)))
        .map(|(path, _)| path)
        .collect();
    Ok((paths, missing))
}

fn run_plan(request: Request, safety: &SafetyArgs, json: bool) -> Result<ExitCode> {
    let Request {
        items,
        problems,
        to_verify,
        all,
        origin,
    } = request;
    let guard = SafetyGuard::for_current_user()?;
    let mut plan = CleanPlan::build(items, origin, &guard);
    if safety.force {
        plan.force(&guard);
    }
    run_prepared(plan, &guard, &problems, to_verify, all, safety, json)
}

/// Shows a plan, asks, and carries it out.
pub(super) fn run_prepared(
    plan: CleanPlan,
    guard: &SafetyGuard,
    problems: &Problems,
    mut to_verify: Vec<verify::Row>,
    all: bool,
    safety: &SafetyArgs,
    json: bool,
) -> Result<ExitCode> {
    let summary = plan.summary();
    to_verify.extend(verify::from_refused(plan.refused()));
    let print_json = |report: Option<&CleanReport>| {
        print_json(&JsonOutput {
            plan: summary.clone(),
            dry_run: safety.dry_run,
            permanent: safety.permanent,
            missing: problems.missing,
            errors: problems.errors,
            to_verify: &to_verify,
            report,
        })
    };

    if !json {
        print_plan(&plan, safety)?;
        verify::print_section(&to_verify, all);
        print_total(&summary, safety);
    }
    if plan.is_empty() {
        if json {
            print_json(None)?;
        } else {
            outln!("Nothing to clean.");
        }
        // Fine when there was nothing to do, a failure when nothing asked for can be done.
        let failed = !plan.refused().is_empty() || problems.fail();
        return Ok(exit_code(failed));
    }
    if safety.dry_run {
        if json {
            print_json(None)?;
        } else {
            outln!("Dry run: nothing was changed.");
        }
        return Ok(ExitCode::SUCCESS);
    }
    if !safety.yes {
        if json || !std::io::stdin().is_terminal() {
            bail!("refusing to clean without confirmation: add --yes, or --dry-run to preview");
        }
        if !confirm(&summary, safety.permanent)? {
            outln!("Cancelled. Nothing was changed.");
            return Ok(ExitCode::SUCCESS);
        }
    }
    flush();

    let options = CleanOptions {
        mode: if safety.permanent {
            Mode::Permanent
        } else {
            Mode::Trash
        },
        confirm_permanent: safety.permanent,
    };
    let status = StatusLine::new(!json);
    let show = |p: &CleanProgress| {
        if p.done < p.total {
            status.update(&format!(
                "Cleaning {}/{}… {}",
                p.done + 1,
                p.total,
                short_path(&p.current)
            ));
        }
    };
    let journal = Journal::default_location();
    let cancel = CancelToken::new();
    let (report, logged) = execute_logged(&plan, options, guard, &cancel, journal, "cli", show);
    status.clear();
    let failed = report.failed > 0 || report.cleaned == 0;
    // The clean is done: from here a closed output only hides the report.
    on_closed_output(u8::from(failed));
    if let Err(e) = logged {
        errln!(
            "warning: could not write the clean log: {}",
            safe(&e.to_string())
        );
    }
    if json {
        print_json(Some(&report))?;
    } else {
        print_report(&report);
    }
    Ok(exit_code(failed))
}

fn exit_code(failed: bool) -> ExitCode {
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn print_json(out: &JsonOutput) -> Result<()> {
    outln!("{}", serde_json::to_string_pretty(out)?);
    Ok(())
}

/// What happens to the items, for the title of the preview.
fn action_text(dry_run: bool, permanent: bool) -> &'static str {
    match (dry_run, permanent) {
        (true, false) => "would be moved to the trash (dry run)",
        (true, true) => "would be DELETED PERMANENTLY (dry run)",
        (false, false) => "will be moved to the trash",
        (false, true) => "will be DELETED PERMANENTLY",
    }
}

fn print_plan(plan: &CleanPlan, safety: &SafetyArgs) -> Result<()> {
    let action = action_text(safety.dry_run, safety.permanent);
    if !plan.is_empty() {
        outln!("These items {action}:");
        for (index, entry) in plan.entries().iter().enumerate() {
            let item = entry.item();
            let mut note = String::new();
            if entry.is_permanent() {
                note.push_str("  [permanent]");
            }
            if entry.is_forced() {
                note.push_str("  [forced]");
            }
            outln!(
                "  {:>9}  {}{note}",
                format_bytes(item.size),
                short_path(&item.label)
            );
            if safety.list_files {
                let (files, truncated) = plan.list_files(index, usize::MAX)?;
                for file in files {
                    outln!("               {}", short_path(&file.display().to_string()));
                }
                if truncated {
                    outln!("               …");
                }
            }
        }
        outln!();
    }
    // DLLs have a section of their own.
    let skipped: Vec<_> = plan
        .refused()
        .iter()
        .filter(|r| r.verify.is_none())
        .collect();
    if !skipped.is_empty() {
        outln!("Skipped for safety:");
        for refused in &skipped {
            outln!(
                "  {}  ({})",
                short_path(&refused.label),
                safe(&refused.message)
            );
        }
        if skipped.iter().any(|r| r.overridable) {
            outln!("Add --force to clean the items whose protection can be overridden.");
        }
        outln!();
    }
    Ok(())
}

fn print_total(summary: &PlanSummary, safety: &SafetyArgs) {
    outln!(
        "Total: {}, {}{}",
        plural(summary.entries.len() as u64, "item", "items"),
        format_bytes(summary.total_bytes),
        if summary.permanent_bytes > 0 && !safety.permanent {
            format!(" ({} permanent)", format_bytes(summary.permanent_bytes))
        } else {
            String::new()
        }
    );
}

fn confirm(summary: &PlanSummary, permanent: bool) -> Result<bool> {
    let permanent_bytes = if permanent {
        summary.total_bytes
    } else {
        summary.permanent_bytes
    };
    let permanent = permanent || permanent_bytes > 0;
    if permanent {
        out!(
            "This permanently deletes {} and cannot be undone. Type \"delete\" to continue: ",
            format_bytes(permanent_bytes)
        );
    } else {
        out!(
            "Move {} ({}) to the trash? [y/N] ",
            plural(summary.entries.len() as u64, "item", "items"),
            format_bytes(summary.total_bytes)
        );
    }
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    let answer = answer.trim().to_ascii_lowercase();
    Ok(if permanent {
        answer == "delete"
    } else {
        answer == "y" || answer == "yes"
    })
}

/// First line of the report. Moving to the trash frees nothing yet, so it does not say so.
fn report_title(report: &CleanReport) -> String {
    let size = format_bytes(report.freed_bytes);
    let counts = format!(
        "({} cleaned, {} skipped, {} failed)",
        report.cleaned, report.skipped, report.failed
    );
    if report.cleaned == 0 && report.freed_bytes > 0 {
        // A deletion that ended early: something is gone for good.
        format!("Stopped early: freed {size} {counts}.")
    } else if report.cleaned == 0 {
        format!("Nothing was cleaned {counts}.")
    } else if report.mode == Mode::Trash {
        format!("Moved {size} to the trash {counts}.")
    } else {
        format!("Freed {size} {counts}.")
    }
}

fn print_report(report: &CleanReport) {
    outln!("{}", report_title(report));
    for result in &report.results {
        match &result.outcome {
            Outcome::Failed { error } => {
                outln!(
                    "  failed:  {}  ({})",
                    short_path(&result.label),
                    safe(error)
                );
            }
            Outcome::Skipped { reason } => {
                outln!(
                    "  skipped: {}  ({})",
                    short_path(&result.label),
                    safe(reason)
                );
            }
            Outcome::Trashed | Outcome::Deleted => {}
        }
    }
    if report.mode == Mode::Trash && report.cleaned > 0 {
        outln!("The space is freed when you empty the trash; until then you can restore them.");
        if let Some(id) = &report.id {
            outln!("Undo: spacerise undo {id}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(mode: Mode, cleaned: usize) -> CleanReport {
        CleanReport {
            id: None,
            mode,
            started_at: 0,
            duration_ms: 0,
            freed_bytes: 2_000,
            cleaned,
            skipped: 0,
            failed: 0,
            results: Vec::new(),
        }
    }

    #[test]
    fn only_permanent_cleans_say_freed() {
        assert_eq!(
            report_title(&report(Mode::Trash, 1)),
            "Moved 2.0 kB to the trash (1 cleaned, 0 skipped, 0 failed)."
        );
        assert!(report_title(&report(Mode::Permanent, 1)).starts_with("Freed 2.0 kB"));
        let nothing = CleanReport {
            freed_bytes: 0,
            ..report(Mode::Trash, 0)
        };
        assert!(report_title(&nothing).starts_with("Nothing was cleaned"));
        // A partial deletion is not "nothing".
        assert!(report_title(&report(Mode::Permanent, 0)).starts_with("Stopped early: freed 2.0"));
    }

    #[test]
    fn previews_say_what_would_really_happen() {
        assert!(action_text(true, true).contains("PERMANENTLY"));
        assert!(action_text(true, false).contains("trash"));
    }
}
