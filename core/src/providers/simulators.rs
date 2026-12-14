//! iOS simulators whose runtime is no longer installed (macOS with Xcode only).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::process::run;
use crate::scan::{CancelToken, measure};
use crate::{Error, Result};

const XCRUN: &str = "/usr/bin/xcrun";

#[derive(Debug, Deserialize)]
struct DeviceList {
    devices: BTreeMap<String, Vec<Device>>,
}

/// One simulator from `simctl list --json`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Device {
    /// Simulator id.
    pub udid: String,
    /// Display name.
    pub name: String,
    /// Folder with the simulator's data.
    #[serde(rename = "dataPath")]
    pub data_path: Option<PathBuf>,
}

/// Unavailable simulators and their total size.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Unavailable {
    /// The simulators.
    pub devices: Vec<Device>,
    /// Bytes on disk.
    pub bytes: u64,
}

/// Parses `xcrun simctl list devices unavailable --json`.
pub fn parse_devices(json: &str) -> Result<Vec<Device>> {
    let list: DeviceList = serde_json::from_str(json)?;
    Ok(list.devices.into_values().flatten().collect())
}

/// Finds unavailable simulators. `Ok(None)` when Xcode's `simctl` is not available.
pub fn analyze(cancel: &CancelToken) -> Result<Option<Unavailable>> {
    if !cfg!(target_os = "macos") || !Path::new(XCRUN).exists() {
        return Ok(None);
    }
    let out = run(
        Path::new(XCRUN),
        &["simctl", "list", "devices", "unavailable", "--json"],
        Duration::from_secs(30),
    )?;
    if !out.success {
        // Command Line Tools without Xcode have no simctl: nothing to offer.
        return Ok(None);
    }
    let devices = parse_devices(&out.stdout)?;
    let mut bytes = 0;
    for device in &devices {
        // The data path is `<Devices>/<udid>/data`; the whole `<udid>` folder goes away.
        if let Some(dir) = device.data_path.as_deref().and_then(Path::parent)
            && dir.is_dir()
        {
            bytes += measure(dir, cancel)?.size;
        }
    }
    Ok(Some(Unavailable { devices, bytes }))
}

/// Runs `xcrun simctl delete unavailable`.
pub fn delete_unavailable() -> Result<()> {
    let out = run(
        Path::new(XCRUN),
        &["simctl", "delete", "unavailable"],
        Duration::from_secs(300),
    )?;
    if out.success {
        Ok(())
    } else {
        Err(Error::Tool {
            tool: "xcrun simctl".into(),
            message: out.stderr.trim().to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simctl_json() {
        let json = r#"{"devices":{
            "com.apple.CoreSimulator.SimRuntime.iOS-16-0":[
              {"udid":"A","name":"iPhone 14","isAvailable":false,
               "dataPath":"/Users/me/Library/Developer/CoreSimulator/Devices/A/data",
               "availabilityError":"runtime profile not found"}],
            "com.apple.CoreSimulator.SimRuntime.iOS-15-0":[]}}"#;
        let devices = parse_devices(json).unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].name, "iPhone 14");
        assert!(devices[0].data_path.as_ref().unwrap().ends_with("A/data"));
    }
}
