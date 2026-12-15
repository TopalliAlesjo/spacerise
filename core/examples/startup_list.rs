//! Lists startup items (read-only): `cargo run -p spacerise-core --example startup_list`.
fn main() {
    for item in spacerise_core::startup::list_startup_items() {
        println!(
            "{:<5} {:<8} {:>9}  {:<34} {:<14} {}",
            if item.enabled { "ON" } else { "off" },
            if item.running { "running" } else { "" },
            spacerise_core::size::format_bytes(item.memory),
            item.name.chars().take(34).collect::<String>(),
            item.kind.label(),
            item.suggestion
                .as_ref()
                .map(|s| format!("[{:?}] {}", s.risk, s.name))
                .or(item.note.clone())
                .unwrap_or_default()
        );
    }
}
