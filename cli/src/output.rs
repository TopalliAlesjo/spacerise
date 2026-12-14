//! Small helpers for human-readable terminal output.

use std::io::{IsTerminal, Write};

pub use spacerise_core::size::format_bytes;

/// Width of the usage bars.
const BAR_WIDTH: usize = 20;

/// A bar like `██████░░░░` for `part / total`.
pub fn bar(part: u64, total: u64) -> String {
    let filled = if total == 0 {
        0
    } else {
        ((part as f64 / total as f64) * BAR_WIDTH as f64).round() as usize
    }
    .min(BAR_WIDTH);
    format!("{}{}", "█".repeat(filled), "░".repeat(BAR_WIDTH - filled))
}

/// Percentage with one decimal.
pub fn percent(part: u64, total: u64) -> String {
    if total == 0 {
        return "  0.0%".to_string();
    }
    format!("{:5.1}%", part as f64 * 100.0 / total as f64)
}

/// Number with thousands separators, e.g. `1,234,567`.
pub fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Formats a Unix timestamp as `YYYY-MM-DD HH:MM` (UTC).
pub fn date_time(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rem / 3600,
        (rem % 3600) / 60
    )
}

/// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// Replaces the home folder prefix with `~` for display.
pub fn short_path(path: &str) -> String {
    match spacerise_core::paths::home_dir() {
        Some(home) => {
            let home = home.display().to_string();
            match path.strip_prefix(&home) {
                Some(rest) if rest.is_empty() || rest.starts_with(std::path::MAIN_SEPARATOR) => {
                    format!("~{rest}")
                }
                _ => path.to_string(),
            }
        }
        None => path.to_string(),
    }
}

/// Shortens text to `max` characters by cutting the middle: `~/Projects/…/node_modules`.
pub fn middle_ellipsis(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max || max < 5 {
        return text.to_string();
    }
    let keep = max - 1;
    let head = keep / 3;
    let tail = keep - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}

/// Live status line on stderr, only when stderr is a terminal.
pub struct StatusLine {
    enabled: bool,
}

impl StatusLine {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled: enabled && std::io::stderr().is_terminal(),
        }
    }

    pub fn update(&self, text: &str) {
        if self.enabled {
            let mut err = std::io::stderr().lock();
            let _ = write!(err, "\r\x1b[2K{text}");
            let _ = err.flush();
        }
    }

    pub fn clear(&self) {
        if self.enabled {
            let mut err = std::io::stderr().lock();
            let _ = write!(err, "\r\x1b[2K");
            let _ = err.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_are_fixed_width() {
        assert_eq!(bar(0, 100).chars().count(), BAR_WIDTH);
        assert_eq!(
            bar(50, 100),
            format!("{}{}", "█".repeat(10), "░".repeat(10))
        );
        assert_eq!(bar(100, 0).chars().count(), BAR_WIDTH);
        assert_eq!(bar(200, 100), "█".repeat(BAR_WIDTH));
    }

    #[test]
    fn middle_ellipsis_keeps_both_ends() {
        assert_eq!(middle_ellipsis("short", 10), "short");
        let cut = middle_ellipsis("/Users/me/Projects/web/node_modules", 20);
        assert_eq!(cut.chars().count(), 20);
        assert!(cut.starts_with("/Users"));
        assert!(cut.ends_with("node_modules"));
    }

    #[test]
    fn counts_have_separators() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1_000), "1,000");
        assert_eq!(count(1_234_567), "1,234,567");
    }

    #[test]
    fn dates_are_formatted_in_utc() {
        assert_eq!(date_time(0), "1970-01-01 00:00 UTC");
        assert_eq!(date_time(1_700_000_000), "2023-11-14 22:13 UTC");
        assert_eq!(date_time(951_782_400), "2000-02-29 00:00 UTC");
    }
}
