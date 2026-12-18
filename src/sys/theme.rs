//! Windows 11 Light/Dark theme, Accent Color, and DWM Mica backdrop integration.

use super::reg_read_dword;
use super::types::WindowsThemeInfo;
use std::ffi::c_void;
use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW,
    DWMWINDOWATTRIBUTE, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DWM_SYSTEMBACKDROP_TYPE,
};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const DWM_KEY: &str = r"Software\Microsoft\Windows\DWM";
const DWMWA_MICA_EFFECT_LEGACY: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(1029);

pub fn read_windows_theme() -> WindowsThemeInfo {
    let is_dark = reg_read_dword(HKEY_CURRENT_USER, PERSONALIZE_KEY, "AppsUseLightTheme")
        .map(|v| v == 0)
        .unwrap_or(true);

    // DWM\AccentColor is stored as ABGR (0xAABBGGRR); ColorizationColor fallback is ARGB (0xAARRGGBB).
    let accent_hex = if let Some(abgr) = reg_read_dword(HKEY_CURRENT_USER, DWM_KEY, "AccentColor") {
        let r = abgr & 0xFF;
        let g = (abgr >> 8) & 0xFF;
        let b = (abgr >> 16) & 0xFF;
        format!("#{r:02X}{g:02X}{b:02X}")
    } else if let Some(argb) = reg_read_dword(HKEY_CURRENT_USER, DWM_KEY, "ColorizationColor") {
        let r = (argb >> 16) & 0xFF;
        let g = (argb >> 8) & 0xFF;
        let b = argb & 0xFF;
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        "#0078D4".into()
    };

    WindowsThemeInfo { is_dark, accent_hex }
}

/// Apply native Windows 11 Mica backdrop and dark/light titlebar attribute to an HWND.
/// Kept for v2 compatibility; delegates to [`apply_window_backdrop`].
pub fn apply_window_mica(hwnd_raw: isize, is_dark: bool) {
    apply_window_backdrop(hwnd_raw, is_dark, "mica");
}

/// Map an Arbiter surface material to the DWM system backdrop type.
/// Unknown materials fall back to Mica (the safe Windows 11 default).
fn backdrop_for(material: &str) -> DWM_SYSTEMBACKDROP_TYPE {
    match material {
        "liquidGlass" | "iosGlass" => DWMSBT_TRANSIENTWINDOW, // Acrylic
        "solid" => DWMSBT_NONE,
        _ => DWMSBT_MAINWINDOW, // "mica"
    }
}

/// Apply a Windows 11 system backdrop (`"liquidGlass"` Acrylic | `"mica"` | `"solid"`) plus the
/// immersive dark/light titlebar attribute. A zero HWND is a safe no-op.
pub fn apply_window_backdrop(hwnd_raw: isize, is_dark: bool, material: &str) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);
    let dark = BOOL::from(is_dark);
    let corner = DWMWCP_ROUND.0;
    // SAFETY: valid DWM attributes and 4-byte values.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const BOOL).cast(),
            std::mem::size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    }

    let kind = backdrop_for(material);
    let backdrop = kind.0;
    // SAFETY: DWMWA_SYSTEMBACKDROP_TYPE (38) expects a 4-byte DWM_SYSTEMBACKDROP_TYPE on Win11 22H2+.
    let res = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&backdrop as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
    if res.is_err() {
        // Fallback for Windows 11 21H2 (Build 22000): only legacy Mica on/off exists.
        let enable = i32::from(kind != DWMSBT_NONE);
        // SAFETY: legacy undocumented-but-stable attribute 1029 takes a 4-byte BOOL.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_MICA_EFFECT_LEGACY,
                (&enable as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_mapping() {
        assert_eq!(backdrop_for("liquidGlass"), DWMSBT_TRANSIENTWINDOW);
        assert_eq!(backdrop_for("iosGlass"), DWMSBT_TRANSIENTWINDOW);
        assert_eq!(backdrop_for("mica"), DWMSBT_MAINWINDOW);
        assert_eq!(backdrop_for("solid"), DWMSBT_NONE);
        assert_eq!(backdrop_for("bogus"), DWMSBT_MAINWINDOW);
        apply_window_backdrop(0, true, "liquidGlass");
    }

    #[test]
    fn live_theme_query() {
        let t = read_windows_theme();
        assert_eq!(t.accent_hex.len(), 7);
        assert!(t.accent_hex.starts_with('#'));
        assert!(t.accent_hex[1..].chars().all(|c| c.is_ascii_hexdigit()));
        // Zero HWND must be a safe no-op.
        apply_window_mica(0, t.is_dark);
        println!("Theme: is_dark={} accent={}", t.is_dark, t.accent_hex);
    }
}
