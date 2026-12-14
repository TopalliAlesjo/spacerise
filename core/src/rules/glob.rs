//! Minimal wildcard matching for one path segment: `*` (any run) and `?` (one char).
//! Matching is case-insensitive on Windows and macOS, whose file systems usually are.

/// Whether `pattern` contains a wildcard.
pub fn has_wildcard(pattern: &str) -> bool {
    pattern.contains(['*', '?'])
}

/// Matches a single file name against a pattern such as `com.apple.*` or `*.log`.
pub fn matches(pattern: &str, name: &str) -> bool {
    let fold = cfg!(any(windows, target_os = "macos"));
    let (p, n): (Vec<char>, Vec<char>) = if fold {
        (
            pattern.to_lowercase().chars().collect(),
            name.to_lowercase().chars().collect(),
        )
    } else {
        (pattern.chars().collect(), name.chars().collect())
    };
    let (mut pi, mut ni) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ni));
            pi += 1;
        } else if let Some((sp, sn)) = star {
            pi = sp + 1;
            ni = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_and_wildcards() {
        assert!(matches("node_modules", "node_modules"));
        assert!(!matches("node_modules", "node_module"));
        assert!(matches("*", "anything"));
        assert!(matches("com.apple.*", "com.apple.Safari"));
        assert!(!matches("com.apple.*", "org.apple.Safari"));
        assert!(matches("*.log", "app.log"));
        assert!(!matches("*.log", "app.log.gz"));
        assert!(matches("thumbcache_*.db", "thumbcache_256.db"));
        assert!(matches("f?o", "foo"));
        assert!(matches("a*b*c", "aXXbYYc"));
        assert!(!matches("a*b*c", "aXXbYY"));
    }

    #[test]
    fn detects_wildcards() {
        assert!(has_wildcard("*"));
        assert!(has_wildcard("a?"));
        assert!(!has_wildcard("plain"));
    }
}
