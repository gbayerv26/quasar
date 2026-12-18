//! Self-updating engine backed by Windows native WinHTTP (TLS 1.2/1.3) and BCrypt SHA-256.
//!
//! Works identically for both Installed (`C:\Program Files\Quasar\quasar.exe`) and Portable
//! executables: downloads the latest GitHub Release binary + companion `.sha256`, verifies
//! cryptographic integrity and Windows PE header, performs an atomic rename-swap on NTFS
//! (`current.exe` -> `current.exe.old`, `new.tmp` -> `current.exe`) with instant rollback on
//! failure, updates Add/Remove Programs metadata when installed, and relaunches seamlessly.

use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use serde::Deserialize;
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts, URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::Security::Cryptography::{
    BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash,
    BCryptHashData, BCryptOpenAlgorithmProvider, BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE,
    BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS, BCRYPT_SHA256_ALGORITHM,
};

use super::privileges::current_exe_path;
use super::wide;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const GITHUB_LATEST_URL: &str = "https://api.github.com/repos/gbayerv26/quasar/releases/latest";
const MAX_JSON_BYTES: usize = 1024 * 1024;
const MAX_EXE_BYTES: usize = 64 * 1024 * 1024;
const MIN_EXE_BYTES: usize = 2 * 1024 * 1024;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseUpdateInfo {
    pub version: String,
    pub tag_name: String,
    pub release_url: String,
    pub asset_name: String,
    pub download_url: String,
    pub sha256_url: String,
    pub notes_summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate { current: String },
    UpdateAvailable(ReleaseUpdateInfo),
}

/* ============================================================================
   SemVer, URL Allowlist, Release JSON & SHA-256 Parsing (Pure & Unit-Tested)
   ============================================================================ */

pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    match (parse_semver(candidate), parse_semver(current)) {
        (Some(c), Some(cur)) => c > cur,
        _ => false,
    }
}

/// Strictly allow only official GitHub HTTPS release endpoints & CDN hosts.
pub fn validate_github_https_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return Err("Refused non-HTTPS update URL".into());
    }
    let rest = &trimmed["https://".len()..];
    let host_end = rest.find('/').unwrap_or(rest.len());
    let host = rest[..host_end].to_ascii_lowercase();
    let path = &rest[host_end..];

    let allowed = match host.as_str() {
        "api.github.com" => path.starts_with("/repos/gbayerv26/quasar/"),
        "github.com" => path.starts_with("/gbayerv26/quasar/"),
        "objects.githubusercontent.com" | "release-assets.githubusercontent.com" => true,
        _ => false,
    };
    if !allowed {
        return Err(format!("Refused untrusted update host: {host}"));
    }
    Ok(())
}

pub fn parse_sha256_text(text: &str) -> Option<String> {
    let token = text.split_whitespace().next()?;
    if token.len() == 64 && token.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

pub fn parse_github_release_json(json_bytes: &[u8]) -> Result<ReleaseUpdateInfo, String> {
    let rel: GhRelease = serde_json::from_slice(json_bytes)
        .map_err(|e| format!("Failed parsing GitHub Release JSON: {e}"))?;
    if rel.draft || rel.prerelease {
        return Err("Latest GitHub release is marked draft or prerelease".into());
    }
    let (maj, min, pat) = parse_semver(&rel.tag_name)
        .ok_or_else(|| format!("Unrecognized release tag version: {}", rel.tag_name))?;
    let version = format!("{maj}.{min}.{pat}");

    // Prefer standalone Portable exe for atomic in-place self-swap (identical binary for Installed & Portable).
    let exe_asset = rel
        .assets
        .iter()
        .find(|a| {
            let l = a.name.to_ascii_lowercase();
            l.ends_with(".exe") && l.contains("portable")
        })
        .or_else(|| {
            rel.assets.iter().find(|a| {
                let l = a.name.to_ascii_lowercase();
                l.ends_with(".exe") && !l.contains("setup") && !l.contains("installer")
            })
        })
        .ok_or_else(|| "Release does not contain a standalone Windows executable asset".to_string())?;

    let expected_sha_name = format!("{}.sha256", exe_asset.name);
    let sha_asset = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(&expected_sha_name))
        .ok_or_else(|| format!("Release is missing required checksum asset {expected_sha_name}"))?;

    validate_github_https_url(&exe_asset.browser_download_url)?;
    validate_github_https_url(&sha_asset.browser_download_url)?;

    let notes_summary = rel
        .body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('|'))
        .take(3)
        .collect::<Vec<_>>()
        .join(" ");

    Ok(ReleaseUpdateInfo {
        version,
        tag_name: rel.tag_name,
        release_url: if rel.html_url.is_empty() {
            "https://github.com/gbayerv26/quasar/releases/latest".into()
        } else {
            rel.html_url
        },
        asset_name: exe_asset.name.clone(),
        download_url: exe_asset.browser_download_url.clone(),
        sha256_url: sha_asset.browser_download_url.clone(),
        notes_summary,
    })
}

/* ============================================================================
   Native Windows BCrypt SHA-256 (FIPS-validated, zero external crypto crates)
   ============================================================================ */

pub fn sha256_hex(data: &[u8]) -> Result<String, String> {
    let mut alg = BCRYPT_ALG_HANDLE::default();
    // SAFETY: valid out-pointer and documented algorithm constant.
    unsafe {
        BCryptOpenAlgorithmProvider(
            &mut alg,
            BCRYPT_SHA256_ALGORITHM,
            None,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        )
    }
    .ok()
    .map_err(|e| format!("BCryptOpenAlgorithmProvider(SHA256) failed: {e}"))?;

    let mut hash = BCRYPT_HASH_HANDLE::default();
    let res = (|| -> Result<String, String> {
        // SAFETY: valid algorithm handle; Windows allocates hash object when buffer is None.
        unsafe { BCryptCreateHash(alg, &mut hash, None, None, 0) }
            .ok()
            .map_err(|e| format!("BCryptCreateHash failed: {e}"))?;
        // SAFETY: BCryptHashData takes a mutable slice signature in windows-rs but does not mutate input.
        let mut cursor = data;
        while !cursor.is_empty() {
            let chunk_len = cursor.len().min(4 * 1024 * 1024);
            // SAFETY: valid hash handle and read-only slice bounded by chunk_len.
            unsafe {
                BCryptHashData(
                    hash,
                    std::slice::from_raw_parts(cursor.as_ptr(), chunk_len),
                    0,
                )
            }
            .ok()
            .map_err(|e| format!("BCryptHashData failed: {e}"))?;
            cursor = &cursor[chunk_len..];
        }
        let mut digest = [0u8; 32];
        // SAFETY: valid hash handle and exact 32-byte SHA-256 output buffer.
        unsafe { BCryptFinishHash(hash, &mut digest, 0) }
            .ok()
            .map_err(|e| format!("BCryptFinishHash failed: {e}"))?;
        let mut hex = String::with_capacity(64);
        for b in digest {
            hex.push_str(&format!("{b:02x}"));
        }
        Ok(hex)
    })();

    if !hash.0.is_null() {
        // SAFETY: valid hash handle opened above.
        unsafe {
            let _ = BCryptDestroyHash(hash);
        }
    }
    if !alg.0.is_null() {
        // SAFETY: valid algorithm handle opened above.
        unsafe {
            let _ = BCryptCloseAlgorithmProvider(alg, 0);
        }
    }
    res
}

/* ============================================================================
   Native Windows WinHTTP HTTPS Client (TLS 1.2/1.3 + Automatic System Proxy)
   ============================================================================ */

struct WinHttpHandle(*mut c_void);
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: exclusively owned WinHTTP handle.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn winhttp_get_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    validate_github_https_url(url)?;

    let url_w = wide(url);
    let mut host_buf = vec![0u16; 256];
    let mut path_buf = vec![0u16; 2048];
    let mut comps = URL_COMPONENTS {
        dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: windows::core::PWSTR(host_buf.as_mut_ptr()),
        dwHostNameLength: host_buf.len() as u32,
        lpszUrlPath: windows::core::PWSTR(path_buf.as_mut_ptr()),
        dwUrlPathLength: path_buf.len() as u32,
        ..Default::default()
    };
    // SAFETY: valid URL slice and output buffers.
    unsafe { WinHttpCrackUrl(&url_w[..url_w.len() - 1], 0, &mut comps) }
        .map_err(|e| format!("WinHttpCrackUrl failed: {e}"))?;

    let host_len = comps.dwHostNameLength as usize;
    let path_len = comps.dwUrlPathLength as usize;
    let mut host_w = host_buf[..host_len].to_vec();
    host_w.push(0);
    let mut path_w = path_buf[..path_len].to_vec();
    if path_w.is_empty() {
        path_w.push('/' as u16);
    }
    path_w.push(0);

    let ua = wide(&format!("Quasar/{CURRENT_VERSION}"));
    // SAFETY: valid NUL-terminated User-Agent.
    let h_session = unsafe {
        WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if h_session.is_null() {
        return Err("WinHttpOpen failed".into());
    }
    let session = WinHttpHandle(h_session);
    // SAFETY: valid session handle; 8s resolve, 10s connect, 15s send, 45s receive.
    unsafe {
        let _ = WinHttpSetTimeouts(session.0, 8_000, 10_000, 15_000, 45_000);
    }

    let port = if comps.nPort == 0 { 443 } else { comps.nPort };
    // SAFETY: valid session handle and NUL-terminated host.
    let h_conn = unsafe { WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), port, 0) };
    if h_conn.is_null() {
        return Err("WinHttpConnect failed".into());
    }
    let conn = WinHttpHandle(h_conn);

    // SAFETY: valid connection handle, NUL-terminated GET & path, strict HTTPS flag.
    let h_req = unsafe {
        WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if h_req.is_null() {
        return Err("WinHttpOpenRequest failed".into());
    }
    let req = WinHttpHandle(h_req);

    let extra_headers = if url.starts_with("https://api.github.com/") {
        Some(wide("Accept: application/vnd.github+json\r\n"))
    } else {
        None
    };
    let hdr_slice = extra_headers.as_deref().map(|v| &v[..v.len() - 1]);
    // SAFETY: valid request handle and optional headers slice.
    unsafe { WinHttpSendRequest(req.0, hdr_slice, None, 0, 0, 0) }
        .map_err(|e| format!("HTTPS request failed (offline or blocked): {e}"))?;

    // SAFETY: valid request handle.
    unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) }
        .map_err(|e| format!("HTTPS response failed: {e}"))?;

    let mut status_code = 0u32;
    let mut status_len = std::mem::size_of::<u32>() as u32;
    // SAFETY: valid request handle and u32 out-buffer.
    unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status_code as *mut u32).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        )
    }
    .map_err(|e| format!("WinHttpQueryHeaders(STATUS_CODE) failed: {e}"))?;

    if status_code != 200 {
        return Err(format!("GitHub returned HTTP {status_code}"));
    }

    let mut out = Vec::new();
    loop {
        let mut avail = 0u32;
        // SAFETY: valid request handle.
        unsafe { WinHttpQueryDataAvailable(req.0, &mut avail) }
            .map_err(|e| format!("WinHttpQueryDataAvailable failed: {e}"))?;
        if avail == 0 {
            break;
        }
        let to_read = (avail as usize).min(64 * 1024);
        if out.len().saturating_add(to_read) > max_bytes {
            return Err(format!("Downloaded payload exceeded safety limit ({max_bytes} bytes)"));
        }
        let start = out.len();
        out.resize(start + to_read, 0);
        let mut read = 0u32;
        // SAFETY: valid buffer of `to_read` bytes.
        unsafe {
            WinHttpReadData(
                req.0,
                out[start..].as_mut_ptr().cast(),
                to_read as u32,
                &mut read,
            )
        }
        .map_err(|e| format!("WinHttpReadData failed: {e}"))?;
        out.truncate(start + read as usize);
        if read == 0 {
            break;
        }
    }
    Ok(out)
}

/* ============================================================================
   Public Update API: Cleanup, Check, Atomic Verified Swap & Relaunch
   ============================================================================ */

/// Remove any `<current_exe>.old` left behind after a previous self-update.
pub fn cleanup_previous_update_backup() {
    if let Ok(exe) = current_exe_path() {
        let old = PathBuf::from(format!("{exe}.old"));
        if old.exists() {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// Query GitHub Releases (`latest`) and compare against `CURRENT_VERSION`.
pub fn check_latest_release() -> Result<UpdateCheckOutcome, String> {
    let json = winhttp_get_bytes(GITHUB_LATEST_URL, MAX_JSON_BYTES)?;
    let info = parse_github_release_json(&json)?;
    if is_newer_version(&info.version, CURRENT_VERSION) {
        Ok(UpdateCheckOutcome::UpdateAvailable(info))
    } else {
        Ok(UpdateCheckOutcome::UpToDate {
            current: CURRENT_VERSION.to_string(),
        })
    }
}

/// Download the release binary + `.sha256`, verify SHA-256 & PE header, atomically swap the
/// running executable in-place (works for both Installed and Portable builds), update Windows
/// Add/Remove Programs version if installed, and launch the updated executable.
pub fn download_verify_and_apply_update(
    info: &ReleaseUpdateInfo,
    relaunch_minimized: bool,
) -> Result<String, String> {
    let sha_bytes = winhttp_get_bytes(&info.sha256_url, MAX_JSON_BYTES)?;
    let sha_text = String::from_utf8_lossy(&sha_bytes);
    let expected_hash = parse_sha256_text(&sha_text)
        .ok_or_else(|| "Release .sha256 checksum file had invalid format".to_string())?;

    let exe_bytes = winhttp_get_bytes(&info.download_url, MAX_EXE_BYTES)?;
    if exe_bytes.len() < MIN_EXE_BYTES || &exe_bytes[..2] != b"MZ" {
        return Err("Downloaded update failed Windows PE executable sanity check".into());
    }

    let actual_hash = sha256_hex(&exe_bytes)?;
    if actual_hash != expected_hash {
        return Err(format!(
            "SHA-256 verification failed! Expected {expected_hash}, got {actual_hash}"
        ));
    }

    let cur_exe = PathBuf::from(current_exe_path()?);
    let cur_dir = cur_exe
        .parent()
        .ok_or_else(|| "Could not determine executable directory".to_string())?;
    let tmp_path = cur_dir.join(format!(".quasar-update-{}.tmp", std::process::id()));
    let old_path = PathBuf::from(format!("{}.old", cur_exe.to_string_lossy()));

    std::fs::write(&tmp_path, &exe_bytes)
        .map_err(|e| format!("Failed staging verified update binary: {e}"))?;

    let _ = std::fs::remove_file(&old_path);
    if let Err(e) = std::fs::rename(&cur_exe, &old_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Failed preparing atomic executable swap: {e}"));
    }

    if let Err(e) = std::fs::rename(&tmp_path, &cur_exe) {
        // Immediate rollback so the user is never left without a working binary.
        let _ = std::fs::rename(&old_path, &cur_exe);
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Failed committing updated binary (rolled back safely): {e}"));
    }

    // Keep Windows Add/Remove Programs DisplayVersion in sync when installed in Program Files.
    let cur_lower = cur_exe.to_string_lossy().to_ascii_lowercase();
    if cur_lower.contains(r"\program files\quasar\") {
        let _ = Command::new("reg.exe")
            .args([
                "add",
                r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Quasar",
                "/v",
                "DisplayVersion",
                "/t",
                "REG_SZ",
                "/d",
                &info.version,
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }

    // Launch the newly updated executable seamlessly (preserving tray-minimized state).
    let mut cmd = Command::new(&cur_exe);
    cmd.current_dir(cur_dir);
    if relaunch_minimized {
        cmd.arg("--minimized");
    }
    cmd.arg(format!("--updated-from={CURRENT_VERSION}"));
    cmd.spawn()
        .map_err(|e| format!("Updated binary installed, but relaunch failed: {e}"))?;

    Ok(format!("Updated Quasar v{CURRENT_VERSION} -> v{}", info.version))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_ordering() {
        assert_eq!(parse_semver("v3.1.0"), Some((3, 1, 0)));
        assert_eq!(parse_semver("3.2.4"), Some((3, 2, 4)));
        assert!(is_newer_version("v3.2.0", "3.1.0"));
        assert!(is_newer_version("v4.0.0", "3.9.9"));
        assert!(!is_newer_version("v3.1.0", "3.1.0"));
        assert!(!is_newer_version("v3.0.9", "3.1.0"));
        assert!(!is_newer_version("invalid", "3.1.0"));
    }

    #[test]
    fn url_allowlist_blocks_non_https_and_foreign_hosts() {
        assert!(validate_github_https_url(GITHUB_LATEST_URL).is_ok());
        assert!(validate_github_https_url(
            "https://github.com/gbayerv26/quasar/releases/download/v3.2.0/Quasar-v3.2.0-Portable.exe"
        )
        .is_ok());
        assert!(validate_github_https_url(
            "https://objects.githubusercontent.com/github-production-release-asset/foo"
        )
        .is_ok());
        assert!(validate_github_https_url("http://github.com/gbayerv26/quasar/releases").is_err());
        assert!(validate_github_https_url("https://evil.example.com/quasar.exe").is_err());
        assert!(validate_github_https_url("https://github.com/otheruser/quasar/releases").is_err());
    }

    #[test]
    fn sha256_matches_standard_nist_vector() {
        assert_eq!(
            sha256_hex(b"abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            parse_sha256_text(
                "E2059D53417A73F3AB851D0B82276D667D504C957821E8C806B86CA704D6C983  Quasar-v3.0.0-Portable.exe"
            ),
            Some("e2059d53417a73f3ab851d0b82276d667d504c957821e8c806b86ca704d6c983".into())
        );
        assert_eq!(parse_sha256_text("not-a-hash"), None);
    }

    #[test]
    fn release_json_parser_selects_portable_exe_and_matching_sha256() {
        let sample = br###"{
            "tag_name": "v3.2.0",
            "html_url": "https://github.com/gbayerv26/quasar/releases/tag/v3.2.0",
            "body": "## Highlights\n- Faster updates\n- New telemetry",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "Quasar-v3.2.0-Setup.exe",
                    "browser_download_url": "https://github.com/gbayerv26/quasar/releases/download/v3.2.0/Quasar-v3.2.0-Setup.exe"
                },
                {
                    "name": "Quasar-v3.2.0-Portable.exe",
                    "browser_download_url": "https://github.com/gbayerv26/quasar/releases/download/v3.2.0/Quasar-v3.2.0-Portable.exe"
                },
                {
                    "name": "Quasar-v3.2.0-Portable.exe.sha256",
                    "browser_download_url": "https://github.com/gbayerv26/quasar/releases/download/v3.2.0/Quasar-v3.2.0-Portable.exe.sha256"
                }
            ]
        }"###;
        let info = parse_github_release_json(sample).unwrap();
        assert_eq!(info.version, "3.2.0");
        assert_eq!(info.asset_name, "Quasar-v3.2.0-Portable.exe");
        assert!(info.sha256_url.ends_with("Quasar-v3.2.0-Portable.exe.sha256"));
    }
}
