//! Token privileges, UAC elevation, and HKCU autostart.

use super::{from_wide, reg_read_string, wide, OwnedHandle};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_NOT_ALL_ASSIGNED, HANDLE, HWND, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, GetTokenInformation, LookupPrivilegeValueW, TokenElevation, TokenPrivileges,
    LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_ELEVATION, TOKEN_PRIVILEGES,
    TOKEN_QUERY,
};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
    REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::types::PrivilegeStatus;

const SE_DEBUG: &str = "SeDebugPrivilege";
const SE_INC_BASE_PRIORITY: &str = "SeIncreaseBasePriorityPrivilege";
const SE_INC_WORKING_SET: &str = "SeIncreaseWorkingSetPrivilege";
const SE_PROF_SINGLE_PROCESS: &str = "SeProfileSingleProcessPrivilege";
const ALL: [&str; 4] = [SE_DEBUG, SE_INC_BASE_PRIORITY, SE_INC_WORKING_SET, SE_PROF_SINGLE_PROCESS];

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Quasar";
const ELEVATED_TASK_NAME: &str = "QuasarElevatedBoot";

fn open_own_token(access: windows::Win32::Security::TOKEN_ACCESS_MASK) -> Option<OwnedHandle> {
    let mut h = HANDLE::default();
    // SAFETY: pseudo-handle for current process; token handle is immediately owned.
    unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut h) }.ok()?;
    Some(OwnedHandle(h))
}

fn lookup_luid(name: &str) -> Option<LUID> {
    let n = wide(name);
    let mut luid = LUID::default();
    // SAFETY: valid NUL-terminated name and out-pointer.
    unsafe { LookupPrivilegeValueW(PCWSTR::null(), PCWSTR(n.as_ptr()), &mut luid) }.ok()?;
    Some(luid)
}

/// Enable a single privilege on our own token. `true` only if actually granted.
pub(crate) fn enable_privilege(name: &str) -> bool {
    let (Some(tok), Some(luid)) = (open_own_token(TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY), lookup_luid(name)) else {
        return false;
    };
    let tp = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
    };
    // SAFETY: valid token handle and TOKEN_PRIVILEGES struct.
    let ok = unsafe { AdjustTokenPrivileges(tok.raw(), false, Some(&tp), 0, None, None) }.is_ok();
    // AdjustTokenPrivileges "succeeds" with ERROR_NOT_ALL_ASSIGNED when the token lacks it.
    ok && unsafe { GetLastError() } != ERROR_NOT_ALL_ASSIGNED
}

/// Try to enable all governor privileges (silently skipped when un-elevated), then report.
pub fn init_privileges() -> PrivilegeStatus {
    for p in ALL {
        enable_privilege(p);
    }
    get_privilege_status()
}

fn is_elevated() -> bool {
    let Some(tok) = open_own_token(TOKEN_QUERY) else { return false };
    let mut el = TOKEN_ELEVATION::default();
    let mut ret = 0u32;
    // SAFETY: out-buffer sized to TOKEN_ELEVATION.
    unsafe {
        GetTokenInformation(
            tok.raw(),
            TokenElevation,
            Some((&mut el as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret,
        )
    }
    .is_ok()
        && el.TokenIsElevated != 0
}

/// Enabled privileges currently held in our token.
fn enabled_luids() -> Vec<LUID> {
    let Some(tok) = open_own_token(TOKEN_QUERY) else { return Vec::new() };
    let mut need = 0u32;
    // SAFETY: size probe with null buffer (expected to fail with the required size).
    let _ = unsafe { GetTokenInformation(tok.raw(), TokenPrivileges, None, 0, &mut need) };
    if need == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u64; (need as usize).div_ceil(8)];
    // SAFETY: buffer is at least `need` bytes and 8-byte aligned.
    if unsafe { GetTokenInformation(tok.raw(), TokenPrivileges, Some(buf.as_mut_ptr().cast()), need, &mut need) }
        .is_err()
    {
        return Vec::new();
    }
    // SAFETY: kernel filled a TOKEN_PRIVILEGES header followed by PrivilegeCount entries.
    unsafe {
        let tp = &*(buf.as_ptr() as *const TOKEN_PRIVILEGES);
        let arr = std::slice::from_raw_parts(tp.Privileges.as_ptr(), tp.PrivilegeCount as usize);
        arr.iter().filter(|a| (a.Attributes & SE_PRIVILEGE_ENABLED).0 != 0).map(|a| a.Luid).collect()
    }
}

pub fn get_privilege_status() -> PrivilegeStatus {
    let enabled = enabled_luids();
    let has = |name: &str| {
        lookup_luid(name)
            .map(|l| enabled.iter().any(|e| e.LowPart == l.LowPart && e.HighPart == l.HighPart))
            .unwrap_or(false)
    };
    PrivilegeStatus {
        is_elevated: is_elevated(),
        se_debug: has(SE_DEBUG),
        se_increase_base_priority: has(SE_INC_BASE_PRIORITY),
        se_inc_working_set: has(SE_INC_WORKING_SET),
        se_profile_single_process: has(SE_PROF_SINGLE_PROCESS),
    }
}

pub(crate) fn current_exe_path() -> Result<String, String> {
    let mut buf = vec![0u16; 32768];
    // SAFETY: valid output slice.
    let n = unsafe { GetModuleFileNameW(None, &mut buf) } as usize;
    if n == 0 || n >= buf.len() {
        return Err("GetModuleFileNameW failed".into());
    }
    Ok(from_wide(&buf[..n]))
}

/// Launch an elevated copy of this executable via the UAC "runas" verb.
/// The caller is responsible for exiting the current instance on `Ok`.
pub fn relaunch_elevated() -> Result<(), String> {
    let exe = wide(&current_exe_path()?);
    // SAFETY: all strings NUL-terminated and alive for the call.
    let r = unsafe {
        ShellExecuteW(HWND::default(), w!("runas"), PCWSTR(exe.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
    };
    let code = r.0 as isize;
    if code > 32 {
        Ok(())
    } else if code == 5 || code == 1223 {
        Err("Elevation was cancelled by the user".into())
    } else {
        Err(format!("ShellExecuteW(runas) failed (code {code})"))
    }
}

pub fn get_autostart() -> bool {
    reg_read_string(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE).is_some_and(|v| !v.is_empty())
}

pub fn set_autostart(enabled: bool) -> Result<bool, String> {
    let cmd_wide = if enabled {
        Some(wide(&format!("\"{}\" --minimized", current_exe_path()?)))
    } else {
        None
    };
    let sk = wide(RUN_KEY);
    let vn = wide(RUN_VALUE);
    let mut key = HKEY::default();
    // SAFETY: valid strings and out-pointer; key closed below.
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sk.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
    };
    if rc.is_err() {
        return Err(format!("RegCreateKeyExW(HKCU\\{RUN_KEY}) failed: {}", rc.0));
    }
    let rc = if let Some(cmd) = cmd_wide {
        // SAFETY: REG_SZ bytes including the trailing NUL.
        let bytes = unsafe { std::slice::from_raw_parts(cmd.as_ptr().cast::<u8>(), cmd.len() * 2) };
        unsafe { RegSetValueExW(key, PCWSTR(vn.as_ptr()), 0, REG_SZ, Some(bytes)) }
    } else {
        let rc = unsafe { RegDeleteValueW(key, PCWSTR(vn.as_ptr())) };
        if rc == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND {
            windows::Win32::Foundation::ERROR_SUCCESS
        } else {
            rc
        }
    };
    // SAFETY: key opened above.
    unsafe {
        let _ = RegCloseKey(key);
    }
    if rc.is_err() {
        return Err(format!("Updating HKCU Run\\{RUN_VALUE} failed: {}", rc.0));
    }
    Ok(get_autostart())
}

/// Check whether the native Windows Task Scheduler elevated logon task (`ArbiterElevatedBoot`)
/// is installed (zero UAC prompt at Windows login).
pub fn get_elevated_autostart() -> bool {
    super::run_system("schtasks.exe", &["/Query", "/TN", ELEVATED_TASK_NAME]).is_ok()
}

/// Create or remove the native Windows Task Scheduler `/SC ONLOGON /RL HIGHEST` task
/// (`ArbiterElevatedBoot`) so Arbiter launches silently elevated at login without UAC prompts.
pub fn set_elevated_autostart(enabled: bool) -> Result<bool, String> {
    if !is_elevated() {
        return Err(
            "Administrator privileges are required to configure Auto-Elevate at Login (Task Scheduler /RL HIGHEST)".into(),
        );
    }
    if enabled {
        let exe = current_exe_path()?;
        if exe.is_empty() || exe.contains('"') || exe.chars().any(char::is_control) {
            return Err("Current executable path cannot be safely registered in Task Scheduler".into());
        }
        let target = format!("\"{exe}\" --minimized");
        super::run_system(
            "schtasks.exe",
            &[
                "/Create",
                "/F",
                "/TN",
                ELEVATED_TASK_NAME,
                "/SC",
                "ONLOGON",
                "/RL",
                "HIGHEST",
                "/TR",
                &target,
            ],
        )?;
        let verified = get_elevated_autostart();
        if !verified {
            return Err(format!(
                "Task Scheduler did not report '{ELEVATED_TASK_NAME}' after creation"
            ));
        }
        Ok(true)
    } else {
        if get_elevated_autostart() {
            super::run_system("schtasks.exe", &["/Delete", "/F", "/TN", ELEVATED_TASK_NAME])?;
        }
        let verified = get_elevated_autostart();
        if verified {
            return Err(format!(
                "Task Scheduler still reports '{ELEVATED_TASK_NAME}' after deletion"
            ));
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privilege_status_is_consistent() {
        let s = init_privileges();
        // Debug privilege can only ever be granted to elevated tokens.
        if !s.is_elevated {
            assert!(!s.se_debug);
        }
        assert!(current_exe_path().unwrap().to_lowercase().ends_with(".exe"));
    }

    #[test]
    fn elevated_autostart_query_and_elevation_guard() {
        let current = get_elevated_autostart();
        if !is_elevated() {
            let err = set_elevated_autostart(true).unwrap_err();
            assert!(
                err.to_ascii_lowercase().contains("administrator"),
                "expected elevation error, got: {err}"
            );
            let err_off = set_elevated_autostart(false).unwrap_err();
            assert!(
                err_off.to_ascii_lowercase().contains("administrator"),
                "expected elevation error, got: {err_off}"
            );
        }
        println!("Elevated autostart ({ELEVATED_TASK_NAME}) present={current}");
    }
}
