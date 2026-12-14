//! `spacerise protect`: folders Spacerise must never clean.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Subcommand;
use spacerise_core::settings::{Settings, settings_path};

use crate::output::short_path;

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

pub fn run(command: &ProtectCommand, json: bool) -> Result<()> {
    let mut settings = Settings::load().context("could not read Spacerise's settings")?;
    match command {
        ProtectCommand::Add { path } => {
            let path = std::path::absolute(path).context("invalid path")?;
            if settings.protect(&path)? {
                settings.save()?;
                println!("Protected: {}", short_path(&path.display().to_string()));
            } else {
                println!(
                    "Already protected: {}",
                    short_path(&path.display().to_string())
                );
            }
        }
        ProtectCommand::Remove { path } => {
            let path = std::path::absolute(path).context("invalid path")?;
            if settings.unprotect(&path) {
                settings.save()?;
                println!(
                    "No longer protected: {}",
                    short_path(&path.display().to_string())
                );
            } else {
                println!(
                    "Was not protected: {}",
                    short_path(&path.display().to_string())
                );
            }
        }
        ProtectCommand::List => {
            if json {
                println!("{}", serde_json::to_string_pretty(&settings.protected)?);
                return Ok(());
            }
            if settings.protected.is_empty() {
                println!("No protected folders. Add one with: spacerise protect add <folder>");
            } else {
                println!("Spacerise never cleans these folders, nor anything inside them:");
                for path in &settings.protected {
                    println!("  {}", short_path(&path.display().to_string()));
                }
            }
            if let Some(file) = settings_path() {
                println!();
                println!("Settings file: {}", file.display());
            }
        }
    }
    Ok(())
}
