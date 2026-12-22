//! Starting a real uninstaller. Only for a throwaway Windows computer: it adds an entry of its
//! own to the list of installed apps, which the entry's uninstaller takes away again.
#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use spacerise_core::apps::{Removal, UninstallStart, find_apps, is_installed, start_uninstall};
use spacerise_core::safety::SafetyGuard;
use winreg::HKLM;

#[test]
#[ignore = "changes the list of installed apps; needs administrator rights"]
fn a_real_uninstaller_starts_and_its_end_is_noticed() {
    let name = "SpaceriseTestApp";
    let path = format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{name}");
    let system = std::env::var("SystemRoot").unwrap() + r"\System32";
    let (key, _) = HKLM.create_subkey(&path).unwrap();
    key.set_value("DisplayName", &name).unwrap();
    let command = format!(r#""{system}\reg.exe" delete "HKLM\{path}" /f"#);
    key.set_value("UninstallString", &command).unwrap();
    drop(key);

    let guard = SafetyGuard::for_current_user().unwrap();
    let id = format!("HKLM:{name}");
    let apps = find_apps(&guard).unwrap();
    let app = apps.iter().find(|a| a.id == id).unwrap();
    assert_eq!(app.removal, Removal::Uninstaller);
    assert!(is_installed(&id, &guard).unwrap());

    assert_eq!(
        start_uninstall(&id, &guard).unwrap(),
        UninstallStart::Started
    );
    let start = Instant::now();
    while is_installed(&id, &guard).unwrap() {
        assert!(start.elapsed() < Duration::from_secs(30), "still there");
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(start_uninstall(&id, &guard).is_err());
}
