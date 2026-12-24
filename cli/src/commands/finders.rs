//! `spacerise large`, `old`, `screenshots` and `duplicates`. They only report;
//! use `spacerise remove <paths>` to clean what they find (previewed, to the trash).

use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::Args;
use serde::Serialize;
use spacerise_core::analyze::now_secs;
use spacerise_core::finders::duplicates::{
    DuplicateFile, DuplicateGroup, DuplicateOptions, DuplicateReport, find_duplicates,
};
use spacerise_core::finders::screenshots::{default_roots, find_screenshots};
use spacerise_core::finders::types::FileType;
use spacerise_core::finders::{FoundFile, default_old_roots, find_large, find_old};
use spacerise_core::scan::{CancelToken, ScanOptions, scan};

use super::verify::{is_to_verify, print_advice};
use super::{folder, folders};
use crate::output::{StatusLine, count, date_time, format_bytes, parse_size, plural, short_path};

fn default_root() -> PathBuf {
    spacerise_core::paths::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

#[derive(Debug, Args)]
pub struct LargeArgs {
    /// Folder to search (default: your home folder).
    pub path: Option<PathBuf>,
    /// Minimum size, e.g. 500MB or 2GB.
    #[arg(long, default_value = "500MB")]
    pub min_size: String,
    /// How many files to show.
    #[arg(short = 'n', long, default_value_t = 50)]
    pub top: usize,

    /// Only this kind of file: video, image, audio, archive, disk-image, installer,
    /// document or other.
    #[arg(long = "type", value_name = "TYPE")]
    pub file_type: Option<String>,
}

#[derive(Debug, Args)]
pub struct OldArgs {
    /// Folders to search (default: Downloads and Desktop).
    pub paths: Vec<PathBuf>,
    /// Not opened for this many months.
    #[arg(long, default_value_t = 6)]
    pub months: u32,
    /// Minimum size, e.g. 10MB.
    #[arg(long, default_value = "1MB")]
    pub min_size: String,
}

#[derive(Debug, Args)]
pub struct ScreenshotsArgs {
    /// Folders to search (default: Desktop, Pictures and Downloads).
    pub paths: Vec<PathBuf>,
    /// At least this many days old.
    #[arg(long, default_value_t = 30)]
    pub days: u32,
}

#[derive(Debug, Args)]
pub struct DuplicatesArgs {
    /// Folder to search.
    pub path: PathBuf,
    /// Ignore files smaller than this.
    #[arg(long, default_value = "1MB")]
    pub min_size: String,
}

/// A file as found, plus whether it is a DLL or driver, which Spacerise never removes.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Marked<'a, T> {
    #[serde(flatten)]
    file: &'a T,
    to_verify: bool,
}

fn marked(files: &[FoundFile]) -> Vec<Marked<'_, FoundFile>> {
    files
        .iter()
        .map(|file| Marked {
            to_verify: is_to_verify(&file.path),
            file,
        })
        .collect()
}

const MARK: &str = "  [to verify]";

fn mark(path: &Path) -> &'static str {
    if is_to_verify(path) { MARK } else { "" }
}

fn print_files(files: &[FoundFile], show_last_used: bool) {
    for file in files {
        let when = if show_last_used {
            file.last_used.map(date_time).unwrap_or_default()
        } else {
            file.mtime.map(date_time).unwrap_or_default()
        };
        outln!(
            "  {:>9}  {:<20}  {}{}",
            format_bytes(file.size),
            when.get(..10).unwrap_or(&when),
            short_path(&file.path.display().to_string()),
            mark(&file.path)
        );
    }
}

pub fn run_large(args: &LargeArgs, json: bool) -> Result<()> {
    let root = folder(&args.path.clone().unwrap_or_else(default_root))?;
    let min_size = parse_size(&args.min_size)?;
    let only = args
        .file_type
        .as_deref()
        .map(|t| {
            FileType::parse(t).ok_or_else(|| {
                anyhow::anyhow!(
                    "unknown file type {t:?}; use one of: {}",
                    FileType::ALL.map(FileType::id).join(", ")
                )
            })
        })
        .transpose()?;
    let status = StatusLine::new(!json);
    let tree = scan(&ScanOptions::new(&root), &CancelToken::new(), |p| {
        status.update(&format!("Scanning… {} files", count(p.files)));
    });
    status.clear();
    let files = find_large(&tree?, min_size, args.top, only);
    if json {
        outln!("{}", serde_json::to_string_pretty(&marked(&files))?);
        return Ok(());
    }
    if files.is_empty() {
        outln!(
            "No files of {} or more in {}.",
            format_bytes(min_size),
            short_path(&root.display().to_string())
        );
        return Ok(());
    }
    outln!(
        "Files of {} or more in {}:",
        format_bytes(min_size),
        short_path(&root.display().to_string())
    );
    print_files(&files, false);
    outln!();
    if files.iter().any(|f| !is_to_verify(&f.path)) {
        outln!("To remove some: spacerise remove <path>... (previewed, moved to the trash)");
    }
    if files.iter().any(|f| is_to_verify(&f.path)) {
        print_advice();
    }
    Ok(())
}

pub fn run_old(args: &OldArgs, json: bool) -> Result<()> {
    let roots: Vec<PathBuf> = if args.paths.is_empty() {
        default_old_roots()
    } else {
        folders(&args.paths)?
    };
    let min_size = parse_size(&args.min_size)?;
    let days = args.months.saturating_mul(30);
    let files = find_old(&roots, days, min_size, now_secs(), &CancelToken::new())?;
    if json {
        outln!("{}", serde_json::to_string_pretty(&marked(&files))?);
        return Ok(());
    }
    let places = roots
        .iter()
        .map(|r| short_path(&r.display().to_string()))
        .collect::<Vec<_>>()
        .join(", ");
    if files.is_empty() {
        outln!(
            "No files unused for {} in {places}.",
            plural(u64::from(args.months), "month", "months")
        );
        return Ok(());
    }
    let (to_verify, removable): (Vec<&FoundFile>, Vec<&FoundFile>) =
        files.iter().partition(|f| is_to_verify(&f.path));
    let extra = if to_verify.is_empty() {
        String::new()
    } else {
        format!(" and {} to verify", count(to_verify.len() as u64))
    };
    outln!(
        "{} ({}){extra} not used for {} in {places}:",
        plural(removable.len() as u64, "file", "files"),
        format_bytes(removable.iter().map(|f| f.size).sum()),
        plural(u64::from(args.months), "month", "months")
    );
    print_files(&files, true);
    outln!();
    outln!("\"Last used\" is approximate: some systems do not record when files are opened.");
    if !to_verify.is_empty() {
        print_advice();
    }
    Ok(())
}

pub fn run_screenshots(args: &ScreenshotsArgs, json: bool) -> Result<()> {
    let roots: Vec<PathBuf> = if args.paths.is_empty() {
        default_roots()
    } else {
        folders(&args.paths)?
    };
    let files = find_screenshots(&roots, args.days, now_secs(), &CancelToken::new())?;
    if json {
        outln!("{}", serde_json::to_string_pretty(&files)?);
        return Ok(());
    }
    let age = plural(u64::from(args.days), "day", "days");
    if files.is_empty() {
        outln!("No screenshots older than {age}.");
        return Ok(());
    }
    print_files(&files, false);
    outln!();
    outln!(
        "{} older than {age}, {}. To remove some: spacerise remove <path>...",
        plural(files.len() as u64, "screenshot", "screenshots"),
        format_bytes(files.iter().map(|f| f.size).sum())
    );
    Ok(())
}

/// What removing copies could free: one copy always stays, and so does every DLL.
fn removable_bytes(group: &DuplicateGroup) -> u64 {
    let candidates = group
        .files
        .iter()
        .filter(|f| !is_to_verify(&f.path))
        .count();
    let copies = candidates.min(group.files.len().saturating_sub(1));
    copies as u64 * group.size
}

/// `duplicates --json`: the report, with DLLs marked and what can really be freed.
fn duplicates_json(report: &DuplicateReport) -> Result<serde_json::Value> {
    let mut value = serde_json::to_value(report)?;
    let mut total = 0;
    for (i, group) in report.groups.iter().enumerate() {
        let files: Vec<Marked<'_, DuplicateFile>> = group
            .files
            .iter()
            .map(|file| Marked {
                to_verify: is_to_verify(&file.path),
                file,
            })
            .collect();
        let removable = removable_bytes(group);
        total += removable;
        value["groups"][i]["files"] = serde_json::to_value(files)?;
        value["groups"][i]["removable"] = removable.into();
    }
    value["removable"] = total.into();
    Ok(value)
}

pub fn run_duplicates(args: &DuplicatesArgs, json: bool) -> Result<()> {
    let root = folder(&args.path)?;
    let options = DuplicateOptions {
        root: root.clone(),
        min_size: parse_size(&args.min_size)?,
    };
    let status = StatusLine::new(!json);
    let report = find_duplicates(&options, &CancelToken::new(), |p| match p.phase {
        "scan" => status.update(&format!("Scanning… {} files", count(p.done))),
        "partial" => status.update(&format!(
            "Comparing… {}/{} files",
            count(p.done),
            count(p.total)
        )),
        _ => status.update(&format!(
            "Hashing… {} of {}",
            format_bytes(p.done),
            format_bytes(p.total)
        )),
    });
    status.clear();
    let report = report?;
    if json {
        outln!(
            "{}",
            serde_json::to_string_pretty(&duplicates_json(&report)?)?
        );
        return Ok(());
    }
    if report.groups.is_empty() {
        outln!(
            "No duplicates found among {}.",
            plural(report.files_considered, "file", "files")
        );
        return Ok(());
    }
    for group in &report.groups {
        outln!(
            "{} × {}  ({} could be freed)  blake3:{}",
            group.files.len(),
            format_bytes(group.size),
            format_bytes(removable_bytes(group)),
            group.hash
        );
        // A DLL stays anyway, so the group already keeps a copy.
        let has_dll = group.files.iter().any(|f| is_to_verify(&f.path));
        for (i, file) in group.files.iter().enumerate() {
            let tag = if i == 0 && !has_dll { "keep?" } else { "     " };
            outln!(
                "    {tag}  {}{}",
                short_path(&file.path.display().to_string()),
                mark(&file.path)
            );
        }
    }
    outln!();
    outln!(
        "{}, {} could be freed. The oldest copy is suggested to keep.",
        plural(report.groups.len() as u64, "group", "groups"),
        format_bytes(report.groups.iter().map(removable_bytes).sum())
    );
    let mut files = report.groups.iter().flat_map(|g| &g.files);
    if files.any(|f| is_to_verify(&f.path)) {
        print_advice();
    }
    Ok(())
}
