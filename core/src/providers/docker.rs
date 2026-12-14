//! Docker: reclaimable space from `docker system df`, freed with `docker ... prune`.

use std::time::Duration;

use serde::Deserialize;

use super::ProviderOp;
use crate::process::{find_program, run};
use crate::rules::Risk;
use crate::{Error, Result};

const TIMEOUT: Duration = Duration::from_secs(30);
const PRUNE_TIMEOUT: Duration = Duration::from_secs(600);

/// One line of `docker system df --format '{{json .}}'`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct DfRow {
    /// `Images`, `Containers`, `Local Volumes` or `Build Cache`.
    #[serde(rename = "Type")]
    pub kind: String,
    /// Number of objects.
    #[serde(rename = "TotalCount")]
    pub total_count: String,
    /// Reclaimable size, e.g. `1.2GB (47%)`.
    #[serde(rename = "Reclaimable")]
    pub reclaimable: String,
}

/// What Docker could free, per operation.
#[derive(Debug, Clone, PartialEq)]
pub struct Reclaimable {
    /// Operation that frees it.
    pub op: ProviderOp,
    /// Label for the UI.
    pub label: String,
    /// Bytes that can be freed.
    pub bytes: u64,
    /// Risk of this specific operation.
    pub risk: Risk,
}

/// Parses Docker's human sizes (`1.2GB`, `512.4MB`, `0B`), which use decimal units.
pub fn parse_docker_size(text: &str) -> Option<u64> {
    let value = text.split_whitespace().next()?;
    crate::size::parse_size(value).ok()
}

/// Parses the JSON lines printed by `docker system df --format '{{json .}}'`.
pub fn parse_df(output: &str) -> Vec<DfRow> {
    output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Turns `docker system df` rows into reclaimable items.
pub fn reclaimable(rows: &[DfRow]) -> Vec<Reclaimable> {
    rows.iter()
        .filter_map(|row| {
            let bytes = parse_docker_size(&row.reclaimable)?;
            let (op, label, risk) = match row.kind.as_str() {
                "Images" => (ProviderOp::DockerImages, "Unused images", Risk::Review),
                "Containers" => (
                    ProviderOp::DockerContainers,
                    "Stopped containers",
                    Risk::Review,
                ),
                "Build Cache" => (ProviderOp::DockerBuildCache, "Build cache", Risk::Safe),
                "Local Volumes" => (ProviderOp::DockerVolumes, "Unused volumes", Risk::Caution),
                _ => return None,
            };
            (bytes > 0).then(|| Reclaimable {
                op,
                label: format!("{label} ({} total)", row.total_count),
                bytes,
                risk,
            })
        })
        .collect()
}

/// Asks Docker what can be freed. `Ok(None)` when Docker is not installed.
pub fn analyze() -> Result<Option<Vec<Reclaimable>>> {
    let Some(docker) = find_program("docker") else {
        return Ok(None);
    };
    let out = run(
        &docker,
        &["system", "df", "--format", "{{json .}}"],
        TIMEOUT,
    )?;
    if !out.success {
        let reason = out.stderr.lines().next().unwrap_or("unknown error").trim();
        return Err(Error::Tool {
            tool: "docker".into(),
            message: format!("Docker is installed but not responding (is it running?): {reason}"),
        });
    }
    Ok(Some(reclaimable(&parse_df(&out.stdout))))
}

/// Runs one prune operation.
pub fn execute(op: ProviderOp) -> Result<()> {
    let args: &[&str] = match op {
        ProviderOp::DockerContainers => &["container", "prune", "--force"],
        ProviderOp::DockerImages => &["image", "prune", "--all", "--force"],
        ProviderOp::DockerBuildCache => &["builder", "prune", "--all", "--force"],
        ProviderOp::DockerVolumes => &["volume", "prune", "--all", "--force"],
        _ => {
            return Err(Error::InvalidInput(format!(
                "{op:?} is not a Docker operation"
            )));
        }
    };
    let docker = find_program("docker").ok_or_else(|| Error::Tool {
        tool: "docker".into(),
        message: "not found".into(),
    })?;
    let out = run(&docker, args, PRUNE_TIMEOUT)?;
    if out.success {
        Ok(())
    } else {
        Err(Error::Tool {
            tool: "docker".into(),
            message: out.stderr.trim().to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"Active":"2","Reclaimable":"1.234GB (53%)","Size":"2.3GB","TotalCount":"5","Type":"Images"}
{"Active":"1","Reclaimable":"0B (0%)","Size":"12kB","TotalCount":"1","Type":"Containers"}
{"Active":"0","Reclaimable":"512MB (100%)","Size":"512MB","TotalCount":"3","Type":"Local Volumes"}
{"Active":"0","Reclaimable":"88.5MB","Size":"88.5MB","TotalCount":"40","Type":"Build Cache"}
not json
"#;

    #[test]
    fn parses_df_output() {
        let rows = parse_df(SAMPLE);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].kind, "Images");
    }

    #[test]
    fn computes_reclaimable_items_with_risks() {
        let items = reclaimable(&parse_df(SAMPLE));
        // Containers reclaim 0 bytes and are left out.
        assert_eq!(items.len(), 3);
        let images = items
            .iter()
            .find(|i| i.op == ProviderOp::DockerImages)
            .unwrap();
        assert_eq!(images.bytes, 1_234_000_000);
        assert_eq!(images.risk, Risk::Review);
        let volumes = items
            .iter()
            .find(|i| i.op == ProviderOp::DockerVolumes)
            .unwrap();
        assert_eq!(volumes.risk, Risk::Caution);
        let cache = items
            .iter()
            .find(|i| i.op == ProviderOp::DockerBuildCache)
            .unwrap();
        assert_eq!(cache.bytes, 88_500_000);
    }

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_docker_size("0B (0%)"), Some(0));
        assert_eq!(parse_docker_size("12kB"), Some(12_000));
        assert_eq!(parse_docker_size("garbage"), None);
    }
}
