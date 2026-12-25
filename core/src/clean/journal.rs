//! The clean log: one JSON line per clean (what, when, how much), kept locally.
//!
//! Dry runs are not logged. The log never leaves the computer.
//!
//! The log is only ever appended to. An undo adds a line of its own, which says what was put
//! back; versions that do not know such lines skip them, and ignore fields they do not know.
//! A clean gets its line when it ends; until then [`super::running`] keeps a record of it.

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::running::{Running, interrupted};
use super::trashed::{TrashPlaces, listed_items};
use super::{CleanReport, Mode, Outcome};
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
    /// The report. Its `id` is always set in records read from the log.
    #[serde(flatten)]
    pub report: CleanReport,
    /// Items that can still be put back. Worked out when the log is read.
    #[serde(default)]
    pub restorable: usize,
    /// Whether it was cut short (Spacerise was closed or crashed, or the power went): it holds
    /// what had been done until then. Worked out when the log is read.
    #[serde(default)]
    pub unfinished: bool,
}

impl Record {
    /// Name of this clean, for an undo.
    pub fn id(&self) -> &str {
        self.report.id.as_deref().unwrap_or_default()
    }
}

/// A clean as written to the log.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CleanLine<'a> {
    version: u32,
    source: &'a str,
    #[serde(flatten)]
    report: &'a CleanReport,
}

/// The line an undo adds: which items of which clean were put back.
#[derive(Serialize, Deserialize)]
struct UndoLine {
    undo: Undo,
}

#[derive(Serialize, Deserialize)]
struct Undo {
    id: String,
    at: i64,
    items: Vec<usize>,
}

/// A name for a log line that has none: derived from its text, so it never changes.
fn derived_id(line: &[u8]) -> String {
    blake3::hash(line).to_hex()[..16].to_string()
}

/// Whether an id read from the log can be one: ids are printed and typed.
pub(super) fn is_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A new name for a clean. The time tells apart cleans that did exactly the same.
fn new_id(mut seed: Vec<u8>) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    seed.extend(now.to_le_bytes());
    seed.extend(std::process::id().to_le_bytes());
    derived_id(&seed)
}

/// Whether a file has text after its last line end, left by a write that was cut short.
fn ends_mid_line(file: &mut std::fs::File) -> std::io::Result<bool> {
    if file.seek(SeekFrom::End(0))? == 0 {
        return Ok(false);
    }
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0];
    file.read_exact(&mut last)?;
    Ok(last != *b"\n")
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

    /// Appends a clean report and returns the id it got.
    pub fn append(&self, source: &str, report: &CleanReport) -> Result<String> {
        let id = new_id(serde_json::to_vec(report)?);
        self.append_as(&id, source, report)?;
        Ok(id)
    }

    fn append_as(&self, id: &str, source: &str, report: &CleanReport) -> Result<()> {
        let mut report = report.clone();
        report.id = Some(id.to_string());
        self.append_line(&CleanLine {
            version: 1,
            source,
            report: &report,
        })
    }

    /// Appends a clean report, and gives it its id if anything in it can be put back.
    pub fn log(&self, source: &str, report: &mut CleanReport) -> Result<()> {
        let id = self.append(source, report)?;
        report.id = report.can_undo().then_some(id);
        Ok(())
    }

    /// Starts the record of a clean that is about to run.
    pub(super) fn start(&self, source: &str, mode: Mode, started_at: i64) -> Result<Running> {
        let id = new_id(source.as_bytes().to_vec());
        Running::start(self.folder(), id, source, mode, started_at)
    }

    /// Logs a clean that ended, and deletes its record once the log is safely on the disk. If the
    /// log cannot be written the record stays, and the clean shows as cut short.
    pub(super) fn finish(
        &self,
        running: Running,
        source: &str,
        report: &mut CleanReport,
    ) -> Result<()> {
        self.finish_with(running, source, report, Journal::sync)
    }

    pub(super) fn finish_with(
        &self,
        running: Running,
        source: &str,
        report: &mut CleanReport,
        sync: impl FnOnce(&Journal, bool) -> std::io::Result<()>,
    ) -> Result<()> {
        let id = running.id().to_string();
        let is_new = !self.path.exists();
        let logged = self.append_as(&id, source, report);
        report.id = report.can_undo().then_some(id);
        // A record that stays next to its line does no harm: the line counts.
        if logged.is_ok() && sync(self, is_new).is_ok() {
            running.finish();
        }
        logged
    }

    /// Forces the log onto the disk, in case the power goes, and its name too if it is new.
    fn sync(&self, is_new: bool) -> std::io::Result<()> {
        // Windows needs the right to write for this.
        let log = OpenOptions::new().append(true).open(&self.path)?;
        log.sync_all()?;
        if is_new && cfg!(unix) {
            std::fs::File::open(self.folder())?.sync_all()?;
        }
        Ok(())
    }

    fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new("."))
    }

    /// Notes that items of a clean (by position) were put back.
    pub(crate) fn mark_restored(&self, id: &str, items: &[usize]) -> Result<()> {
        self.append_line(&UndoLine {
            undo: Undo {
                id: id.to_string(),
                at: crate::analyze::now_secs(),
                items: items.to_vec(),
            },
        })
    }

    fn append_line(&self, line: &impl Serialize) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let mut line = serde_json::to_string(line)?;
        line.push('\n');
        let mut write = || {
            let mut file = OpenOptions::new()
                .create(true)
                .read(true)
                .append(true)
                .open(&self.path)?;
            // After a power cut or on a full disk the last line can be incomplete. Written right
            // after it, this one could not be read either.
            if ends_mid_line(&mut file)? {
                line.insert(0, '\n');
            }
            file.write_all(line.as_bytes())
        };
        write().map_err(|e| Error::io(&self.path, e))
    }

    /// All records, newest first. Damaged lines are skipped.
    pub fn read_all(&self) -> Result<Vec<Record>> {
        self.read_with(&TrashPlaces::detect())
    }

    /// Like [`Journal::read_all`], looking for the items in an explicit trash.
    pub(crate) fn read_with(&self, trash: &TrashPlaces) -> Result<Vec<Record>> {
        let lines = match std::fs::File::open(&self.path) {
            Ok(file) => Some(BufReader::new(file).split(b'\n')),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(Error::io(&self.path, e)),
        };
        let mut records: Vec<Record> = Vec::new();
        let mut undone: HashMap<String, HashSet<usize>> = HashMap::new();
        for line in lines.into_iter().flatten() {
            let line = line.map_err(|e| Error::io(&self.path, e))?;
            if let Ok(mut record) = serde_json::from_slice::<Record>(&line) {
                let id = record.report.id.take().filter(|id| is_id(id));
                record.report.id = Some(id.unwrap_or_else(|| derived_id(&line)));
                record.unfinished = false;
                records.push(record);
            } else if let Ok(UndoLine { undo }) = serde_json::from_slice(&line) {
                undone.entry(undo.id).or_default().extend(undo.items);
            }
        }
        for clean in interrupted(self.folder(), trash, || listed_items().ok().flatten()) {
            // Cut short right after it was logged.
            if records.iter().any(|r| r.id() == clean.id) {
                continue;
            }
            let started_at = clean.report.started_at;
            let later = records
                .iter()
                .rposition(|r| r.report.started_at <= started_at);
            let mut record = Record {
                version: clean.version,
                source: clean.source,
                report: clean.report,
                restorable: 0,
                unfinished: true,
            };
            record.report.id = Some(clean.id);
            records.insert(later.map_or(0, |i| i + 1), record);
        }
        for record in &mut records {
            let undone = undone.get(record.id());
            for (index, result) in record.report.results.iter_mut().enumerate() {
                result.restored = result.outcome == Outcome::Trashed
                    && undone.is_some_and(|items| items.contains(&index));
            }
            record.restorable = record
                .report
                .results
                .iter()
                .filter(|r| r.outcome == Outcome::Trashed && !r.restored)
                .filter(|r| r.trashed.as_ref().is_some_and(|t| trash.holds(t)))
                .count();
        }
        records.reverse();
        Ok(records)
    }
}
