# Security Policy & Windows Trust Boundaries

**Quasar** is a system-level Windows 11 resource governor. Because it interacts directly with NT process scheduling, memory priority, Job Objects, DXGI/GPU sensors, network configuration, and power management APIs, its security architecture is built around **least privilege**, **strict Ring-3 isolation**, and **immutable kernel safety invariants**.

---

## Supported Versions

| Version | Supported | Target Platform |
| :--- | :---: | :--- |
| `4.0.x` | Yes | Windows 11 (`22H2`, `23H2`, `24H2`, `25H2+`, `x86_64`) |
| `< 4.0` | No | Legacy snapshots |

---

## 1. Zero-Driver Ring-3 Architecture (HVCI & Anti-Cheat Safe)

Many legacy system utilities install custom Ring-0 kernel drivers (`.sys`) that widen the kernel attack surface (BYOVD) and conflict with modern Windows security protections.

**Quasar ships zero kernel drivers and performs zero code injection:**
- **100% User-Mode (Ring 3)**: All telemetry and controls use official Win32 APIs (`kernel32.dll`, `advapi32.dll`, `user32.dll`, `dwmapi.dll`, `dxgi.dll`), native NT system calls (`ntdll.dll`), Windows Power Manager (`powrprof.dll`), Windows CIM/PowerShell network cmdlets, and optional dynamic user-mode vendor libraries (`atiadlxx.dll` / `nvml.dll`) via `LoadLibraryW`.
- **HVCI / Core Isolation & Secure Boot Compatible**: Runs natively with Memory Integrity (HVCI), Kernel-mode Hardware-enforced Stack Protection, and Driver Signature Enforcement enabled.
- **Zero Process Injection or Hooking**: Never calls `WriteProcessMemory`, `ReadProcessMemory`, `CreateRemoteThread`, `QueueUserAPC`, or `SetWindowsHookEx`.
- **Anti-Cheat Safe**: Refuses to open or modify anti-cheat services or protected game processes (enforced by the Protected Process Shield below).

---

## 2. Privilege Model & Windows Token Matrix

### Default `asInvoker` Execution
By default, Quasar launches as a standard user token (`asInvoker`):
- Preserves Windows **User Interface Privilege Isolation (UIPI)** and Explorer shell integration.
- Reads full CPU/GPU/memory/storage/network telemetry and governs all processes owned by the current user session.
- Never crashes or panics on `ERROR_ACCESS_DENIED` (`5`) or `STATUS_PRIVILEGE_NOT_HELD` (`0xC0000061`); restricted operations surface an inline **Elevate Now (UAC)** option and log clean diagnostics in the Decision Ledger.

### Optional Administrator Elevation (`runas` / Opt-In Task Scheduler)
- **On-Demand Elevation**: Clicking **Elevate Now (UAC)** spawns an elevated instance via `ShellExecuteW("runas")` on the current executable and exits the un-elevated process cleanly.
- **Opt-In Auto-Elevate at Login**: Disabled by default. When explicitly enabled while elevated, Quasar registers a reversible Windows Task Scheduler entry (`/SC ONLOGON /RL HIGHEST`) via `schtasks.exe` (`CREATE_NO_WINDOW`) pointing strictly to the current executable path, and removes it cleanly when toggled off.
- On startup, `sys::privileges::init_privileges()` checks `TokenElevation` and enables only the needed token privileges (`LookupPrivilegeValueW` + `AdjustTokenPrivileges`, verifying `GetLastError() == ERROR_SUCCESS`):

| Windows Token Privilege | Standard (`asInvoker`) | Elevated (Admin) | Capability Unlocked in Quasar |
| :--- | :---: | :---: | :--- |
| `SeDebugPrivilege` | `false` | `true` | Manage non-protected background services and cross-session processes (bounded by Windows PPL). |
| `SeIncreaseBasePriorityPrivilege` | `false` | `true` | Assign `HIGH_PRIORITY_CLASS` and `IoPriorityHigh` where explicitly requested (`REALTIME_PRIORITY_CLASS` remains permanently blocked). |
| `SeIncreaseWorkingSetPrivilege` | `false` | `true` | Guarded working-set trimming across eligible background processes during SmartTrim reclamation. |
| `SeProfileSingleProcessPrivilege` | `false` | `true` | Query 8-bucket Standby List memory breakdown (`P0–P7`) and execute guarded Standby List purges. |

---

## 3. Minimum Handle Access, Command Sanitization & RAII Guarantees

All `unsafe` Win32/NT/DXGI/DLL FFI calls are isolated inside `src-tauri/src/sys/`:
1. **Scoped Access Rights**: Process inspection uses `PROCESS_QUERY_LIMITED_INFORMATION`; scheduling mutations use `PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION`; Job Object caps request only the minimum Windows-required bits (`PROCESS_SET_QUOTA | PROCESS_TERMINATE`) without ever terminating processes or setting `KILL_ON_JOB_CLOSE`.
2. **RAII Handle & Library Drop Guards**: Every opened `HANDLE`, registry key, Job Object, and dynamically loaded vendor DLL (`atiadlxx.dll` / `nvml.dll`) is released unconditionally on `Drop`.
3. **Strict Input Allowlisting**: All system tools (`powershell.exe`, `netsh.exe`, `fsutil.exe`, `schtasks.exe`, `ipconfig.exe`) are invoked from `%SystemRoot%\System32` (never `PATH`) with `CREATE_NO_WINDOW` and strict allowlists / environment-variable parameter passing to prevent command injection.

---

## 4. Immutable Protected Process Shield

`src-tauri/src/sys/safety.rs` enforces a hardcoded, non-configurable denylist (`is_protected_process`) before any process mutation or working-set trim:

- **Kernel, Virtualization & Session Infrastructure**: PID `0`, PID `4`, `System`, `System Idle Process`, `Idle`, `Registry`, `Secure System`, `Memory Compression`, `vmmem`, `vmmemwsl`, `smss.exe`, `csrss.exe`, `wininit.exe`, `winlogon.exe`, `services.exe`, `lsass.exe`, `lsaiso.exe`, `fontdrvhost.exe`
- **Compositor & Real-Time Audio**: `dwm.exe`, `audiodg.exe`
- **Windows Security Stack**: `MsMpEng.exe`, `MsSense.exe`, `NisSrv.exe`, `SecurityHealthService.exe`
- **Anti-Cheat Services**: `vgc.exe`, `vgtray.exe`, `vgk.sys`, `EasyAntiCheat*`, `EAAntiCheat*`, `BEService*`, `BattlEye*`, `FaceIt*`
- **Self-Protection**: `quasar.exe`, `quasar-*.exe`, `arbiter.exe`, and `std::process::id()`

`REALTIME_PRIORITY_CLASS` (`0x00000100`) is unconditionally rejected in `sys::process_ctl`.

---

## 5. Local Storage & Zero Outbound Telemetry

- **Zero Telemetry / Zero Cloud**: Quasar sends no analytics, crash dumps, or update pings. Network probes are strictly user-controlled local RTT / DNS benchmark packets.
- **Local Config**: Settings and process rules are saved atomically (`config.json.tmp` → `config.json`) in `%APPDATA%\Arbiter\config.json` (kept compatible with v1–v3 configurations) with strict deserialization clamping.
- **Tauri v2 Capability Isolation**: IPC access is restricted to the local `main` window via `src-tauri/capabilities/default.json`.

---

## 6. Reporting a Vulnerability

Please **do not** open public GitHub issues for suspected security vulnerabilities.

1. Use **GitHub Private Vulnerability Reporting** (`Security` → `Report a vulnerability` on the repository).
2. Include the Quasar version, Windows 11 build (`winver`), privilege mode (`Standard` vs `Elevated`), and minimal reproduction steps.
3. Initial triage is targeted within **72 hours**, with coordinated disclosure once a fix is verified.
