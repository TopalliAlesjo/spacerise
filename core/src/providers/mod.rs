//! Built-in providers: the only places where Spacerise talks to external tools.
//!
//! Each provider reports what can be freed and knows how to free it. Their actions
//! are permanent (they do not go through the trash), so they are always flagged as such.

pub mod docker;
pub mod simulators;
pub mod trash_bin;

use serde::{Deserialize, Serialize};

use crate::delete::Failure;
use crate::safety::{Refusal, SafetyGuard};
use crate::scan::CancelToken;

/// A provider operation that frees space. All of them are permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderOp {
    /// `docker container prune --force`
    DockerContainers,
    /// `docker image prune --all --force`
    DockerImages,
    /// `docker builder prune --all --force`
    DockerBuildCache,
    /// `docker volume prune --all --force`
    DockerVolumes,
    /// Empty the user's trash / recycle bin.
    EmptyTrash,
    /// `xcrun simctl delete unavailable`
    DeleteUnavailableSimulators,
}

impl ProviderOp {
    /// Human-readable description of what will run.
    pub fn describe(self) -> &'static str {
        match self {
            ProviderOp::DockerContainers => "docker container prune --force",
            ProviderOp::DockerImages => "docker image prune --all --force",
            ProviderOp::DockerBuildCache => "docker builder prune --all --force",
            ProviderOp::DockerVolumes => "docker volume prune --all --force",
            ProviderOp::EmptyTrash => "empty the trash",
            ProviderOp::DeleteUnavailableSimulators => "xcrun simctl delete unavailable",
        }
    }

    /// Whether the operation may run. What the trash holds can be checked; what Docker and
    /// simulators hold cannot (see DECISIONS.md).
    pub(crate) fn check(self, guard: &SafetyGuard) -> Result<(), Refusal> {
        match self {
            ProviderOp::EmptyTrash => guard.check_trash(),
            _ => Ok(()),
        }
    }

    /// What the trash takes up now, to tell how much an interrupted emptying removed.
    pub(crate) fn size(self, guard: &SafetyGuard) -> Option<u64> {
        let locations = &guard.config().trash;
        (self == ProviderOp::EmptyTrash)
            .then(|| trash_bin::analyze(locations, &CancelToken::new()).ok()?)
            .flatten()
            .map(|state| state.bytes)
    }

    /// Runs the operation. The guard knows where the trash is.
    pub(crate) fn execute(self, guard: &SafetyGuard) -> Result<(), Failure> {
        match self {
            ProviderOp::DockerContainers
            | ProviderOp::DockerImages
            | ProviderOp::DockerBuildCache
            | ProviderOp::DockerVolumes => docker::execute(self).map_err(Failure::from),
            ProviderOp::EmptyTrash => trash_bin::empty(&guard.config().trash),
            ProviderOp::DeleteUnavailableSimulators => {
                simulators::delete_unavailable().map_err(Failure::from)
            }
        }
    }
}
