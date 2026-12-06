//! Windows 11 Startup Apps governor using the official `StartupApproved\Run` binary state.
//!
//! Toggling a startup item ONLY flips Windows' official `StartupApproved\Run` 12-byte state flag
//! (`0x02` = enabled, `0x03` + `FILETIME` = disabled) and NEVER deletes the original `Run` command,
//! guaranteeing lossless 1-click restoration.

use super::types::StartupItem;
use super::{
    is_elevated, reg_bytes_to_string, reg_read_binary, reg_read_string, reg_set_binary, RegKey,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_EXPAND_SZ, REG_SZ,
};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Interpret Windows' `StartupApproved\Run` binary blob.
/// Absent entry => enabled. Otherwise byte 0 even (`0x02`, `0x06`, `0x00`) => enabled,
/// odd (`0x03`, `0x07`, `0x01`) => disabled.
fn approved_is_enabled(blob: Option<&[u8]>) -> bool {
    match blob {
        Some(bytes) if !bytes.is_empty() => (bytes[0] & 1) == 0,
        _ => true,
    }
}

/// Build the official 12-byte Windows `StartupApproved\Run` binary payload.
fn build_approved_blob(enabled: bool) -> [u8; 12] {
    let mut blob = [0u8; 12];
    if enabled {
        blob[0] = 0x02;
    } else {
        blob[0] = 0x03;
        // SAFETY: plain Win32 UTC FILETIME query.
        let ft = unsafe { GetSystemTimeAsFileTime() };
        blob[4..8].copy_from_slice(&ft.dwLowDateTime.to_le_bytes());
        blob[8..12].copy_from_slice(&ft.dwHighDateTime.to_le_bytes());
    }
    blob
}

/// OS security, core audio/input/system drivers, and Quasar itself are protected from disabling.
fn is_protected_startup(name: &str, command: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let c = command.to_ascii_lowercase();
    const PROTECTED_TOKENS: &[&str] = &[
        "securityhealth",
        "windowsdefender",
        "windefend",
        "msascui",
        "smartscreen",
        "ctfmon",
        "rtkaud",
        "rtkngui",
        "realtek",
        "waves",
        "nahimic",
        "dolby",
        "syntpenh",
        "etdctrl",
        "touchpad",
        "arbiter",
        "quasar",
    ];
    if PROTECTED_TOKENS
        .iter()
        .any(|tok| n.contains(tok) || c.contains(tok))
    {
        return true;
    }
    c.contains(r"\windows\system32\securityhealth")
}

/// Estimate startup impact (`"High"`, `"Medium"`, or `"Low"`).
fn classify_impact(name: &str, command: &str) -> &'static str {
    let n = name.to_ascii_lowercase();
    let c = command.to_ascii_lowercase();
    const HIGH_TOKENS: &[&str] = &[
        "teams",
        "discord",
        "slack",
        "steam",
        "epicgames",
        "epic games",
        "gog galaxy",
        "eadesktop",
        "origin",
        "battle.net",
        "ubisoft",
        "adobe",
        "creative cloud",
        "onedrive",
        "dropbox",
        "googledrive",
        "drive file stream",
        "spotify",
        "chrome",
        "msedge",
        "brave",
        "firefox",
        "docker",
        "jetbrains",
        "obs64",
        "icue",
        "razer",
        "synapse",
        "lghub",
        "armourycrate",
        "msi center",
        "vmware",
        "virtualbox",
    ];
    if HIGH_TOKENS.iter().any(|t| n.contains(t) || c.contains(t)) {
        return "High";
    }
    const LOW_TOKENS: &[&str] = &[
        "securityhealth",
        "defender",
        "arbiter",
        "quasar",
        "autohotkey",
        "everything",
        "greenshot",
        "sharex",
        "flux",
        "eartrumpet",
        "twinkle",
        "bingsvc",
        "updater",
    ];
    if LOW_TOKENS.iter().any(|t| n.contains(t) || c.contains(t)) {
        return "Low";
    }
    "Medium"
}

fn collect_hive(root: HKEY, prefix: &str, location: &str, out: &mut Vec<StartupItem>) {
    let Some(key) = RegKey::open(root, RUN_KEY) else {
        return;
    };
    for (name, ty, data) in key.values() {
        if (ty != REG_SZ.0 && ty != REG_EXPAND_SZ.0) || name.is_empty() {
            continue;
        }
        let command = reg_bytes_to_string(&data).trim().to_string();
        if command.is_empty() {
            continue;
        }
        let approved = reg_read_binary(root, APPROVED_KEY, &name);
        let enabled = approved_is_enabled(approved.as_deref());
        let is_protected = is_protected_startup(&name, &command);
        let impact = classify_impact(&name, &command).to_string();
        out.push(StartupItem {
            id: format!("{prefix}:{name}"),
            name,
            command,
            location: location.to_string(),
            enabled,
            impact,
            is_protected,
        });
    }
}

/// Enumerate `HKCU\...\Run` and `HKLM\...\Run` cross-referenced with `StartupApproved\Run`.
pub fn list_startup_items() -> Vec<StartupItem> {
    let mut items = Vec::new();
    collect_hive(HKEY_CURRENT_USER, "hkcu", "HKCU Run", &mut items);
    collect_hive(HKEY_LOCAL_MACHINE, "hklm", "HKLM Run", &mut items);
    items.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.location.cmp(&b.location))
    });
    items
}

fn parse_startup_id(id: &str) -> Result<(HKEY, bool, &str), String> {
    let (prefix, name) = id
        .split_once(':')
        .ok_or_else(|| format!("Invalid startup item id {id:?} (expected hkcu:<name> or hklm:<name>)"))?;
    if name.is_empty() || name.len() > 260 || name.chars().any(char::is_control) {
        return Err(format!("Invalid startup item name in id {id:?}"));
    }
    match prefix {
        "hkcu" => Ok((HKEY_CURRENT_USER, false, name)),
        "hklm" => Ok((HKEY_LOCAL_MACHINE, true, name)),
        _ => Err(format!("Unsupported startup hive prefix {prefix:?}")),
    }
}

/// Non-destructively enable or disable a startup item via Windows `StartupApproved\Run`.
pub fn set_startup_item_enabled(id: &str, enabled: bool) -> Result<String, String> {
    let (root, needs_admin, name) = parse_startup_id(id)?;

    // Verify the startup entry actually exists in the corresponding Run key.
    let command = reg_read_string(root, RUN_KEY, name)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Startup item {id:?} was not found in Windows Run registry"))?;

    if !enabled && is_protected_startup(name, &command) {
        return Err(format!(
            "Refusing to disable protected OS/security/driver startup item '{name}'"
        ));
    }

    if needs_admin && !is_elevated() {
        return Err(format!(
            "Administrator privileges are required to modify machine-wide startup item '{name}'"
        ));
    }

    let blob = build_approved_blob(enabled);
    reg_set_binary(root, APPROVED_KEY, name, &blob)?;

    Ok(format!(
        "Startup item '{name}' ({}) via StartupApproved (command preserved)",
        if enabled { "enabled" } else { "disabled" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approved_blob_semantics() {
        assert!(approved_is_enabled(None));
        assert!(approved_is_enabled(Some(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])));
        assert!(approved_is_enabled(Some(&[0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])));
        assert!(!approved_is_enabled(Some(&[0x03, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8])));
        assert!(!approved_is_enabled(Some(&[0x07, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])));

        let en = build_approved_blob(true);
        assert!(approved_is_enabled(Some(&en)));
        assert_eq!(en[0], 0x02);
        let dis = build_approved_blob(false);
        assert!(!approved_is_enabled(Some(&dis)));
        assert_eq!(dis[0], 0x03);
        assert_ne!(&dis[4..12], &[0u8; 8]);
    }

    #[test]
    fn protects_security_and_drivers() {
        assert!(is_protected_startup("SecurityHealth", r"%windir%\system32\SecurityHealthSystray.exe"));
        assert!(is_protected_startup("RtkAudUService", r"C:\Windows\System32\RtkAudUService64.exe"));
        assert!(is_protected_startup("Quasar", r"C:\Program Files\Quasar\quasar.exe"));
        assert!(!is_protected_startup("Discord", r"AppData\Local\Discord\Update.exe"));
        assert!(!is_protected_startup("Steam", r"C:\Program Files (x86)\Steam\steam.exe"));
    }

    #[test]
    fn validates_startup_ids() {
        assert!(set_startup_item_enabled("bad_id", false).is_err());
        assert!(set_startup_item_enabled("hkcr:Foo", false).is_err());
        assert!(set_startup_item_enabled("hkcu:", false).is_err());
        assert!(set_startup_item_enabled("hkcu:__arbiter_nonexistent_item__", false).is_err());
    }

    #[test]
    fn live_startup_items_query() {
        let items = list_startup_items();
        for item in &items {
            assert!(item.id.starts_with("hkcu:") || item.id.starts_with("hklm:"));
            assert!(!item.name.is_empty());
            assert!(!item.command.is_empty());
            assert!(matches!(item.impact.as_str(), "High" | "Medium" | "Low"));
            assert!(matches!(item.location.as_str(), "HKCU Run" | "HKLM Run"));
        }
        println!("Found {} startup items", items.len());
    }
}
