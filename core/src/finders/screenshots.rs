//! Old screenshots: pictures of the screen that were needed once.

use std::path::{Path, PathBuf};

use super::{FoundFile, types};
use crate::Result;
use crate::scan::{CancelToken, fingerprint_of, platform};

/// How systems and common tools begin the names of screenshots, in lower case.
const NAMES: &[&str] = &[
    "screenshot",
    "screen shot",
    "schermata",
    "cattura di schermata",
    "istantanea schermo",
    "cleanshot",
    "bildschirmfoto",
    "capture d’écran",
    "capture d'écran",
    "captura de pantalla",
];

/// Folders that only hold screenshots, in lower case: every picture in them counts.
const FOLDERS: &[&str] = &["screenshots", "schermate", "catture di schermata"];

/// Where systems save screenshots: Desktop, Pictures and Downloads.
pub fn default_roots() -> Vec<PathBuf> {
    [
        crate::paths::desktop_dir(),
        crate::paths::pictures_dir(),
        crate::paths::downloads_dir(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Screenshots directly in `roots`, or in a screenshots folder there, that are at least `days`
/// days old. Oldest first. Known by their names, so they are always for the user to review.
pub fn find_screenshots(
    roots: &[PathBuf],
    days: u32,
    now: i64,
    cancel: &CancelToken,
) -> Result<Vec<FoundFile>> {
    let cutoff = now - i64::from(days) * 86_400;
    let mut found = Vec::new();
    for root in roots {
        look(root, false, cutoff, cancel, &mut found)?;
    }
    found.sort_by(|a, b| a.mtime.cmp(&b.mtime).then_with(|| a.path.cmp(&b.path)));
    // Linux can name one folder as both Desktop and Pictures.
    found.dedup_by(|a, b| a.path == b.path);
    Ok(found)
}

/// Folders that cannot be read are left out.
fn look(
    folder: &Path,
    only_screenshots: bool,
    cutoff: i64,
    cancel: &CancelToken,
    found: &mut Vec<FoundFile>,
) -> Result<()> {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        cancel.check()?;
        // Links are neither files nor folders here: they are not followed.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_lowercase();
        if kind.is_dir() {
            if !only_screenshots && FOLDERS.contains(&lower.as_str()) {
                look(&entry.path(), true, cutoff, cancel, found)?;
            }
            continue;
        }
        let named = only_screenshots || NAMES.iter().any(|n| lower.starts_with(n));
        let file_type = types::file_type(&name);
        if !kind.is_file() || !named || file_type != types::FileType::Image {
            continue;
        }
        let Ok(md) = entry.metadata() else {
            continue;
        };
        let info = platform::meta_info(&md);
        // Removing a file that is only in the cloud frees nothing here.
        if platform::is_cloud_only(&md) || info.mtime.is_none_or(|t| t > cutoff) {
            continue;
        }
        found.push(FoundFile {
            path: entry.path(),
            size: info.alloc,
            mtime: info.mtime,
            last_used: info.mtime,
            file_type,
            seen: fingerprint_of(&md),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    const DAY: i64 = 86_400;
    const NOW: i64 = 1_000 * DAY;

    fn file(path: &Path, days_old: i64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, [1; 5000]).unwrap();
        let time = UNIX_EPOCH + Duration::from_secs((NOW - days_old * DAY) as u64);
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(time).unwrap();
    }

    fn names(roots: &[PathBuf]) -> Vec<String> {
        let found = find_screenshots(roots, 30, NOW, &CancelToken::new()).unwrap();
        found
            .iter()
            .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn finds_old_screenshots_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        file(&at("Screenshot 2026-01-01.png"), 90);
        file(&at("Schermata 2026-01-01 alle 10.12.05.PNG"), 80);
        file(&at("Screenshots/Untitled (3).png"), 70);
        // Recent, not a picture, not a screenshot, somewhere else.
        file(&at("Screenshot new.png"), 5);
        file(&at("screenshot-tool.zip"), 90);
        file(&at("holiday.jpg"), 90);
        file(&at("My screenshots of work.png"), 90);
        file(&at("Screenshots/readme.txt"), 90);
        file(&at("Album/Screenshot old.png"), 90);
        file(&at("Screenshots/deeper/Screenshot.png"), 90);
        let root = dir.path().to_path_buf();
        assert_eq!(
            names(&[root.clone(), root, at("missing")]),
            [
                "Screenshot 2026-01-01.png",
                "Schermata 2026-01-01 alle 10.12.05.PNG",
                "Untitled (3).png"
            ]
        );
    }

    #[test]
    fn can_be_stopped() {
        let dir = tempfile::tempdir().unwrap();
        file(&dir.path().join("Screenshot.png"), 90);
        let cancel = CancelToken::new();
        cancel.cancel();
        assert!(find_screenshots(&[dir.path().into()], 30, NOW, &cancel).is_err());
    }
}
