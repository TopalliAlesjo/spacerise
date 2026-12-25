//! `spacerise startup`: programs that start by themselves.

use anyhow::Result;
use clap::Subcommand;
use serde::Serialize;
use spacerise_core::startup::{list_startup_items, set_enabled, stop};

use crate::output::{format_bytes, safe};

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

fn print_json(value: &impl Serialize) -> Result<()> {
    outln!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn stopped(id: &str) -> serde_json::Value {
    serde_json::json!({ "id": id, "stopped": true })
}

pub fn run(command: &StartupCommand, json: bool) -> Result<()> {
    match command {
        StartupCommand::List => {
            let items = list_startup_items();
            if json {
                return print_json(&items);
            }
            if items.is_empty() {
                outln!("No programs start by themselves for this user.");
                return Ok(());
            }
            for item in &items {
                let state = if item.enabled { "on " } else { "off" };
                let running = if item.running {
                    format!("running, {}", format_bytes(item.memory))
                } else if item.uncertain {
                    "may be running".to_string()
                } else {
                    String::new()
                };
                outln!(
                    "{state}  {:<32} {:<18} {running}",
                    safe(&item.name),
                    item.kind.label()
                );
                outln!("     id: {}", safe(&item.id));
                if let Some(s) = &item.suggestion {
                    outln!("     suggested ({:?}): {}", s.risk, s.reason);
                }
                if let Some(note) = &item.note {
                    outln!("     {note}");
                }
            }
        }
        StartupCommand::Disable { id } => {
            let item = set_enabled(id, false, true)?;
            if json {
                return print_json(&item);
            }
            outln!("{} will no longer start by itself.", safe(&item.name));
            if item.uncertain {
                outln!(
                    "A program with the same name is still running. It may be another one, so it was not stopped."
                );
            }
        }
        StartupCommand::Enable { id } => {
            let item = set_enabled(id, true, false)?;
            if json {
                return print_json(&item);
            }
            outln!("{} will start by itself again.", safe(&item.name));
        }
        StartupCommand::Stop { id } => {
            stop(id)?;
            if json {
                return print_json(&stopped(id));
            }
            outln!("Stopped.");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_reports_the_item() {
        assert_eq!(
            stopped("run-user:x"),
            serde_json::json!({ "id": "run-user:x", "stopped": true })
        );
    }
}
