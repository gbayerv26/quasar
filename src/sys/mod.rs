//! Arbiter Windows 11 kernel-interface layer.
//!
//! All `unsafe` Win32 / NT FFI lives in this module tree. Everything exported here is
//! safe to call from any thread and returns graceful `Result`s when un-elevated.

pub mod types;
pub use types::*;

pub mod game_detect;
pub mod gpu;
pub mod interrupts;
pub mod jobs;
pub mod memory;
pub mod network;
pub mod power;
pub mod privileges;
pub mod process_ctl;
pub mod safety;
pub mod single_instance;
pub mod startup;
pub mod storage;
pub mod telemetry;
pub mod theme;
pub mod topology;
pub mod updater;

mod nt;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Registry::{RegGetValueW, HKEY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_ACCESS_RIGHTS};

/// RAII owner of a kernel `HANDLE`; closes on drop. Never leaks.
pub(crate) struct OwnedHandle(HANDLE);

impl OwnedHandle {
    #[inline]
    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0 .0.is_null() {
            // SAFETY: we exclusively own this handle.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Open a process with the given access mask, wrapped in an RAII guard.
pub(crate) fn open_process(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Result<OwnedHandle, String> {
    // SAFETY: plain Win32 call; the returned handle is immediately owned.
    unsafe { OpenProcess(access, false, pid) }
        .map(OwnedHandle)
        .map_err(|e| format!("OpenProcess(PID {pid}) failed: {}", win_msg(&e)))
}

/// Human-friendly message for a `windows::core::Error`, hinting at elevation when relevant.
pub(crate) fn win_msg(e: &windows::core::Error) -> String {
    let code = e.code().0 as u32;
    // E_ACCESSDENIED / HRESULT_FROM_WIN32(ERROR_ACCESS_DENIED) / ERROR_PRIVILEGE_NOT_HELD
    if code == 0x8007_0005 || code == 0x8007_0522 {
        "access denied (run Arbiter elevated to manage this process)".into()
    } else {
        format!("{} (0x{code:08X})", e.message().trim())
    }
}

/// NUL-terminated UTF-16 buffer.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// UTF-16 slice (possibly NUL-terminated) to `String`.
pub(crate) fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub(crate) fn reg_read_string(root: HKEY, subkey: &str, value: &str) -> Option<String> {
    let (sk, vn) = (wide(subkey), wide(value));
    let mut buf = vec![0u16; 512];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: buffer and length are valid; RegGetValueW NUL-terminates REG_SZ.
    let rc = unsafe {
        RegGetValueW(
            root,
            PCWSTR(sk.as_ptr()),
            PCWSTR(vn.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    rc.is_ok().then(|| from_wide(&buf).trim().to_string())
}

pub(crate) fn reg_read_dword(root: HKEY, subkey: &str, value: &str) -> Option<u32> {
    let (sk, vn) = (wide(subkey), wide(value));
    let mut v = 0u32;
    let mut len = 4u32;
    // SAFETY: valid out-pointer of 4 bytes.
    let rc = unsafe {
        RegGetValueW(
            root,
            PCWSTR(sk.as_ptr()),
            PCWSTR(vn.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut v as *mut u32).cast()),
            Some(&mut len),
        )
    };
    rc.is_ok().then_some(v)
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) const MB: f64 = 1024.0 * 1024.0;

/// `CREATE_NO_WINDOW`: every spawned console tool must use this (zero console flashes).
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Resolve `%SystemRoot%\System32\<program>` (absolute path, never `PATH` lookup).
fn system32_exe(program: &str) -> Result<std::path::PathBuf, String> {
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut path = [0u16; 260];
    // SAFETY: valid output buffer.
    let n = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
    if n == 0 || n >= path.len() {
        return Err("Cannot locate Windows system directory".into());
    }
    Ok(std::path::PathBuf::from(String::from_utf16_lossy(&path[..n])).join(program))
}

/// Run a binary from `%SystemRoot%\System32` (absolute path, never `PATH` lookup) with a fixed,
/// caller-allowlisted argument vector and no console window. Returns trimmed stdout on success.
pub(crate) fn run_system(program: &str, args: &[&str]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let exe = system32_exe(program)?;
    let out = std::process::Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        Err(format!(
            "{program} {}: {stdout} {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Run a fixed PowerShell script (callers must only interpolate strictly validated tokens).
pub(crate) fn run_powershell(script: &str) -> Result<String, String> {
    run_system(
        r"WindowsPowerShell\v1.0\powershell.exe",
        &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script],
    )
}

/// Run a fixed PowerShell script with validated environment variables (zero shell-quoting hazards).
pub(crate) fn run_powershell_env(script: &str, envs: &[(&str, &str)]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let exe = system32_exe(r"WindowsPowerShell\v1.0\powershell.exe")?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ])
    .creation_flags(CREATE_NO_WINDOW);
    for &(k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        Err(format!(
            "powershell.exe {}: {stdout} {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

pub(crate) fn is_elevated() -> bool {
    privileges::get_privilege_status().is_elevated
}

/// RAII registry key; closes on drop.
pub(crate) struct RegKey(HKEY);

impl Drop for RegKey {
    fn drop(&mut self) {
        // SAFETY: we exclusively own this opened key.
        unsafe {
            let _ = windows::Win32::System::Registry::RegCloseKey(self.0);
        }
    }
}

impl RegKey {
    pub(crate) fn open(root: HKEY, subkey: &str) -> Option<Self> {
        use windows::Win32::System::Registry::{RegOpenKeyExW, KEY_READ};
        let sk = wide(subkey);
        let mut h = HKEY::default();
        // SAFETY: valid NUL-terminated subkey and out-pointer.
        let rc = unsafe { RegOpenKeyExW(root, PCWSTR(sk.as_ptr()), 0, KEY_READ, &mut h) };
        rc.is_ok().then_some(Self(h))
    }

    pub(crate) fn subkeys(&self) -> Vec<String> {
        use windows::Win32::System::Registry::RegEnumKeyExW;
        let mut out = Vec::new();
        for i in 0..4096u32 {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            // SAFETY: valid buffer and length.
            let rc = unsafe {
                RegEnumKeyExW(self.0, i, windows::core::PWSTR(name.as_mut_ptr()), &mut len, None, windows::core::PWSTR::null(), None, None)
            };
            if rc.is_err() {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        out
    }

    /// All values as `(name, reg_type, raw bytes)`.
    pub(crate) fn values(&self) -> Vec<(String, u32, Vec<u8>)> {
        use windows::Win32::System::Registry::RegEnumValueW;
        let mut out = Vec::new();
        for i in 0..4096u32 {
            let mut name = vec![0u16; 16384];
            let mut name_len = name.len() as u32;
            let mut data = vec![0u8; 8192];
            let mut data_len = data.len() as u32;
            let mut ty = 0u32;
            // SAFETY: valid buffers and lengths.
            let rc = unsafe {
                RegEnumValueW(
                    self.0,
                    i,
                    windows::core::PWSTR(name.as_mut_ptr()),
                    &mut name_len,
                    None,
                    Some(&mut ty),
                    Some(data.as_mut_ptr()),
                    Some(&mut data_len),
                )
            };
            if rc.0 == 234 {
                // ERROR_MORE_DATA: oversized value; skip it rather than truncate.
                continue;
            }
            if rc.is_err() {
                break;
            }
            data.truncate(data_len as usize);
            out.push((String::from_utf16_lossy(&name[..name_len as usize]), ty, data));
        }
        out
    }
}

/// Decode REG_SZ / REG_EXPAND_SZ raw bytes.
pub(crate) fn reg_bytes_to_string(data: &[u8]) -> String {
    let u: Vec<u16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    from_wide(&u)
}

pub(crate) fn reg_read_binary(root: HKEY, subkey: &str, value: &str) -> Option<Vec<u8>> {
    use windows::Win32::System::Registry::RRF_RT_REG_BINARY;
    let (sk, vn) = (wide(subkey), wide(value));
    let mut buf = vec![0u8; 256];
    let mut len = buf.len() as u32;
    // SAFETY: valid buffer and length.
    let rc = unsafe {
        RegGetValueW(root, PCWSTR(sk.as_ptr()), PCWSTR(vn.as_ptr()), RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
    };
    rc.is_ok().then(|| {
        buf.truncate(len as usize);
        buf
    })
}

fn reg_set_raw(root: HKEY, subkey: &str, value: &str, ty: u32, data: &[u8]) -> Result<(), String> {
    use windows::Win32::System::Registry::RegSetKeyValueW;
    let (sk, vn) = (wide(subkey), wide(value));
    // SAFETY: valid NUL-terminated strings and data slice.
    let rc = unsafe {
        RegSetKeyValueW(root, PCWSTR(sk.as_ptr()), PCWSTR(vn.as_ptr()), ty, Some(data.as_ptr().cast()), data.len() as u32)
    };
    if rc.is_ok() {
        Ok(())
    } else if rc.0 == 5 {
        Err("access denied (run Arbiter elevated to change this setting)".into())
    } else {
        Err(format!("RegSetKeyValueW({value}) failed: Win32 error {}", rc.0))
    }
}

pub(crate) fn reg_set_string(root: HKEY, subkey: &str, value: &str, data: &str) -> Result<(), String> {
    let bytes: Vec<u8> = wide(data).iter().flat_map(|c| c.to_le_bytes()).collect();
    reg_set_raw(root, subkey, value, windows::Win32::System::Registry::REG_SZ.0, &bytes)
}

pub(crate) fn reg_set_binary(root: HKEY, subkey: &str, value: &str, data: &[u8]) -> Result<(), String> {
    reg_set_raw(root, subkey, value, windows::Win32::System::Registry::REG_BINARY.0, data)
}

/// Delete a value; a missing value counts as success.
pub(crate) fn reg_delete_value(root: HKEY, subkey: &str, value: &str) -> Result<(), String> {
    use windows::Win32::System::Registry::RegDeleteKeyValueW;
    let (sk, vn) = (wide(subkey), wide(value));
    // SAFETY: valid NUL-terminated strings.
    let rc = unsafe { RegDeleteKeyValueW(root, PCWSTR(sk.as_ptr()), PCWSTR(vn.as_ptr())) };
    if rc.is_ok() || rc.0 == 2 {
        Ok(())
    } else if rc.0 == 5 {
        Err("access denied (run Arbiter elevated to change this setting)".into())
    } else {
        Err(format!("RegDeleteKeyValueW({value}) failed: Win32 error {}", rc.0))
    }
}
