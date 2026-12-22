//! `spacerise inspect`: who a DLL or driver belongs to.

use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use spacerise_core::library_info::{Hint, LibraryInfo, Signed, inspect_library};

use super::verify::{is_to_verify, print_advice};
use crate::output::{date_time, format_bytes, safe, short_path};

#[derive(Debug, Args)]
pub struct InspectArgs {
    /// The DLL, driver or program to look at. It is only read, never loaded or run.
    pub file: PathBuf,
}

fn place(info: &LibraryInfo) -> String {
    let owner = info.owner_app.as_deref().map(safe);
    match (info.hint, owner) {
        (Hint::System, _) => "part of Windows: leave it alone".into(),
        (Hint::InstalledApp, Some(app)) => format!("in the folder of an installed app: {app}"),
        (Hint::InstalledApp, None) => "in the folder of an installed app".into(),
        (Hint::Development, Some(app)) => format!("in a software project or tool: {app}"),
        (Hint::Development, None) => "in a software project or tool".into(),
        (Hint::Unknown, Some(app)) => {
            format!("in the data of {app}, which may or may not be installed")
        }
        (Hint::Unknown, None) => "nothing certain from its location".into(),
    }
}

pub fn run(args: &InspectArgs, json: bool) -> Result<()> {
    let info = inspect_library(&args.file)?;
    if json {
        outln!("{}", serde_json::to_string_pretty(&info)?);
        return Ok(());
    }
    outln!("{}", short_path(&info.path.display().to_string()));
    let row = |label: &str, value: &str| outln!("  {label:<14} {value}");
    for (label, value) in [
        ("Description", &info.description),
        ("Company", &info.company),
        ("Product", &info.product),
        ("Version", &info.version),
        ("Original name", &info.original_name),
    ] {
        if let Some(value) = value {
            row(label, &safe(value));
        }
    }
    row("Size", &format_bytes(info.size));
    if let Some(modified) = info.modified {
        row("Modified", &date_time(modified));
    }
    row(
        "Built for",
        info.architecture
            .as_deref()
            .unwrap_or("unknown (not readable as a Windows program)"),
    );
    row(
        "Signature",
        match info.signed {
            Signed::Embedded => "present, not checked",
            Signed::None => "none in the file",
            Signed::Unknown => "unknown",
        },
    );
    row("Location", &place(&info));
    if info.hint != Hint::System && info.architecture.is_some() {
        let used_by: Vec<_> = info.used_by.iter().map(|n| safe(n)).collect();
        if used_by.is_empty() {
            row(
                "Used by",
                "no program found near it (others may still load it)",
            );
        } else {
            row("Used by", &used_by.join(", "));
        }
    }
    outln!();
    outln!("The names above are what the file says about itself: anyone can write them.");
    if is_to_verify(&info.path) {
        print_advice();
    }
    Ok(())
}
