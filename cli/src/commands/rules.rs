//! `spacerise rules`: list the cleaning rules for this OS.

use anyhow::Result;
use clap::Args;
use serde::Serialize;
use spacerise_core::rules::{Category, Rule, RuleSet, user_rules_dir};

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
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    if args.paths {
        println!("Bundled rules: built into Spacerise (core/rules/*.toml in the source).");
        match user_rules_dir() {
            Some(dir) => println!("Your own rules: {}/*.toml", dir.display()),
            None => println!("Your own rules: no config folder on this system."),
        }
        println!();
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
        println!("{} [{}]", category.label(), category.id());
        for rule in rules {
            println!("  {:<8} {:<32} {}", rule.risk.label(), rule.id, rule.name);
        }
        println!();
    }
    for warning in &set.warnings {
        eprintln!("warning: {warning}");
    }
    println!(
        "Use a category id, a rule id or a short name with `spacerise analyze` and `spacerise clean`,"
    );
    println!("for example: spacerise clean --category node_modules --dry-run");
    Ok(())
}
