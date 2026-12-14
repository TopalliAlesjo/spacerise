//! `spacerise analyze`: what Smart Clean could free, by category. Deletes nothing.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;
use spacerise_core::analyze::{Analysis, AnalyzeOptions, analyze};
use spacerise_core::rules::{Category, RuleSet, select_rules};
use spacerise_core::scan::CancelToken;

use crate::output::{StatusLine, count, format_bytes, short_path};

#[derive(Debug, Args, Clone)]
pub struct AnalyzeArgs {
    /// Category id, rule id or short name (repeatable). Default: all rules.
    #[arg(short, long = "category", value_name = "NAME")]
    pub categories: Vec<String>,

    /// Folder to search for developer artifacts (repeatable). Default: your home folder.
    #[arg(long = "root", value_name = "PATH")]
    pub roots: Vec<PathBuf>,

    /// Skip Docker, trash and simulator checks.
    #[arg(long)]
    pub no_providers: bool,

    /// List every item, not just the largest ones.
    #[arg(long)]
    pub all: bool,
}

/// Runs the analysis with a status line; shared with `clean`.
pub fn run_analysis(args: &AnalyzeArgs, json: bool) -> Result<Analysis> {
    let set = RuleSet::load_default();
    for warning in &set.warnings {
        eprintln!("warning: {warning}");
    }
    let rules = select_rules(&set.rules, &args.categories)?;
    let mut options = AnalyzeOptions::detect();
    if !args.roots.is_empty() {
        options.project_roots = args
            .roots
            .iter()
            .map(std::path::absolute)
            .collect::<std::io::Result<_>>()
            .context("invalid --root")?;
    }
    options.providers = !args.no_providers;
    let status = StatusLine::new(!json);
    let result = analyze(&rules, &options, &CancelToken::new(), |p| {
        if p.folders > 0 {
            status.update(&format!("{}… {} folders", p.step, count(p.folders)));
        } else {
            status.update(&format!("[{}/{}] {}…", p.done + 1, p.total.max(1), p.step));
        }
    });
    status.clear();
    Ok(result?)
}

pub fn run(args: &AnalyzeArgs, json: bool) -> Result<()> {
    let analysis = run_analysis(args, json)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&analysis)?);
        return Ok(());
    }
    print_analysis(&analysis, args.all);
    Ok(())
}

pub fn print_analysis(analysis: &Analysis, all: bool) {
    if analysis.findings.is_empty() {
        println!("Nothing to clean was found.");
        return;
    }
    for category in Category::ALL {
        let mut findings: Vec<_> = analysis
            .findings
            .iter()
            .filter(|f| f.rule.category == category)
            .collect();
        findings.sort_by_key(|f| std::cmp::Reverse(f.size));
        if findings.is_empty() {
            continue;
        }
        let size: u64 = findings.iter().map(|f| f.size).sum();
        println!("{}  {}", category.label(), format_bytes(size));
        for finding in findings {
            let rule = &finding.rule;
            println!(
                "  {:>9}  {:<8} {}  ({} item{})",
                format_bytes(finding.size),
                rule.risk.label(),
                rule.name,
                finding.items.len(),
                if finding.items.len() == 1 { "" } else { "s" }
            );
            if let Some(error) = &finding.error {
                println!("             ! {error}");
            }
            let shown = if all { finding.items.len() } else { 3 };
            for item in finding.items.iter().take(shown) {
                let permanent = if item.permanent { "  [permanent]" } else { "" };
                println!(
                    "             {:>9}  {}{permanent}",
                    format_bytes(item.size),
                    short_path(&item.label)
                );
            }
            if finding.items.len() > shown {
                println!(
                    "             … {} more (use --all)",
                    finding.items.len() - shown
                );
            }
        }
        println!();
    }
    println!(
        "Total: {} can be freed. Nothing was deleted. Run `spacerise clean --category <name>` to clean.",
        format_bytes(analysis.total())
    );
}
