//! Exporting part of a scan as a CSV file for spreadsheets.
//!
//! File names are chosen by whoever made the files, and a spreadsheet runs a cell that starts
//! with `=`, `+`, `-` or `@` as a formula. Such cells get a leading apostrophe, every text is
//! quoted, and control characters are written out, so a name stays a name.

use std::io::Write;
use std::path::Path;

use crate::scan::{NodeId, NodeKind, ScanTree};
use crate::{Error, Result};

/// Folder levels exported below the chosen folder.
const LEVELS: usize = 3;

/// Writes what is inside `id`, three levels deep and largest first, to a CSV file. An
/// existing file is only replaced once the new one is complete. Returns the number of rows,
/// without the header.
pub fn export_scan(tree: &ScanTree, id: NodeId, path: &Path) -> Result<u64> {
    if tree.get(id).is_none() || tree.is_removed(id) {
        return Err(Error::InvalidInput("unknown folder".into()));
    }
    // The path comes from the window: it may only ever create or replace a CSV file.
    let is_csv = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"));
    let (true, true, Some(name)) = (path.is_absolute(), is_csv, path.file_name()) else {
        return Err(Error::InvalidInput(
            "choose a file name that ends in .csv".into(),
        ));
    };
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(format!(".{}.tmp", std::process::id()));
    let tmp = path.with_file_name(tmp_name);
    let result = std::fs::File::create_new(&tmp)
        .and_then(|file| {
            let mut out = std::io::BufWriter::new(file);
            let rows = write_csv(tree, id, &mut out)?;
            out.into_inner()?.sync_all()?;
            Ok(rows)
        })
        .and_then(|rows| std::fs::rename(&tmp, path).map(|()| rows));
    result.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(path, e)
    })
}

fn write_csv(tree: &ScanTree, id: NodeId, out: &mut impl Write) -> std::io::Result<u64> {
    // The mark tells Excel that this is UTF-8.
    out.write_all("\u{feff}path,type,size,files,modified\r\n".as_bytes())?;
    let mut rows = 0;
    let mut stack = vec![(id, 0)];
    while let Some((id, level)) = stack.pop() {
        if level > 0
            && let Some(node) = tree.get(id)
        {
            let kind = match node.kind() {
                NodeKind::File => "file",
                NodeKind::Dir => "folder",
                NodeKind::Symlink => "link",
                NodeKind::Other => "other",
            };
            write!(
                out,
                "{},{kind},{},{},{}\r\n",
                text_cell(&tree.path(id).to_string_lossy()),
                node.size(),
                node.file_count(),
                node.mtime().map(utc_time).unwrap_or_default(),
            )?;
            rows += 1;
        }
        if level < LEVELS {
            let children = tree.children_by_size(id);
            stack.extend(children.into_iter().rev().map(|c| (c, level + 1)));
        }
    }
    Ok(rows)
}

/// A quoted cell that no spreadsheet takes for a formula.
fn text_cell(text: &str) -> String {
    let mut cell = String::with_capacity(text.len() + 2);
    cell.push('"');
    // Spaces before the sign do not stop every spreadsheet, and some accept wide signs.
    let start = text.trim_start().chars().next();
    if matches!(
        start,
        Some('=' | '+' | '-' | '@' | '＝' | '＋' | '－' | '＠')
    ) {
        cell.push('\'');
    }
    for c in text.chars() {
        match c {
            '"' => cell.push_str("\"\""),
            c if c.is_control() => cell.extend(c.escape_default()),
            c => cell.push(c),
        }
    }
    cell.push('"');
    cell
}

/// `2026-01-31 12:34:56`, in UTC.
fn utc_time(secs: i64) -> String {
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days to a date (Howard Hinnant's algorithm), with years that start in March.
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{CancelToken, ScanOptions, scan};
    use std::fs;

    fn write(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![b'x'; bytes]).unwrap();
    }

    #[test]
    fn exports_three_levels_largest_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("scan");
        write(&root.join("small.txt"), 10);
        write(&root.join("big/deep/deeper/deepest.bin"), 200_000);
        let mut tree = scan(&ScanOptions::new(&root), &CancelToken::new(), |_| {}).unwrap();
        let target = dir.path().join("out.csv");
        fs::write(&target, "previous").unwrap();
        assert_eq!(export_scan(&tree, NodeId::ROOT, &target).unwrap(), 4);

        let text = fs::read_to_string(&target).unwrap();
        let lines: Vec<&str> = text.split_terminator("\r\n").collect();
        assert_eq!(lines[0], "\u{feff}path,type,size,files,modified");
        for (line, (end, kind)) in lines[1..].iter().zip([
            ("big", "folder"),
            ("deep", "folder"),
            ("deeper", "folder"),
            ("small.txt", "file"),
        ]) {
            assert!(line.contains(&format!("{end}\",{kind},")), "{line}");
            assert_eq!(line.split(',').count(), 5);
        }
        // Nothing else is left next to it.
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);

        // Cleaned folders are not exported.
        assert!(tree.remove_path(&tree.root_path().join("big")));
        assert_eq!(export_scan(&tree, NodeId::ROOT, &target).unwrap(), 1);
    }

    #[test]
    fn only_csv_files_are_written() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("scan/a"), 1);
        let options = ScanOptions::new(dir.path().join("scan"));
        let tree = scan(&options, &CancelToken::new(), |_| {}).unwrap();
        for name in [".zshrc", "a.txt", "csv", ".csv"] {
            let path = dir.path().join(name);
            assert!(export_scan(&tree, NodeId::ROOT, &path).is_err(), "{name}");
            assert!(!path.exists());
        }
        assert!(export_scan(&tree, NodeId::ROOT, Path::new("a.csv")).is_err());
        let missing = dir.path().join("missing/a.csv");
        assert!(export_scan(&tree, NodeId::ROOT, &missing).is_err());
    }

    #[test]
    fn names_never_become_formulas() {
        for (name, cell) in [
            ("/a/b.txt", r#""/a/b.txt""#),
            ("=1+1", r#""'=1+1""#),
            ("+1", r#""'+1""#),
            ("-1", r#""'-1""#),
            ("@SUM(A1)", r#""'@SUM(A1)""#),
            ("\t=1", r#""'\t=1""#),
            ("＝1", r#""'＝1""#),
            // A quote cannot end the cell, nor a line break the row.
            (r#"/a",=cmd|"/c""#, r#""/a"",=cmd|""/c""""#),
            ("/a\r\n=1", r#""/a\r\n=1""#),
            ("/a;=1,=2", r#""/a;=1,=2""#),
        ] {
            assert_eq!(text_cell(name), cell, "{name:?}");
        }
    }

    #[test]
    fn dates_are_utc() {
        assert_eq!(utc_time(0), "1970-01-01 00:00:00");
        assert_eq!(utc_time(1_700_000_001), "2023-11-14 22:13:21");
        assert_eq!(utc_time(951_782_400), "2000-02-29 00:00:00");
        assert_eq!(utc_time(-1), "1969-12-31 23:59:59");
        let _ = (utc_time(i64::MAX), utc_time(i64::MIN));
    }
}
