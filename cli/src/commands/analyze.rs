//! `spacerise analyze`: what Smart Clean could free, by category. Deletes nothing.

use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::Args;
use spacerise_core::analyze::{Analysis, AnalyzeOptions, Finding, analyze};
use spacerise_core::rules::{Category, Rule, RuleSet, select_rules};
use spacerise_core::scan::CancelToken;

use super::verify;
use crate::output::{StatusLine, count, format_bytes, plural, safe, safe_lines, short_path};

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

fn analyze_options(args: &AnalyzeArgs) -> Result<AnalyzeOptions> {
    let mut options = AnalyzeOptions::detect();
    if !args.roots.is_empty() {
        options.project_roots = super::folders(&args.roots)?;
    }
    options.providers = !args.no_providers;
    Ok(options)
}

/// The rules chosen with `--category`; an unknown name suggests the closest ones.
fn chosen_rules(rules: &[Rule], names: &[String]) -> Result<Vec<Rule>> {
    for name in names {
        if select_rules(rules, std::slice::from_ref(name)).is_err() {
            let close = close_names(rules, name);
            let hint = if close.is_empty() {
                "see `spacerise rules`".to_string()
            } else {
                format!("did you mean {}? See `spacerise rules`", close.join(", "))
            };
            bail!("no rule or category is called {name:?} ({hint})");
        }
    }
    Ok(select_rules(rules, names)?)
}

/// Category ids and short rule names that look like `name`, closest first.
fn close_names(rules: &[Rule], name: &str) -> Vec<String> {
    let wanted = name.trim().to_ascii_lowercase().replace(['_', ' '], "-");
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut close: Vec<(usize, &str)> = Category::ALL
        .iter()
        .map(|c| c.id())
        .chain(rules.iter().map(|r| {
            r.id.split_once('.')
                .map_or(r.id.as_str(), |(_, short)| short)
        }))
        .filter_map(|known| {
            let distance = edit_distance(&wanted, known);
            let part = wanted.len() >= 3 && known.contains(&wanted);
            (part || distance <= (wanted.len() / 3).max(1)).then_some((distance, known))
        })
        .collect();
    close.sort_unstable();
    close.dedup();
    close.truncate(3);
    close.into_iter().map(|(_, n)| n.to_string()).collect()
}

/// Levenshtein distance: how many letters to add, remove or change.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let change = diagonal + usize::from(ca != *cb);
            diagonal = row[j + 1];
            row[j + 1] = change.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}

/// `[2/5] npm cache…`: the step being done, never past the last one.
fn step_text(done: usize, total: usize, step: &str) -> String {
    if done >= total {
        return format!("{step}…");
    }
    format!("[{}/{total}] {step}…", done + 1)
}

/// Items left out as (modified recently, protected).
type Skipped = (usize, usize);

/// "3 modified recently, 1 protected", or `None` when nothing was left out.
fn skipped_text((recent, protected): Skipped) -> Option<String> {
    let mut parts = Vec::new();
    if recent > 0 {
        parts.push(format!("{} modified recently", count(recent as u64)));
    }
    if protected > 0 {
        parts.push(format!("{} protected", count(protected as u64)));
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// Says that nothing was found and, when items were left out, how many and why.
pub fn print_nothing_found(analysis: &Analysis) {
    match skipped_text((analysis.skipped_recent, analysis.skipped_protected)) {
        Some(text) => {
            outln!("Nothing to clean right now. Left out: {text}.");
            outln!(
                "Recently modified items are offered once they are older; protected ones are never offered."
            );
        }
        None => outln!("Nothing to clean was found."),
    }
}

/// Runs the analysis with a status line; shared with `clean`.
pub fn run_analysis(args: &AnalyzeArgs, json: bool) -> Result<Analysis> {
    let set = RuleSet::load_default();
    for warning in &set.warnings {
        errln!("warning: {}", safe_lines(warning));
    }
    let rules = chosen_rules(&set.rules, &args.categories)?;
    let options = analyze_options(args)?;
    let status = StatusLine::new(!json);
    let result = analyze(&rules, &options, &CancelToken::new(), |p| {
        if p.folders > 0 {
            status.update(&format!("{}… {} folders", p.step, count(p.folders)));
        } else {
            status.update(&step_text(p.done, p.total, &p.step));
        }
    });
    status.clear();
    Ok(result?)
}

pub fn run(args: &AnalyzeArgs, json: bool) -> Result<()> {
    let analysis = run_analysis(args, json)?;
    if json {
        outln!("{}", serde_json::to_string_pretty(&analysis)?);
        return Ok(());
    }
    let to_verify = verify::from_analysis(&analysis);
    if analysis.findings.iter().any(has_content) {
        print_findings(&analysis, args.all);
        verify::print_section(&to_verify, args.all);
        outln!(
            "Total: {} can be freed. Nothing was deleted. Run `spacerise clean --category <name>` to clean.",
            format_bytes(analysis.total())
        );
    } else {
        print_nothing_found(&analysis);
        if !to_verify.is_empty() {
            outln!();
        }
        verify::print_section(&to_verify, args.all);
    }
    Ok(())
}

/// Whether a finding has items or an error to show, not only things to verify.
fn has_content(finding: &Finding) -> bool {
    !finding.items.is_empty() || finding.error.is_some()
}

fn print_findings(analysis: &Analysis, all: bool) {
    for category in Category::ALL {
        let mut findings: Vec<_> = analysis
            .findings
            .iter()
            .filter(|f| f.rule.category == category && has_content(f))
            .collect();
        findings.sort_by_key(|f| std::cmp::Reverse(f.size));
        if findings.is_empty() {
            continue;
        }
        let size: u64 = findings.iter().map(|f| f.size).sum();
        outln!("{}  {}", category.label(), format_bytes(size));
        for finding in findings {
            let rule = &finding.rule;
            outln!(
                "  {:>9}  {:<8} {}  ({})",
                format_bytes(finding.size),
                rule.risk.label(),
                safe(&rule.name),
                plural(finding.items.len() as u64, "item", "items")
            );
            if let Some(error) = &finding.error {
                outln!("             ! {}", safe(error));
            }
            if let Some(text) = skipped_text((finding.skipped_recent, finding.skipped_protected)) {
                outln!("             left out: {text}");
            }
            let shown = if all { finding.items.len() } else { 3 };
            for item in finding.items.iter().take(shown) {
                let permanent = if item.permanent { "  [permanent]" } else { "" };
                outln!(
                    "             {:>9}  {}{permanent}",
                    format_bytes(item.size),
                    short_path(&item.label)
                );
            }
            if finding.items.len() > shown {
                outln!(
                    "             … {} more (use --all)",
                    finding.items.len() - shown
                );
            }
        }
        outln!();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_names_suggest_close_ones() {
        let rules = RuleSet::load_default().rules;
        for typo in ["node_module", "node", "nodemodules", "NODE-MODULSE"] {
            let close = close_names(&rules, typo);
            assert!(
                close.contains(&"node-modules".to_string()),
                "{typo}: {close:?}"
            );
        }
        assert!(close_names(&rules, "dev-artefacts").contains(&"dev-artifacts".to_string()));
        assert!(close_names(&rules, "qqqqqqqq").is_empty());
        let err = chosen_rules(&rules, &["node_module".into()]).unwrap_err();
        assert!(
            err.to_string().contains("did you mean node-modules"),
            "{err}"
        );
        assert!(chosen_rules(&rules, &["node_modules".into()]).is_ok());
    }

    #[test]
    fn steps_never_pass_the_total() {
        assert_eq!(step_text(0, 2, "npm"), "[1/2] npm…");
        assert_eq!(step_text(2, 2, "Done"), "Done…");
    }

    #[test]
    fn left_out_items_are_described() {
        assert_eq!(skipped_text((0, 0)), None);
        assert_eq!(skipped_text((2, 0)).unwrap(), "2 modified recently");
        assert_eq!(
            skipped_text((2, 1)).unwrap(),
            "2 modified recently, 1 protected"
        );
    }
}
