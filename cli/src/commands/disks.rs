//! `spacerise disks`: total, used and free space of each disk.

use anyhow::Result;
use spacerise_core::disks::list_disks;

use crate::output::{bar, format_bytes, percent, safe};

pub fn run(json: bool) -> Result<()> {
    let disks = list_disks();
    if json {
        outln!("{}", serde_json::to_string_pretty(&disks)?);
        return Ok(());
    }
    if disks.is_empty() {
        outln!("No disks found.");
        return Ok(());
    }
    outln!(
        "{:<28} {:<8} {:>9} {:>9} {:>9} {:>7}",
        "DISK",
        "FS",
        "SIZE",
        "USED",
        "FREE",
        "USED%"
    );
    for disk in disks {
        let label = if disk.label == disk.mount_point.display().to_string() {
            disk.label.clone()
        } else {
            format!("{} ({})", disk.mount_point.display(), disk.label)
        };
        outln!(
            "{:<28} {:<8} {:>9} {:>9} {:>9} {:>7}  {}",
            truncate(&label, 28),
            truncate(&disk.file_system, 8),
            format_bytes(disk.total),
            format_bytes(disk.used),
            format_bytes(disk.available),
            percent(disk.used, disk.total),
            bar(disk.used, disk.total),
        );
    }
    Ok(())
}

fn truncate(text: &str, width: usize) -> String {
    let text = safe(text);
    if text.chars().count() <= width {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(width.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
