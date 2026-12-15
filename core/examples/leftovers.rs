//! Lists leftovers of uninstalled apps on this computer. Read-only.
//! `cargo run -p spacerise-core --example leftovers`

fn main() {
    for leftover in spacerise_core::finders::leftovers::find() {
        println!(
            "{:<45} {}  (unused for {} days required)",
            leftover.app,
            leftover.path.display(),
            leftover.min_age_days
        );
    }
}
