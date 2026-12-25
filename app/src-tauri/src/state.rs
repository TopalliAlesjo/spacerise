//! State shared between commands.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use spacerise_core::finders::FoundFile;
use spacerise_core::finders::duplicates::DuplicateGroup;
use spacerise_core::finders::empty::EmptyFolder;
use spacerise_core::scan::{CancelToken, ScanTree};
use spacerise_core::snapshot::Changes;

/// Everything the app keeps in memory between commands.
#[derive(Default)]
pub struct AppState {
    /// The most recent finished scan.
    pub scan: Mutex<Option<Arc<ScanTree>>>,
    /// Which scan that is, for the UI to tell. Only changes while `scan` is locked.
    scan_id: AtomicU64,
    /// What changed between that scan and an earlier one of the same folder.
    pub changes: Mutex<Option<Changes>>,
    /// The most recent Smart Clean analysis; items are referred to by their index.
    pub analysis: Mutex<Option<crate::commands::clean::StoredAnalysis>>,
    /// What the last search of each kind found, as it was then.
    pub found: Mutex<Found>,
    /// The plan shown in the preview, waiting for confirmation.
    pub plan: Mutex<Option<crate::commands::clean::StoredPlan>>,
    /// The app whose uninstaller was started last, as it was before.
    pub uninstalling: Mutex<Option<spacerise_core::apps::AppEntry>>,
    /// The long-running operation in progress, if any.
    operation: Arc<Mutex<Option<Operation>>>,
}

/// Results of the finders. A review starts from these: the UI only says which paths.
#[derive(Clone, Default)]
pub struct Found {
    pub large: Arc<[FoundFile]>,
    pub old: Arc<[FoundFile]>,
    pub screenshots: Arc<[FoundFile]>,
    pub empty: Arc<[EmptyFolder]>,
    pub duplicates: Arc<[DuplicateGroup]>,
}

struct Operation {
    cancel: CancelToken,
    /// Whether it moves or deletes files, so that nothing but its own "Stop" may end it.
    changes_files: bool,
}

/// What a stopped operation answers. The UI knows it by exact match.
pub const CANCELLED: &str = "cancelled";

/// Why a command did not start. The UI translates it by exact match.
pub const BUSY: &str =
    "Spacerise is cleaning or putting items back. Wait until it is done, then try again.";

/// A clean or a restore in progress. Other operations are refused until it is dropped, so it
/// belongs in the thread that does the work.
pub struct Changing {
    operation: Arc<Mutex<Option<Operation>>>,
    /// Set by "Stop".
    pub cancel: CancelToken,
}

impl Drop for Changing {
    fn drop(&mut self) {
        *lock(&self.operation) = None;
    }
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

    /// The current scan tree and its number.
    pub fn numbered_tree(&self) -> Option<(u64, Arc<ScanTree>)> {
        let scan = lock(&self.scan);
        let tree = scan.clone()?;
        Some((self.scan_id.load(Ordering::Relaxed), tree))
    }

    /// Makes `tree` the current scan and returns its number.
    pub fn store_scan(&self, tree: Arc<ScanTree>, changes: Option<Changes>) -> u64 {
        let mut scan = lock(&self.scan);
        *scan = Some(tree);
        *lock(&self.changes) = changes;
        self.scan_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Keeps the results of an operation, unless it was stopped or another one took its place.
    /// Neither can happen while `store` runs, so the UI and the engine agree on what is current.
    pub fn finish<T>(&self, cancel: &CancelToken, store: impl FnOnce() -> T) -> Result<T, String> {
        let _current = lock(&self.operation);
        if cancel.is_cancelled() {
            return Err(CANCELLED.into());
        }
        Ok(store())
    }

    /// Registers a search, scan or other operation that only reads, cancelling the previous one.
    /// Refused while a clean or a restore runs: that one must not be left half done.
    pub fn begin_operation(&self) -> Result<CancelToken, String> {
        self.begin(false)
    }

    /// Registers a clean or a restore. Refused while another one runs.
    pub fn begin_changes(&self) -> Result<Changing, String> {
        let cancel = self.begin(true)?;
        Ok(Changing {
            operation: Arc::clone(&self.operation),
            cancel,
        })
    }

    fn begin(&self, changes_files: bool) -> Result<CancelToken, String> {
        let mut current = lock(&self.operation);
        if current.as_ref().is_some_and(|o| o.changes_files) {
            return Err(BUSY.into());
        }
        let cancel = CancelToken::new();
        let operation = Operation {
            cancel: cancel.clone(),
            changes_files,
        };
        if let Some(previous) = current.replace(operation) {
            previous.cancel.cancel();
        }
        Ok(cancel)
    }

    /// Cancels the operation in progress, if any: the user pressed "Stop" or "Cancel". A clean
    /// stays registered until it has really stopped.
    pub fn cancel_operation(&self) {
        if let Some(operation) = lock(&self.operation).as_ref() {
            operation.cancel.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_else_stops_a_clean() {
        let state = AppState::default();
        let search = state.begin_operation().unwrap();
        let clean = state.begin_changes().unwrap();
        // The clean takes the place of a search, as any other operation does.
        assert!(search.is_cancelled());
        assert_eq!(state.begin_operation().unwrap_err(), BUSY);
        assert_eq!(state.begin_changes().err().as_deref(), Some(BUSY));
        assert!(!clean.cancel.is_cancelled());

        state.cancel_operation();
        assert!(clean.cancel.is_cancelled());
        // It may still be busy with its last item.
        assert!(state.begin_operation().is_err());
        drop(clean);
        assert!(!state.begin_operation().unwrap().is_cancelled());
    }

    #[test]
    fn a_clean_that_panics_does_not_block_the_app() {
        let state = AppState::default();
        let clean = || {
            let _clean = state.begin_changes().unwrap();
            std::panic::resume_unwind(Box::new("stopped"));
        };
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(clean)).is_err());
        assert!(state.begin_operation().is_ok());
    }

    #[test]
    fn results_of_a_stopped_or_replaced_search_are_not_kept() {
        let state = AppState::default();
        let mut kept = Vec::new();
        let first = state.begin_operation().unwrap();
        let second = state.begin_operation().unwrap();
        assert!(state.finish(&first, || kept.push(1)).is_err());
        assert!(state.finish(&second, || kept.push(2)).is_ok());
        let third = state.begin_operation().unwrap();
        state.cancel_operation();
        assert_eq!(
            state.finish(&third, || kept.push(3)),
            Err(CANCELLED.to_string())
        );
        assert_eq!(kept, [2]);
    }

    #[test]
    fn stopping_waits_for_results_being_kept() {
        let state = AppState::default();
        let search = state.begin_operation().unwrap();
        std::thread::scope(|threads| {
            let stored = state.finish(&search, || {
                threads.spawn(|| state.cancel_operation());
                std::thread::sleep(std::time::Duration::from_millis(50));
                // Still not stopped: whoever stops it finds the results in place.
                assert!(!search.is_cancelled());
            });
            assert!(stored.is_ok());
        });
        assert!(search.is_cancelled());
    }

    #[test]
    fn a_new_search_replaces_the_last_one() {
        let state = AppState::default();
        let first = state.begin_operation().unwrap();
        let second = state.begin_operation().unwrap();
        assert!(first.is_cancelled() && !second.is_cancelled());
    }
}
