//! Measures scan speed, the safety guard's folder inspection and tree memory on a real
//! directory. Changes nothing.
//!
//! Usage: `cargo run --release -p spacerise-core --example bench_scan -- <dir> [runs]`

use std::path::PathBuf;

use anyhow::{Result, bail};
use spacerise_core::inspect::inspect;
use spacerise_core::scan::{CancelToken, ScanOptions, scan};
use spacerise_core::size::format_bytes;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(dir) = args.next().map(PathBuf::from) else {
        bail!("usage: bench_scan <dir> [runs]");
    };
    let runs: usize = args.next().map(|n| n.parse()).transpose()?.unwrap_or(3);
    let mut best = f64::MAX;
    for run in 1..=runs {
        let started = std::time::Instant::now();
        let tree = scan(&ScanOptions::new(&dir), &CancelToken::new(), |_| {})?;
        let secs = started.elapsed().as_secs_f64();
        best = best.min(secs);
        let stats = tree.stats();
        let entries = stats.files + stats.dirs;
        println!(
            "run {run}: {entries} entries, {} on disk, {:.2}s ({:.0} entries/s), {} errors",
            format_bytes(tree.root().map_or(0, |r| r.size())),
            secs,
            entries as f64 / secs,
            stats.errors,
        );
    }
    println!("best: {best:.2}s");
    // The guard inspects each folder once for the preview and once right before cleaning.
    let mut best = f64::MAX;
    for _ in 0..runs {
        let started = std::time::Instant::now();
        inspect(&dir, &CancelToken::new())?;
        best = best.min(started.elapsed().as_secs_f64());
    }
    println!("inspection, best: {best:.3}s");
    // Memory the app keeps while the space map is open: one tree, held after the scan.
    let tree = scan(&ScanOptions::new(&dir), &CancelToken::new(), |_| {})?;
    println!(
        "node size: {} bytes; resident memory with one tree held: {}",
        std::mem::size_of::<spacerise_core::scan::Node>(),
        format_bytes(resident_memory()),
    );
    drop(tree);
    Ok(())
}

/// Resident memory of this process, from the OS.
fn resident_memory() -> u64 {
    let (Ok(mut sys), Ok(pid)) = (sysinfo::System::new(), sysinfo::get_current_pid()) else {
        return 0;
    };
    sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
    sys.process(pid).map_or(0, |p| p.memory())
}
