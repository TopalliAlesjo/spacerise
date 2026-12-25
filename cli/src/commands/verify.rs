//! The "To verify" section: DLLs, drivers and folders that hold some. Spacerise shows them
//! and never removes them.

use std::path::{Path, PathBuf};

use serde::Serialize;
use spacerise_core::analyze::Analysis;
use spacerise_core::clean::Refused;
use spacerise_core::inspect::needs_verification;

use crate::output::{count, format_bytes, plural, short_path};

/// Rows shown before `--all` is needed.
const SHOWN: usize = 10;

/// Something the user has to verify by hand.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    /// The file or folder (a name for the recycle bin on Windows).
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    path: PathBuf,
    /// Bytes, when they were measured. Never part of a total.
    size: Option<u64>,
    /// How many DLLs or drivers it is or holds.
    count: u64,
    /// Up to three of their paths.
    #[serde(serialize_with = "spacerise_core::path_serde::serialize")]
    examples: Vec<PathBuf>,
}

/// What an analysis found but does not offer, largest first.
pub fn from_analysis(analysis: &Analysis) -> Vec<Row> {
    let mut rows: Vec<Row> = analysis
        .findings
        .iter()
        .flat_map(|f| &f.to_verify)
        .map(|v| Row {
            path: v.path.clone(),
            size: Some(v.size),
            count: v.count,
            examples: v.examples.clone(),
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.size));
    rows
}

/// What a plan refused for this reason.
pub fn from_refused(refused: &[Refused]) -> impl Iterator<Item = Row> + '_ {
    refused.iter().filter_map(|r| {
        let verify = r.verify.as_ref()?;
        Some(Row {
            path: r.path.clone().unwrap_or_else(|| r.label.clone().into()),
            size: None,
            count: verify.count,
            examples: verify.examples.clone(),
        })
    })
}

/// Whether a file found by the finders is one of them.
pub fn is_to_verify(path: &Path) -> bool {
    path.file_name().is_some_and(needs_verification)
}

/// Says what these files are and what to do with them.
pub fn print_advice() {
    outln!(
        "Spacerise never removes DLLs and drivers: check which program uses them before you do."
    );
}

/// Prints the section, or nothing when there are no rows. Without `all`, long lists are cut.
pub fn print_section(rows: &[Row], all: bool) {
    if rows.is_empty() {
        return;
    }
    outln!("To verify (not cleaned, not counted in the totals):");
    let shown = if all { rows.len() } else { SHOWN };
    for row in rows.iter().take(shown) {
        let size = row.size.map(format_bytes).unwrap_or_default();
        outln!(
            "  {size:>9}  {}  ({})",
            short_path(&row.path.to_string_lossy()),
            plural(row.count, "DLL or driver file", "DLL or driver files")
        );
        // A single file is its own example.
        if row.examples.first() == Some(&row.path) {
            continue;
        }
        for example in &row.examples {
            outln!("               {}", short_path(&example.to_string_lossy()));
        }
        let more = row.count.saturating_sub(row.examples.len() as u64);
        if more > 0 {
            outln!("               … {} more", count(more));
        }
    }
    if rows.len() > shown {
        outln!("  … {} more (use --all)", rows.len() - shown);
    }
    print_advice();
    outln!();
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn paths_that_are_not_unicode_stay_exact() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"/caf\xe9")).to_path_buf();
        let row = Row {
            path: path.clone(),
            size: None,
            count: 1,
            examples: vec![path],
        };
        let json = serde_json::to_value(&row).unwrap();
        assert_eq!(json["path"], "/caf\0e9");
        assert_eq!(json["examples"][0], "/caf\0e9");
    }
}
