//! `spacerise rules`: list the cleaning rules for this OS.

use anyhow::Result;
use clap::Args;
use serde::Serialize;
use spacerise_core::rules::{Category, Rule, RuleSet, user_rules_dir};

use crate::output::{safe, safe_lines};

#[derive(Debug, Args)]
pub struct RulesArgs {
    /// Show where rule files are loaded from.
    #[arg(long)]
    pub paths: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RulesReport<'a> {
    rules: &'a [Rule],
    warnings: &'a [String],
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    user_rules_dir: Option<std::path::PathBuf>,
}

pub fn run(args: &RulesArgs, json: bool) -> Result<()> {
    let set = RuleSet::load_default();
    if json {
        let report = RulesReport {
            rules: &set.rules,
            warnings: &set.warnings,
            user_rules_dir: user_rules_dir(),
        };
        outln!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    if args.paths {
        outln!("Bundled rules: built into Spacerise (core/rules/*.toml in the source).");
        match user_rules_dir() {
            Some(dir) => outln!("Your own rules: {}/*.toml", dir.display()),
            None => outln!("Your own rules: no config folder on this system."),
        }
        outln!();
    }
    for category in Category::ALL {
        let rules: Vec<&Rule> = set
            .rules
            .iter()
            .filter(|r| r.category == category)
            .collect();
        if rules.is_empty() {
            continue;
        }
        outln!("{} [{}]", category.label(), category.id());
        for rule in rules {
            outln!(
                "  {:<8} {:<32} {}",
                rule.risk.label(),
                safe(&rule.id),
                safe(&rule.name)
            );
        }
        outln!();
    }
    for warning in &set.warnings {
        errln!("warning: {}", safe_lines(warning));
    }
    outln!(
        "Use a category id, a rule id or a short name with `spacerise analyze` and `spacerise clean`,"
    );
    outln!("for example: spacerise clean --category node_modules --dry-run");
    Ok(())
}
