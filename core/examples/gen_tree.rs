//! Generates a synthetic tree for benchmarks.
//!
//! Usage: `cargo run --release -p spacerise-core --example gen_tree -- <dir> [files]`
//!
//! Files are spread over three directory levels, 100 files per leaf directory.
//! Most files are empty (no disk blocks); every 100th holds 4 kB.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use rayon::prelude::*;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(dir) = args.next().map(PathBuf::from) else {
        bail!("usage: gen_tree <dir> [files]");
    };
    let files: usize = args
        .next()
        .map(|n| n.parse())
        .transpose()?
        .unwrap_or(1_000_000);
    let leaves = files.div_ceil(100);
    let started = std::time::Instant::now();
    (0..leaves)
        .into_par_iter()
        .try_for_each(|leaf| -> Result<()> {
            let path = dir.join(format!("l1-{}/l2-{}/l3-{leaf}", leaf % 10, leaf % 100));
            std::fs::create_dir_all(&path)
                .with_context(|| format!("creating {}", path.display()))?;
            let count = 100.min(files - leaf * 100);
            for i in 0..count {
                let content: &[u8] = if i == 0 { &[b'x'; 4096] } else { &[] };
                std::fs::write(path.join(format!("file-{i}.dat")), content)?;
            }
            Ok(())
        })?;
    println!("created {files} files in {:.1?}", started.elapsed());
    Ok(())
}
