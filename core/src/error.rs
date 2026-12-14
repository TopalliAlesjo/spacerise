//! Error types for the core library.

use std::path::PathBuf;

/// Convenient result alias for core operations.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Errors returned by the core library.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// An I/O error tied to a specific path.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path that caused the error.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// The operation was cancelled by the user.
    #[error("operation cancelled")]
    Cancelled,

    /// A value given by the user could not be understood.
    #[error("invalid input: {0}")]
    InvalidInput(String),

    /// A rules file could not be parsed or failed validation.
    #[error("invalid rules in {source_name}: {message}")]
    Rules {
        /// File name or label of the rules source.
        source_name: String,
        /// What is wrong.
        message: String,
    },

    /// The user's home directory could not be determined.
    #[error("could not determine the home directory")]
    NoHome,

    /// An external tool (docker, xcrun, ...) failed or is unavailable.
    #[error("{tool}: {message}")]
    Tool {
        /// Name of the tool.
        tool: String,
        /// What went wrong.
        message: String,
    },

    /// A JSON (de)serialization error, for example in the clean log.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

impl Error {
    /// Wraps an I/O error together with the path it happened on.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_error_message_contains_path() {
        let err = Error::io("/some/path", std::io::Error::other("boom"));
        let msg = err.to_string();
        assert!(msg.contains("/some/path"), "message was: {msg}");
        assert!(msg.contains("boom"), "message was: {msg}");
    }
}
