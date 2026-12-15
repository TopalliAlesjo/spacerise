//! State shared between commands.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use spacerise_core::analyze::Analysis;
use spacerise_core::scan::{CancelToken, ScanTree};
use spacerise_core::snapshot::Changes;

/// Everything the app keeps in memory between commands.
#[derive(Default)]
pub struct AppState {
    /// The most recent finished scan.
    pub scan: Mutex<Option<Arc<ScanTree>>>,
    /// What changed between that scan and an earlier one of the same folder.
    pub changes: Mutex<Option<Changes>>,
    /// The most recent Smart Clean analysis; items are referred to by their index.
    pub analysis: Mutex<Option<Analysis>>,
    /// The plan shown in the preview, waiting for confirmation.
    pub plan: Mutex<Option<crate::commands::clean::StoredPlan>>,
    /// Cancellation token of the long-running operation in progress, if any.
    pub cancel: Mutex<Option<CancelToken>>,
}

/// Locks a mutex, recovering the data if a previous holder panicked.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AppState {
    /// The current scan tree, or an error message for the frontend.
    pub fn tree(&self) -> Result<Arc<ScanTree>, String> {
        lock(&self.scan)
            .clone()
            .ok_or_else(|| "No scan yet. Start a scan first.".to_string())
    }

    /// Registers a new cancellable operation, cancelling any previous one.
    pub fn begin_operation(&self) -> CancelToken {
        let token = CancelToken::new();
        if let Some(previous) = lock(&self.cancel).replace(token.clone()) {
            previous.cancel();
        }
        token
    }

    /// Cancels the operation in progress, if any.
    pub fn cancel_operation(&self) {
        if let Some(token) = lock(&self.cancel).take() {
            token.cancel();
        }
    }
}
