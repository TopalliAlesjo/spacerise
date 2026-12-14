//! The clean log: one JSON line per clean (what, when, how much), kept locally.
//!
//! Dry runs are not logged. The log never leaves the computer.

use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::CleanReport;
use crate::{Error, Result};

const FILE_NAME: &str = "clean-log.jsonl";

/// Where the clean log is stored.
pub struct Journal {
    path: PathBuf,
}

/// One logged clean.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    /// Format version of this record.
    pub version: u32,
    /// Where the clean was started from (`cli` or `app`).
    pub source: String,
    /// The report.
    #[serde(flatten)]
    pub report: CleanReport,
}

impl Journal {
    /// The default log in Spacerise's data folder.
    pub fn default_location() -> Result<Journal> {
        let dir = crate::paths::data_dir().ok_or(Error::NoHome)?;
        Ok(Journal::at(dir.join(FILE_NAME)))
    }

    /// A log at an explicit path (tests).
    pub fn at(path: PathBuf) -> Journal {
        Journal { path }
    }

    /// Path of the log file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Appends a clean report.
    pub fn append(&self, source: &str, report: &CleanReport) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let record = Record {
            version: 1,
            source: source.to_string(),
            report: report.clone(),
        };
        let mut line = serde_json::to_string(&record)?;
        line.push('\n');
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| Error::io(&self.path, e))?;
        file.write_all(line.as_bytes())
            .map_err(|e| Error::io(&self.path, e))
    }

    /// All records, newest first. Damaged lines are skipped.
    pub fn read_all(&self) -> Result<Vec<Record>> {
        let file = match std::fs::File::open(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(Error::io(&self.path, e)),
        };
        let mut records: Vec<Record> = BufReader::new(file)
            .lines()
            .map_while(std::result::Result::ok)
            .filter_map(|line| serde_json::from_str(&line).ok())
            .collect();
        records.reverse();
        Ok(records)
    }
}
