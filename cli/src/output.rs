//! Small helpers for human-readable terminal output.

use std::borrow::Cow;
use std::fmt::Arguments;
use std::io::{ErrorKind, IsTerminal, Write};
use std::sync::atomic::{AtomicU8, Ordering};

pub use spacerise_core::size::format_bytes;

/// Exit code to use when the reader of our output goes away.
static CLOSED_EXIT: AtomicU8 = AtomicU8::new(0);

/// Sets what a closed output means from now on: 0 while only reporting (`spacerise large |
/// head` is fine), 1 while a clean still waits for its preview or confirmation to be seen.
pub fn on_closed_output(code: u8) {
    CLOSED_EXIT.store(code, Ordering::Relaxed);
}

/// The exit code set with [`on_closed_output`].
#[cfg(test)]
pub fn closed_exit() -> u8 {
    CLOSED_EXIT.load(Ordering::Relaxed)
}

/// Writes to standard output. Unlike `print!` it never panics: when nobody reads the output
/// any more (`| head`) or it cannot be written, the program ends here, so nothing that
/// follows, such as a clean whose preview was cut short, can happen.
pub fn write_out(args: Arguments<'_>, newline: bool) {
    let mut out = std::io::stdout().lock();
    let result = out.write_fmt(args).and_then(|()| {
        if newline {
            out.write_all(b"\n")
        } else {
            out.flush()
        }
    });
    if let Err(e) = result {
        output_failed(&e);
    }
}

/// Makes sure everything printed so far was really written.
pub fn flush() {
    if let Err(e) = std::io::stdout().lock().flush() {
        output_failed(&e);
    }
}

fn output_failed(error: &std::io::Error) -> ! {
    let code = CLOSED_EXIT.load(Ordering::Relaxed);
    if error.kind() != ErrorKind::BrokenPipe {
        write_err(format_args!("Error: could not write the output: {error}"));
        std::process::exit(1);
    }
    if code != 0 {
        write_err(format_args!(
            "The output was closed before the clean could start: nothing was changed."
        ));
    }
    std::process::exit(i32::from(code));
}

/// Writes a line to standard error, ignoring failures: a warning is never worth a crash.
pub fn write_err(args: Arguments<'_>) {
    let mut err = std::io::stderr().lock();
    let _ = err.write_fmt(args).and_then(|()| err.write_all(b"\n"));
}

/// `print!` that ends quietly when the output is closed.
#[macro_export]
macro_rules! out {
    ($($arg:tt)*) => { $crate::output::write_out(format_args!($($arg)*), false) };
}

/// `println!` that ends quietly when the output is closed.
#[macro_export]
macro_rules! outln {
    () => { $crate::output::write_out(format_args!(""), true) };
    ($($arg:tt)*) => { $crate::output::write_out(format_args!($($arg)*), true) };
}

/// `eprintln!` that never panics.
#[macro_export]
macro_rules! errln {
    ($($arg:tt)*) => { $crate::output::write_err(format_args!($($arg)*)) };
}

/// Characters that move the cursor, start escape sequences, break lines, or reorder or hide
/// text: a file name with them could disguise itself or fake other entries.
fn is_deceptive(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{61c}'
                | '\u{200b}'
                | '\u{200e}'
                | '\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{2069}'
                | '\u{feff}'
        )
}

/// Text from the disk or the system, safe to print: control and other deceptive characters
/// are shown escaped (`\n`, `\u{1b}`).
pub fn safe(text: &str) -> Cow<'_, str> {
    if !text.contains(is_deceptive) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        if is_deceptive(c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

/// [`safe`] for messages, which may have several lines.
pub fn safe_lines(text: &str) -> String {
    text.lines().map(safe).collect::<Vec<_>>().join("\n")
}

/// `1 item`, `2 items`, `1,000 items`.
pub fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", count(n), if n == 1 { one } else { many })
}

/// Parses a size, also with a decimal comma (`1,5GB`).
pub fn parse_size(input: &str) -> anyhow::Result<u64> {
    let text = match input.split_once(',') {
        Some((whole, rest)) if !rest.contains([',', '.']) && !whole.contains('.') => {
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            // `1,500MB` is 1500 MB to some and 1.5 MB to others: never guess.
            if digits == 3 && !whole.trim().trim_start_matches('0').is_empty() {
                anyhow::bail!(
                    "{input:?} could mean {whole}{rest} or {whole}.{rest}: write one of them"
                );
            }
            format!("{whole}.{rest}")
        }
        _ => input.to_string(),
    };
    Ok(spacerise_core::size::parse_size(&text)?)
}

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

/// A path for display: `~` for the home folder, and [`safe`] to print.
pub fn short_path(path: &str) -> String {
    let home = spacerise_core::paths::home_dir().map(|h| h.display().to_string());
    let short = home
        .and_then(|home| path.strip_prefix(&home))
        .filter(|rest| rest.is_empty() || rest.starts_with(std::path::MAIN_SEPARATOR))
        .map_or_else(|| path.to_string(), |rest| format!("~{rest}"));
    safe(&short).into_owned()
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
    fn deceptive_characters_are_escaped() {
        assert_eq!(safe("plain – ünïcode 文件 👩‍💻"), "plain – ünïcode 文件 👩‍💻");
        assert_eq!(safe("a\x1b[2Kb\r\nc\u{9b}d"), "a\\u{1b}[2Kb\\r\\nc\\u{9b}d");
        assert_eq!(safe("txt.\u{202e}exe"), "txt.\\u{202e}exe");
        assert_eq!(short_path("/x\n/y"), "/x\\n/y");
        assert_eq!(safe_lines("one\ntwo\x07"), "one\ntwo\\u{7}");
    }

    #[test]
    fn plurals() {
        assert_eq!(plural(0, "item", "items"), "0 items");
        assert_eq!(plural(1, "item", "items"), "1 item");
        assert_eq!(plural(1_000, "match", "matches"), "1,000 matches");
    }

    #[test]
    fn sizes_accept_a_decimal_comma() {
        assert_eq!(parse_size("1,5GB").unwrap(), 1_500_000_000);
        assert_eq!(parse_size("0,125 GB").unwrap(), 125_000_000);
        assert_eq!(parse_size("1.5GB").unwrap(), 1_500_000_000);
        // Thousands or decimals? Ask instead of guessing.
        let err = parse_size("1,500MB").unwrap_err().to_string();
        assert!(err.contains("1500MB") && err.contains("1.500MB"), "{err}");
        assert!(parse_size("1,000,000").is_err());
        assert!(parse_size("1,2.5MB").is_err());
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
