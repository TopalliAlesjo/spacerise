//! One module per subcommand.

pub mod analyze;
pub mod apps;
pub mod changes;
pub mod clean;
pub mod disks;
pub mod empty;
pub mod finders;
pub mod history;
pub mod inspect;
pub mod memory;
pub mod protect;
pub mod purge;
pub mod rules;
pub mod scan;
pub mod startup;
pub mod undo;
pub mod verify;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use spacerise_core::settings::resolve_dots;

use crate::output::short_path;

/// The absolute path of a folder given by the user, or an error when it is not one.
fn folder(path: &Path) -> Result<PathBuf> {
    let full =
        std::path::absolute(path).with_context(|| format!("invalid path {}", path.display()))?;
    let shown = short_path(&full.display().to_string());
    match std::fs::metadata(&full) {
        // Without `..`: the safety guard only accepts exact paths for what is found inside.
        Ok(md) if md.is_dir() => Ok(resolve_dots(&full)),
        Ok(_) => bail!("{shown} is not a folder"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => bail!("{shown} does not exist"),
        Err(e) => bail!("{shown} cannot be read: {e}"),
    }
}

fn folders(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    paths.iter().map(|p| folder(p)).collect()
}
