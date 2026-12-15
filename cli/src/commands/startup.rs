//! `spacerise startup`: programs that start by themselves.

use anyhow::Result;
use clap::Subcommand;
use spacerise_core::startup::{list_startup_items, set_enabled, stop};

use crate::output::format_bytes;

#[derive(Debug, Subcommand)]
pub enum StartupCommand {
    /// List programs that start by themselves (suggested ones first).
    List,
    /// Stop a program from starting by itself (and stop it now). Reversible with `enable`.
    Disable {
        /// Item id, as shown by `spacerise startup list`.
        id: String,
    },
    /// Let a program start by itself again.
    Enable {
        /// Item id.
        id: String,
    },
    /// Stop a program now, without changing whether it starts next time.
    Stop {
        /// Item id.
        id: String,
    },
}

pub fn run(command: &StartupCommand, json: bool) -> Result<()> {
    match command {
        StartupCommand::List => {
            let items = list_startup_items();
            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
                return Ok(());
            }
            if items.is_empty() {
                println!("No programs start by themselves for this user.");
                return Ok(());
            }
            for item in &items {
                let state = if item.enabled { "on " } else { "off" };
                let running = if item.running {
                    format!("running, {}", format_bytes(item.memory))
                } else {
                    String::new()
                };
                println!(
                    "{state}  {:<32} {:<18} {running}",
                    item.name,
                    item.kind.label()
                );
                println!("     id: {}", item.id);
                if let Some(s) = &item.suggestion {
                    println!("     suggested ({:?}): {}", s.risk, s.reason);
                }
                if let Some(note) = &item.note {
                    println!("     {note}");
                }
            }
        }
        StartupCommand::Disable { id } => {
            let item = set_enabled(id, false, true)?;
            println!("{} will no longer start by itself.", item.name);
        }
        StartupCommand::Enable { id } => {
            let item = set_enabled(id, true, false)?;
            println!("{} will start by itself again.", item.name);
        }
        StartupCommand::Stop { id } => {
            stop(id)?;
            println!("Stopped.");
        }
    }
    Ok(())
}
