//! `spacerise protect`: folders Spacerise must never clean.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Subcommand;
use serde::Serialize;
use spacerise_core::settings::{Settings, settings_path};

use crate::output::{safe, short_path};

#[derive(Debug, Subcommand)]
pub enum ProtectCommand {
    /// Never clean this folder (or file), anything inside it, or any folder containing it.
    Add {
        /// Folder or file to protect.
        path: PathBuf,
    },
    /// Stop protecting a folder.
    Remove {
        /// Folder or file to stop protecting.
        path: PathBuf,
    },
    /// List protected folders.
    List,
}

/// Result of `protect add` and `protect remove` with `--json`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonChange<'a> {
    path: &'a Path,
    /// Whether the list changed (`false`: already protected, or was not protected).
    changed: bool,
    /// Whether the path exists now.
    exists: bool,
    /// The whole list after the change.
    protected: &'a [PathBuf],
}

pub fn run(command: &ProtectCommand, json: bool) -> Result<()> {
    let mut settings = Settings::load().context("could not read Spacerise's settings")?;
    let (path, add) = match command {
        ProtectCommand::Add { path } => (path, true),
        ProtectCommand::Remove { path } => (path, false),
        ProtectCommand::List => return list(&settings, json),
    };
    let path = std::path::absolute(path).context("invalid path")?;
    let exists = std::fs::symlink_metadata(&path).is_ok();
    let shown = short_path(&path.display().to_string());
    let changed = if add {
        settings.protect(&path)?
    } else {
        settings.unprotect(&path)
    };
    if changed {
        settings.save()?;
    }
    if add && !exists {
        errln!("warning: {shown} does not exist (yet): check the spelling");
    }
    if !add
        && changed
        && let Some(entry) = settings.covering(&path)
    {
        errln!(
            "warning: still protected by another entry: {}",
            short_path(&entry.display().to_string())
        );
    }
    if json {
        let change = JsonChange {
            path: &path,
            changed,
            exists,
            protected: &settings.protected,
        };
        outln!("{}", serde_json::to_string_pretty(&change)?);
        return Ok(());
    }
    let result = match (add, changed) {
        (true, true) => "Protected",
        (true, false) => "Already protected",
        (false, true) => "No longer protected",
        (false, false) => "Was not protected",
    };
    outln!("{result}: {shown}");
    Ok(())
}

fn list(settings: &Settings, json: bool) -> Result<()> {
    if json {
        outln!("{}", serde_json::to_string_pretty(&settings.protected)?);
        return Ok(());
    }
    if settings.protected.is_empty() {
        outln!("No protected folders. Add one with: spacerise protect add <folder>");
    } else {
        outln!("Spacerise never cleans these folders, nor anything inside them:");
        for path in &settings.protected {
            outln!("  {}", short_path(&path.display().to_string()));
        }
    }
    if let Some(file) = settings_path() {
        outln!();
        outln!("Settings file: {}", safe(&file.display().to_string()));
    }
    Ok(())
}
