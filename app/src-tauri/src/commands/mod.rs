//! Commands callable from the frontend via `invoke`.
//!
//! Errors are returned as plain strings: the frontend only displays them.

pub mod apps;
pub mod changes;
pub mod clean;
pub mod finders;
pub mod memory;
pub mod restore;
pub mod scan;
pub mod settings;
pub mod system;
pub mod verify;

/// Result type of every command.
pub type CmdResult<T> = Result<T, String>;

/// Converts any displayable error into the frontend error string.
pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
