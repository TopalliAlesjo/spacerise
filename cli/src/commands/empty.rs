//! `spacerise empty`: folders with nothing in them. It only reports; use
//! `spacerise remove <paths>` to clean what it finds (previewed, to the trash).

use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use spacerise_core::finders::empty::{EmptyOptions, find_empty};
use spacerise_core::scan::CancelToken;

use super::folder;
use crate::output::{StatusLine, count, date_time, plural, short_path};

#[derive(Debug, Args)]
pub struct EmptyArgs {
    /// Folder to search (default: your home folder).
    pub path: Option<PathBuf>,
}

pub fn run(args: &EmptyArgs, json: bool) -> Result<()> {
    let root = args.path.as_deref().map(folder).transpose()?;
    let options = EmptyOptions::detect(root)?;
    let status = StatusLine::new(!json);
    let result = find_empty(&options, &CancelToken::new(), |n| {
        status.update(&format!("Searching… {} folders", count(n)));
    });
    status.clear();
    let result = result?;
    if json {
        outln!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }
    let root = short_path(&result.root.display().to_string());
    if result.folders.is_empty() {
        outln!("No empty folders in {root}.");
        return Ok(());
    }
    outln!("Empty folders in {root}:");
    for found in &result.folders {
        let when = found.modified.map(date_time).unwrap_or_default();
        let inside = if found.folders == 0 {
            String::new()
        } else {
            format!(
                "  (and {} inside)",
                plural(found.folders, "folder", "folders")
            )
        };
        outln!(
            "  {:<10}  {}{inside}",
            when.get(..10).unwrap_or(&when),
            short_path(&found.path.display().to_string())
        );
    }
    outln!();
    let more = if result.truncated { " or more" } else { "" };
    outln!(
        "{}{more}. They take almost no space: removing them only tidies up.",
        plural(result.folders.len() as u64, "empty folder", "empty folders")
    );
    outln!("To remove some: spacerise remove <path>... (previewed, moved to the trash)");
    Ok(())
}
