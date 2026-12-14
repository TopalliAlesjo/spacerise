//! `spacerise large`, `spacerise old` and `spacerise duplicates`. They only report;
//! use `spacerise remove <paths>` to clean what they find (previewed, to the trash).

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;
use spacerise_core::analyze::now_secs;
use spacerise_core::finders::duplicates::{DuplicateOptions, find_duplicates};
use spacerise_core::finders::types::FileType;
use spacerise_core::finders::{FoundFile, default_old_roots, find_large, find_old};
use spacerise_core::scan::{CancelToken, ScanOptions, scan};
use spacerise_core::size::parse_size;

use crate::output::{StatusLine, count, date_time, format_bytes, short_path};

fn absolute(path: &std::path::Path) -> Result<PathBuf> {
    std::path::absolute(path).with_context(|| format!("invalid path {}", path.display()))
}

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
pub struct DuplicatesArgs {
    /// Folder to search.
    pub path: PathBuf,
    /// Ignore files smaller than this.
    #[arg(long, default_value = "1MB")]
    pub min_size: String,
}

fn print_files(files: &[FoundFile], show_last_used: bool) {
    for file in files {
        let when = if show_last_used {
            file.last_used.map(date_time).unwrap_or_default()
        } else {
            file.mtime.map(date_time).unwrap_or_default()
        };
        println!(
            "  {:>9}  {:<20}  {}",
            format_bytes(file.size),
            when.get(..10).unwrap_or(&when),
            short_path(&file.path.display().to_string())
        );
    }
}

pub fn run_large(args: &LargeArgs, json: bool) -> Result<()> {
    let root = absolute(&args.path.clone().unwrap_or_else(default_root))?;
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
        println!("{}", serde_json::to_string_pretty(&files)?);
        return Ok(());
    }
    if files.is_empty() {
        println!(
            "No files of {} or more in {}.",
            format_bytes(min_size),
            root.display()
        );
        return Ok(());
    }
    println!(
        "Files of {} or more in {}:",
        format_bytes(min_size),
        short_path(&root.display().to_string())
    );
    print_files(&files, false);
    println!();
    println!("To remove some: spacerise remove <path>... (previewed, moved to the trash)");
    Ok(())
}

pub fn run_old(args: &OldArgs, json: bool) -> Result<()> {
    let roots: Vec<PathBuf> = if args.paths.is_empty() {
        default_old_roots()
    } else {
        args.paths
            .iter()
            .map(|p| absolute(p))
            .collect::<Result<_>>()?
    };
    let min_size = parse_size(&args.min_size)?;
    let days = args.months.saturating_mul(30);
    let files = find_old(&roots, days, min_size, now_secs(), &CancelToken::new())?;
    if json {
        println!("{}", serde_json::to_string_pretty(&files)?);
        return Ok(());
    }
    let places = roots
        .iter()
        .map(|r| short_path(&r.display().to_string()))
        .collect::<Vec<_>>()
        .join(", ");
    if files.is_empty() {
        println!("No files unused for {} months in {places}.", args.months);
        return Ok(());
    }
    let total: u64 = files.iter().map(|f| f.size).sum();
    println!(
        "{} files ({}) not used for {} months in {places}:",
        count(files.len() as u64),
        format_bytes(total),
        args.months
    );
    print_files(&files, true);
    println!();
    println!("\"Last used\" is approximate: some systems do not record when files are opened.");
    Ok(())
}

pub fn run_duplicates(args: &DuplicatesArgs, json: bool) -> Result<()> {
    let root = absolute(&args.path)?;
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
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    if report.groups.is_empty() {
        println!(
            "No duplicates found among {} files.",
            count(report.files_considered)
        );
        return Ok(());
    }
    for group in &report.groups {
        println!(
            "{} × {}  ({} wasted)  blake3:{}",
            group.files.len(),
            format_bytes(group.size),
            format_bytes(group.wasted),
            group.hash
        );
        for (i, file) in group.files.iter().enumerate() {
            let tag = if i == 0 { "keep?" } else { "     " };
            println!(
                "    {tag}  {}",
                short_path(&file.path.display().to_string())
            );
        }
    }
    println!();
    println!(
        "{} groups, {} could be freed. The oldest copy is suggested to keep.",
        count(report.groups.len() as u64),
        format_bytes(report.wasted)
    );
    Ok(())
}
