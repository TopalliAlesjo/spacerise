//! Built-in providers: the only places where Spacerise talks to external tools.
//!
//! Each provider reports what can be freed and knows how to free it. Their actions
//! are permanent (they do not go through the trash), so they are always flagged as such.

pub mod docker;
pub mod simulators;
pub mod trash_bin;

use serde::{Deserialize, Serialize};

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

    /// Runs the operation.
    pub fn execute(self) -> crate::Result<()> {
        match self {
            ProviderOp::DockerContainers
            | ProviderOp::DockerImages
            | ProviderOp::DockerBuildCache
            | ProviderOp::DockerVolumes => docker::execute(self),
            ProviderOp::EmptyTrash => trash_bin::empty(),
            ProviderOp::DeleteUnavailableSimulators => simulators::delete_unavailable(),
        }
    }
}
