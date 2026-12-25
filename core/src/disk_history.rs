//! How the free space of each disk changed over time.
//!
//! The app notes the free space of every disk now and then (at most one point every
//! [`INTERVAL_SECS`] per disk) in one small file in Spacerise's data folder. It follows the
//! "keep scan history" setting and is deleted with that history.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::disks::DiskInfo;
use crate::{Error, Result};

const FILE_NAME: &str = "disk-history.json";
/// Shortest time between two points of a disk.
pub const INTERVAL_SECS: i64 = 6 * 3600;
/// How long points are kept.
pub const KEEP_SECS: i64 = 400 * 86_400;
/// Disks remembered; those not seen for longest are forgotten first.
const MAX_DISKS: usize = 40;

/// The free space of one disk over time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskTrend {
    /// Where the disk is mounted.
    #[serde(with = "crate::path_serde")]
    pub mount_point: PathBuf,
    /// Its title when it was last seen.
    pub label: String,
    /// Points, oldest first.
    pub points: Vec<SpacePoint>,
}

/// Free space at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpacePoint {
    /// Unix seconds.
    pub time: i64,
    /// Bytes available.
    pub available: u64,
    /// Capacity in bytes.
    pub total: u64,
}

/// The history file.
#[derive(Debug, Clone)]
pub struct DiskHistory {
    path: PathBuf,
}

/// The disk list is asked for by several views at once: one writer at a time.
static WRITING: Mutex<()> = Mutex::new(());

impl DiskHistory {
    /// The history in Spacerise's data folder.
    pub fn open_default() -> Option<DiskHistory> {
        crate::paths::data_dir().map(|d| DiskHistory::at(d.join(FILE_NAME)))
    }

    /// A history at an explicit path (tests).
    pub fn at(path: impl Into<PathBuf>) -> DiskHistory {
        DiskHistory { path: path.into() }
    }

    /// Every disk seen, in the order they were first seen. A missing or damaged file counts
    /// as no history.
    pub fn load(&self) -> Vec<DiskTrend> {
        std::fs::read(&self.path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    /// Adds a point for every disk whose last one is old enough.
    pub fn record(&self, disks: &[DiskInfo], now: i64) -> Result<()> {
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut trends = self.load();
        if !add_points(&mut trends, disks, now) {
            return Ok(());
        }
        let dir = self.path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(&trends)?).map_err(|e| Error::io(&tmp, e))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| Error::io(&self.path, e))
    }

    /// Deletes the history.
    pub fn clear(&self) -> Result<()> {
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(&self.path, e)),
            _ => Ok(()),
        }
    }
}

/// Updates the trends in memory. Returns whether a point was added.
fn add_points(trends: &mut Vec<DiskTrend>, disks: &[DiskInfo], now: i64) -> bool {
    for trend in trends.iter_mut() {
        // Points later than now come from a clock that was wrong: they would block new ones.
        trend
            .points
            .retain(|p| p.time <= now && p.time > now - KEEP_SECS);
    }
    let mut added = false;
    for disk in disks.iter().filter(|d| d.total > 0) {
        let point = SpacePoint {
            time: now,
            available: disk.available,
            total: disk.total,
        };
        match trends
            .iter_mut()
            .find(|t| t.mount_point == disk.mount_point)
        {
            Some(trend) => {
                let last = trend.points.last();
                if last.is_some_and(|last| now - last.time < INTERVAL_SECS) {
                    continue;
                }
                trend.label.clone_from(&disk.label);
                trend.points.push(point);
            }
            None => trends.push(DiskTrend {
                mount_point: disk.mount_point.clone(),
                label: disk.label.clone(),
                points: vec![point],
            }),
        }
        added = true;
    }
    trends.retain(|t| !t.points.is_empty());
    while trends.len() > MAX_DISKS {
        let last_seen = |t: &DiskTrend| t.points.last().map_or(i64::MIN, |p| p.time);
        let oldest = (0..trends.len()).min_by_key(|i| last_seen(&trends[*i]));
        trends.remove(oldest.unwrap_or(0));
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;

    fn disk(mount: &str, available: u64) -> DiskInfo {
        DiskInfo {
            label: mount.to_uppercase(),
            name: String::new(),
            mount_point: mount.into(),
            scan_root: mount.into(),
            file_system: "apfs".into(),
            total: 100,
            available,
            used: 100 - available,
            removable: false,
        }
    }

    fn free(trend: &DiskTrend) -> Vec<u64> {
        trend.points.iter().map(|p| p.available).collect()
    }

    #[test]
    fn one_point_every_six_hours_per_disk() {
        let dir = tempfile::tempdir().unwrap();
        let history = DiskHistory::at(dir.path().join("data/disks.json"));
        assert!(history.load().is_empty());
        let now = 1_000 * HOUR;
        history.record(&[disk("/", 50)], now).unwrap();
        history.record(&[disk("/", 49)], now + 5 * HOUR).unwrap();
        // Another disk has a clock of its own.
        history
            .record(&[disk("/", 48), disk("/usb", 9)], now + 5 * HOUR)
            .unwrap();
        history
            .record(&[disk("/", 40), disk("/usb", 8)], now + 6 * HOUR)
            .unwrap();
        let trends = history.load();
        assert_eq!(free(&trends[0]), [50, 40]);
        assert_eq!(free(&trends[1]), [9]);
        assert_eq!(trends[1].label, "/USB");
        history.clear().unwrap();
        history.clear().unwrap();
        assert!(history.load().is_empty());
    }

    #[test]
    fn old_points_and_points_from_the_future_go() {
        let mut trends = Vec::new();
        assert!(add_points(&mut trends, &[disk("/", 1), disk("/old", 1)], 0));
        assert!(add_points(&mut trends, &[disk("/", 2)], KEEP_SECS));
        assert_eq!(trends.len(), 1);
        assert_eq!(free(&trends[0]), [2]);
        // The clock was a year ahead.
        assert!(add_points(&mut trends, &[disk("/", 3)], KEEP_SECS / 2));
        assert_eq!(free(&trends[0]), [3]);
    }

    #[test]
    fn a_damaged_file_starts_over_and_disks_are_capped() {
        let dir = tempfile::tempdir().unwrap();
        let history = DiskHistory::at(dir.path().join("disks.json"));
        std::fs::write(dir.path().join("disks.json"), "{oops").unwrap();
        for i in 0..MAX_DISKS as i64 + 5 {
            let mount = format!("/{i}");
            history.record(&[disk(&mount, 1)], i * HOUR).unwrap();
        }
        let trends = history.load();
        assert_eq!(trends.len(), MAX_DISKS);
        assert_eq!(trends[0].mount_point, Path::new("/5"));
    }
}
