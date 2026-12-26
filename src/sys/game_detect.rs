//! Multi-signal Ring-3 Windows 11 game detector with per-(PID, create_time) caching.
//!
//! Combines six low-overhead signals without relying on a brittle static list of game titles:
//!   1. Strict non-game / launcher-helper / crash-handler denylist (zero false positives)
//!   2. Windows' own `HKCU\System\GameConfigStore\Children` catalog (`MatchedExeFullPath` & `ExeParentDirectory`)
//!   3. Game library & engine directory signatures (`\steamapps\common\`, `\games\`, `\xboxgames\`, Unreal `*-Win64-Shipping.exe`, etc.)
//!   4. Sibling engine/SDK files beside the exe (`UnityPlayer.dll`, `steam_api64.dll`, `EOSSDK`, `fmod`, `bink2`, `nvngx_dlss`, `PhysX`, `steam_appid.txt`, RPG Maker, Ren'Py, Godot `.pck`)
//!   5. Parent/grandparent game launcher process chain (`steam.exe`, `epicgameslauncher.exe`, `playnite`, `xboxapp`, etc.)
//!   6. Loaded 3D/game modules (`EnumProcessModulesEx`) + D3D fullscreen (`SHQueryUserNotificationState`) / multi-monitor borderless fullscreen window geometry.
//!
//! Once a PID is positively identified as a game, its `is_game` flag stays sticky until exit so
//! SmartTrim and ProBalance never trim or throttle it during alt-tabs or loading screens.

use super::process_ctl::open_for_query;
use super::types::ProcessEntry;
use super::{open_process, reg_read_string, RegKey};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::PWSTR;
use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::ProcessStatus::{EnumProcessModulesEx, GetModuleBaseNameW, LIST_MODULES_ALL};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::{
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId};

const GAME_CONFIG_STORE_KEY: &str = r"System\GameConfigStore\Children";
const CATALOG_REFRESH_INTERVAL: Duration = Duration::from_secs(300);
const MODULE_RECHECK_DELAY: Duration = Duration::from_secs(4);
const GAME_FOCUS_GRACE_MS: u64 = 120_000;
const MAX_MODULE_SCANS_PER_TICK: usize = 4;

const GAME_LAUNCHERS: &[&str] = &[
    "steam.exe",
    "epicgameslauncher.exe",
    "galaxyclient.exe",
    "eadesktop.exe",
    "origin.exe",
    "upc.exe",
    "ubisoftconnect.exe",
    "battlenet.exe",
    "battle.net.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "playnite.desktopapp.exe",
    "playnite.fullscreenapp.exe",
    "xboxapp.exe",
    "gamingservices.exe",
    "heroic.exe",
    "hydra.exe",
    "itch.exe",
    "amazon games.exe",
    "wargaminggamecenter.exe",
    "launcher.exe",
];

const NON_GAME_EXES: &[&str] = &[
    // Browsers & web runtimes
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "opera_gx.exe",
    "vivaldi.exe",
    "arc.exe",
    "waterfox.exe",
    "librewolf.exe",
    "msedgewebview2.exe",
    // Shells, terminals, system UI
    "explorer.exe",
    "dwm.exe",
    "searchhost.exe",
    "searchapp.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "applicationframehost.exe",
    "textinputhost.exe",
    "lockapp.exe",
    "taskmgr.exe",
    "windowsterminal.exe",
    "powershell.exe",
    "pwsh.exe",
    "cmd.exe",
    "conhost.exe",
    "openconsole.exe",
    "wt.exe",
    "svchost.exe",
    "rundll32.exe",
    "msiexec.exe",
    // IDEs, editors, dev tools
    "code.exe",
    "code - insiders.exe",
    "cursor.exe",
    "antigravity.exe",
    "devenv.exe",
    "idea64.exe",
    "rider64.exe",
    "clion64.exe",
    "pycharm64.exe",
    "webstorm64.exe",
    "sublime_text.exe",
    "notepad.exe",
    "notepad++.exe",
    "zed.exe",
    "rustc.exe",
    "cargo.exe",
    "node.exe",
    "python.exe",
    "pythonw.exe",
    // Chat, voice, streaming, media, office, creative
    "discord.exe",
    "discordptb.exe",
    "discordcanary.exe",
    "slack.exe",
    "teams.exe",
    "ms-teams.exe",
    "zoom.exe",
    "obs64.exe",
    "obs32.exe",
    "streamlabs obs.exe",
    "spotify.exe",
    "vlc.exe",
    "mpv.exe",
    "mpc-hc64.exe",
    "mpc-be64.exe",
    "potplayermini64.exe",
    "winword.exe",
    "excel.exe",
    "powerpnt.exe",
    "onenote.exe",
    "outlook.exe",
    "blender.exe",
    "photoshop.exe",
    "afterfx.exe",
    "premiere.exe",
    "adobe premiere pro.exe",
    "davinciresolve.exe",
    "resolve.exe",
    "gimp-2.10.exe",
    "krita.exe",
    "figma.exe",
    "unity.exe",
    "unityhub.exe",
    "unrealeditor.exe",
    "ue4editor.exe",
    // Launcher UIs & web helpers (parents of games, not games themselves)
    "steam.exe",
    "steamservice.exe",
    "steamwebhelper.exe",
    "gameoverlayui.exe",
    "epicgameslauncher.exe",
    "epicwebhelper.exe",
    "eadesktop.exe",
    "eabackgroundservice.exe",
    "eacefsubprocess.exe",
    "ealocalhostsvc.exe",
    "galaxyclient.exe",
    "galaxyclient helper.exe",
    "galaxycommunication.exe",
    "battlenet.exe",
    "battle.net.exe",
    "agent.exe",
    "upc.exe",
    "uplaywebcore.exe",
    "ubisoftconnect.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "riotclientuxrender.exe",
    "playnite.desktopapp.exe",
    "playnite.fullscreenapp.exe",
    "xboxapp.exe",
    "xboxpcapp.exe",
    "xboxpcappft.exe",
    "gamingservices.exe",
    "gamingservicesnet.exe",
    "gamebar.exe",
    "gamebarftserver.exe",
    "heroic.exe",
    // Quasar / Arbiter & hardware utilities
    "quasar.exe",
    "arbiter.exe",
    "rtss.exe",
    "msiafterburner.exe",
    "hwinfo64.exe",
    "gpu-z.exe",
    "cpu-z.exe",
    "nvcontainer.exe",
    "radeonsoftware.exe",
    "amdrsserv.exe",
    "lghub_agent.exe",
    "razer synapse 3.exe",
];

const HELPER_PREFIXES: &[&str] = &[
    "crashreporter",
    "crashhandler",
    "unitycrashhandler",
    "ue4prereq",
    "ueprereq",
    "unins",
    "uninstall",
    "vcredist",
    "dxsetup",
    "bugsplat",
    "bsndrpt",
    "cefprocess",
    "zfgamebrowser",
    "webhelper",
    "quasar-",
];

const GAME_LIBRARY_SEGMENTS: &[&str] = &[
    r"\steamapps\common\",
    r"\steam\steamapps\",
    r"\epic games\",
    r"\epicgames\",
    r"\xboxgames\",
    r"\gog galaxy\games\",
    r"\gog games\",
    r"\ea games\",
    r"\origin games\",
    r"\ubisoft game launcher\games\",
    r"\riot games\",
    r"\battle.net\",
    r"\itch\apps\",
    r"\heroic\games\",
    r"\games\",
];

const SIBLING_GAME_FILES: &[&str] = &[
    "UnityPlayer.dll",
    "GameAssembly.dll",
    "mono-2.0-bdwgc.dll",
    "steam_api64.dll",
    "steam_api.dll",
    "steam_appid.txt",
    "EOSSDK-Win64-Shipping.dll",
    "EOSSDK-Win32-Shipping.dll",
    "Galaxy64.dll",
    "Galaxy.dll",
    "fmod.dll",
    "fmod64.dll",
    "fmodstudio.dll",
    "fmodstudio64.dll",
    "bink2w64.dll",
    "binkw64.dll",
    "nvngx_dlss.dll",
    "amd_fidelityfx_dx12.dll",
    "amd_ags_x64.dll",
    "PhysX3_x64.dll",
    "PhysX_64.dll",
    "oo2core_9_win64.dll",
    "oo2core_8_win64.dll",
    "GFSDK_Aftermath_Lib.x64.dll",
];

const HARD_GAME_MODULES: &[&str] = &[
    "unityplayer.dll",
    "gameassembly.dll",
    "steam_api64.dll",
    "steam_api.dll",
    "eossdk-win64-shipping.dll",
    "eossdk-win32-shipping.dll",
    "galaxy64.dll",
    "galaxy.dll",
    "fmod.dll",
    "fmod64.dll",
    "fmodstudio.dll",
    "fmodstudio64.dll",
    "bink2w64.dll",
    "binkw64.dll",
    "nvngx_dlss.dll",
    "amd_fidelityfx_dx12.dll",
    "amd_ags_x64.dll",
    "physx3_x64.dll",
    "physx_64.dll",
    "openvr_api.dll",
    "openxr_loader.dll",
];

const GRAPHICS_3D_MODULES: &[&str] = &[
    "d3d12.dll",
    "d3d12core.dll",
    "d3d11.dll",
    "d3d10_1.dll",
    "d3d9.dll",
    "vulkan-1.dll",
    "opengl32.dll",
];

const GAME_INPUT_AUDIO_MODULES: &[&str] = &[
    "xinput1_4.dll",
    "xinput1_3.dll",
    "xinput9_1_0.dll",
    "dinput8.dll",
    "openal32.dll",
    "soft_oal.dll",
    "sdl2.dll",
    "sdl3.dll",
    "glfw3.dll",
    "xaudio2_9.dll",
    "xaudio2_7.dll",
];

#[derive(Default)]
struct GameConfigCatalog {
    exe_paths: HashSet<String>,
    parent_dirs: HashSet<String>,
    refreshed_at: Option<Instant>,
}

impl GameConfigCatalog {
    fn refresh_if_stale(&mut self, now: Instant) {
        if self
            .refreshed_at
            .is_some_and(|t| now.duration_since(t) < CATALOG_REFRESH_INTERVAL)
        {
            return;
        }
        self.refreshed_at = Some(now);
        let Some(root) = RegKey::open(HKEY_CURRENT_USER, GAME_CONFIG_STORE_KEY) else {
            return;
        };
        let mut paths = HashSet::new();
        let mut dirs = HashSet::new();
        for sub in root.subkeys() {
            let full = format!(r"{GAME_CONFIG_STORE_KEY}\{sub}");
            if let Some(p) = reg_read_string(HKEY_CURRENT_USER, &full, "MatchedExeFullPath") {
                let norm = normalize_path(&p);
                if !norm.is_empty() {
                    paths.insert(norm);
                }
            }
            if let Some(d) = reg_read_string(HKEY_CURRENT_USER, &full, "ExeParentDirectory") {
                let norm = d.trim().to_ascii_lowercase();
                if norm.len() >= 3 {
                    dirs.insert(norm);
                }
            }
        }
        self.exe_paths = paths;
        self.parent_dirs = dirs;
    }

    fn matches(&self, full_path_lower: &str) -> bool {
        if full_path_lower.is_empty() {
            return false;
        }
        if self.exe_paths.contains(full_path_lower) {
            return true;
        }
        if let Some(parent) = Path::new(full_path_lower)
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
        {
            return self.parent_dirs.contains(parent);
        }
        false
    }
}

#[derive(Debug, Clone)]
struct CachedProc {
    create_time: i64,
    full_path: String,
    is_game: bool,
    static_checked: bool,
    modules_scanned: u8,
    last_module_scan: Option<Instant>,
    has_3d_api: bool,
    has_game_input: bool,
    last_focused_ms: u64,
}

pub struct GameDetector {
    catalog: GameConfigCatalog,
    cache: HashMap<u32, CachedProc>,
}

impl Default for GameDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl GameDetector {
    pub fn new() -> Self {
        let mut catalog = GameConfigCatalog::default();
        catalog.refresh_if_stale(Instant::now());
        Self {
            catalog,
            cache: HashMap::with_capacity(256),
        }
    }

    /// Classify running processes, setting `p.is_game` on every detected game (and its non-denylisted
    /// process tree) and returning `(active_game_pid, active_game_name)` when a gaming session is active.
    pub fn detect(
        &mut self,
        processes: &mut [ProcessEntry],
        create_times: &HashMap<u32, i64>,
        fg_pid: u32,
        gpu_util_pct: Option<f32>,
        now_ms: u64,
    ) -> (Option<u32>, Option<String>) {
        let now = Instant::now();
        self.catalog.refresh_if_stale(now);

        let alive: HashSet<u32> = processes.iter().map(|p| p.pid).collect();
        self.cache.retain(|pid, _| alive.contains(pid));

        let name_by_pid: HashMap<u32, String> = processes
            .iter()
            .map(|p| (p.pid, p.name.to_ascii_lowercase()))
            .collect();
        let parent_by_pid: HashMap<u32, u32> = processes
            .iter()
            .map(|p| (p.pid, p.parent_pid))
            .collect();

        let (fg_fullscreen, fg_d3d_exclusive) = query_foreground_fullscreen_state(fg_pid);
        let mut module_scans_left = MAX_MODULE_SCANS_PER_TICK;

        for p in processes.iter() {
            if p.pid <= 4 || p.is_protected || is_non_game_exe(&p.name) {
                continue;
            }
            let ct = create_times.get(&p.pid).copied().unwrap_or(0);
            let entry = self.cache.entry(p.pid).or_insert_with(|| CachedProc {
                create_time: ct,
                full_path: String::new(),
                is_game: false,
                static_checked: false,
                modules_scanned: 0,
                last_module_scan: None,
                has_3d_api: false,
                has_game_input: false,
                last_focused_ms: 0,
            });
            if entry.create_time != ct {
                *entry = CachedProc {
                    create_time: ct,
                    full_path: String::new(),
                    is_game: false,
                    static_checked: false,
                    modules_scanned: 0,
                    last_module_scan: None,
                    has_3d_api: false,
                    has_game_input: false,
                    last_focused_ms: 0,
                };
            }

            let is_fg = p.pid == fg_pid || p.is_foreground;
            if is_fg {
                entry.last_focused_ms = now_ms;
            }

            // Once confirmed as a game, stay sticky until process exit.
            if entry.is_game {
                continue;
            }

            // Static one-time path / GameConfigStore / sibling engine file / launcher chain check.
            if !entry.static_checked {
                entry.static_checked = true;
                if let Some(raw_path) = query_process_image_path(p.pid) {
                    entry.full_path = normalize_path(&raw_path);
                    if self.catalog.matches(&entry.full_path)
                        || path_matches_game_signature(&entry.full_path, &p.name)
                        || dir_has_game_engine_files(&raw_path)
                    {
                        entry.is_game = true;
                        continue;
                    }
                }
            }

            // Signal D: Spawned by a game launcher (check dynamically as WS/CPU ramps up).
            if has_game_launcher_ancestor(p.pid, &parent_by_pid, &name_by_pid)
                && (is_fg || p.working_set_mb >= 80.0 || p.cpu_pct >= 1.5)
            {
                entry.is_game = true;
                continue;
            }

            // Signal E: Loaded 3D/game DLLs for foreground or sizable candidates (at most 2 scans/PID).
            let candidate_for_mod_scan = is_fg || p.working_set_mb >= 250.0;
            let due_for_scan = match entry.modules_scanned {
                0 => candidate_for_mod_scan,
                1 => {
                    candidate_for_mod_scan
                        && !entry.has_3d_api
                        && entry
                            .last_module_scan
                            .is_some_and(|t| now.duration_since(t) >= MODULE_RECHECK_DELAY)
                }
                _ => false,
            };
            if due_for_scan && module_scans_left > 0 {
                module_scans_left -= 1;
                entry.modules_scanned += 1;
                entry.last_module_scan = Some(now);
                let flags = inspect_loaded_modules(p.pid);
                if flags.hard_game_dll {
                    entry.is_game = true;
                    continue;
                }
                entry.has_3d_api |= flags.has_3d_api;
                entry.has_game_input |= flags.has_game_input;
            }

            // Combine 3D renderer + fullscreen / gamepad / active GPU signals.
            if entry.has_3d_api {
                let gpu_busy = gpu_util_pct.is_some_and(|u| u >= 20.0);
                let fullscreen_match = is_fg && (fg_d3d_exclusive || fg_fullscreen);
                let input_and_ram = entry.has_game_input && p.working_set_mb >= 180.0;
                let gpu_and_ram = is_fg && gpu_busy && p.working_set_mb >= 350.0;
                if fullscreen_match || input_and_ram || gpu_and_ram {
                    entry.is_game = true;
                }
            } else if is_fg && fg_d3d_exclusive {
                // Exclusive D3D fullscreen reported directly by Windows shell (even if OpenProcess denied).
                entry.is_game = true;
            }
        }

        // Propagate game protection to direct/nested non-denylisted child processes of confirmed games.
        let mut game_pids: HashSet<u32> = self
            .cache
            .iter()
            .filter_map(|(&pid, c)| c.is_game.then_some(pid))
            .collect();

        if !game_pids.is_empty() {
            for _ in 0..4 {
                let mut added = false;
                for p in processes.iter() {
                    if p.pid <= 4 || p.is_protected || is_non_game_exe(&p.name) {
                        continue;
                    }
                    if p.parent_pid != 0 && game_pids.contains(&p.parent_pid) && game_pids.insert(p.pid) {
                        added = true;
                    }
                }
                if !added {
                    break;
                }
            }
        }

        for p in processes.iter_mut() {
            p.is_game = game_pids.contains(&p.pid);
        }

        select_active_game(processes, &self.cache, fg_pid, gpu_util_pct, now_ms)
    }
}

fn select_active_game(
    processes: &[ProcessEntry],
    cache: &HashMap<u32, CachedProc>,
    fg_pid: u32,
    gpu_util_pct: Option<f32>,
    now_ms: u64,
) -> (Option<u32>, Option<String>) {
    // 1. Prefer a confirmed game currently in the foreground.
    if let Some(fg_game) = processes
        .iter()
        .find(|p| p.is_game && (p.pid == fg_pid || p.is_foreground))
    {
        return (Some(fg_game.pid), Some(fg_game.name.clone()));
    }

    // 2. Otherwise keep Gaming session active while a game was recently focused (alt-tab grace)
    //    or is actively loading / rendering (CPU, GPU, or SSD streaming).
    let gpu_hot = gpu_util_pct.is_some_and(|u| u >= 18.0);
    let best = processes
        .iter()
        .filter(|p| {
            if !p.is_game {
                return false;
            }
            let recent_focus = cache.get(&p.pid).is_some_and(|c| {
                c.last_focused_ms > 0
                    && now_ms.saturating_sub(c.last_focused_ms) <= GAME_FOCUS_GRACE_MS
            });
            let active_load = p.cpu_pct >= 2.5
                || (p.io_read_kb_s + p.io_write_kb_s) >= 5_000.0
                || (gpu_hot && p.working_set_mb >= 250.0);
            recent_focus || active_load
        })
        .max_by(|a, b| {
            a.working_set_mb
                .total_cmp(&b.working_set_mb)
                .then_with(|| a.cpu_pct.total_cmp(&b.cpu_pct))
        });

    match best {
        Some(p) => (Some(p.pid), Some(p.name.clone())),
        None => (None, None),
    }
}

pub(crate) fn is_non_game_exe(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    if NON_GAME_EXES.contains(&lower.as_str()) {
        return true;
    }
    HELPER_PREFIXES.iter().any(|pre| lower.starts_with(pre))
}

fn normalize_path(path: &str) -> String {
    path.trim().replace('/', "\\").to_ascii_lowercase()
}

pub(crate) fn path_matches_game_signature(full_path_lower: &str, exe_name: &str) -> bool {
    if full_path_lower.is_empty() || is_non_game_exe(exe_name) {
        return false;
    }
    // Never classify OS system binaries as games even if a folder name happens to collide.
    if full_path_lower.contains(r"\windows\")
        || full_path_lower.contains(r"\programdata\microsoft\")
    {
        return false;
    }
    let name_lower = exe_name.to_ascii_lowercase();
    if name_lower.ends_with("-win64-shipping.exe") || name_lower.ends_with("-win32-shipping.exe") {
        return true;
    }
    if GAME_LIBRARY_SEGMENTS.iter().any(|seg| full_path_lower.contains(seg)) {
        return true;
    }
    // Unreal Engine standard packaged layout outside known library roots (e.g. standalone/portable).
    (full_path_lower.contains(r"\binaries\win64\") || full_path_lower.contains(r"\binaries\win32\"))
        && !full_path_lower.contains(r"\engine\binaries\")
}

pub(crate) fn dir_has_game_engine_files(raw_exe_path: &str) -> bool {
    let exe_path = Path::new(raw_exe_path);
    let Some(dir) = exe_path.parent() else {
        return false;
    };
    if check_dir_for_engine_files(dir, exe_path) {
        return true;
    }
    // Check 1-2 levels up for Unity/Unreal subdirectories (e.g. `<Game>\Binaries\Win64\Game.exe`).
    if let Some(p1) = dir.parent() {
        if dir.file_name().is_some_and(|n| {
            let s = n.to_string_lossy();
            s.eq_ignore_ascii_case("win64")
                || s.eq_ignore_ascii_case("win32")
                || s.eq_ignore_ascii_case("bin")
                || s.eq_ignore_ascii_case("x64")
        }) && check_dir_for_engine_files(p1, exe_path)
        {
            return true;
        }
    }
    false
}

fn check_dir_for_engine_files(dir: &Path, exe_path: &Path) -> bool {
    for f in SIBLING_GAME_FILES {
        if dir.join(f).exists() {
            return true;
        }
    }
    // Unity `<ExeStem>_Data` directory right beside `<ExeStem>.exe`.
    if let Some(stem) = exe_path.file_stem().and_then(|s| s.to_str()) {
        if dir.join(format!("{stem}_Data")).is_dir() || dir.join(format!("{stem}.pck")).is_file() {
            return true;
        }
    }
    // RPG Maker MV/MZ (`nw.dll` + `www` or `data\System.json`) and Ren'Py (`renpy` folder).
    if dir.join("nw.dll").exists()
        && (dir.join("www").is_dir() || dir.join("data").join("System.json").is_file())
    {
        return true;
    }
    if dir.join("renpy").is_dir() && dir.join("game").is_dir() {
        return true;
    }
    false
}

fn has_game_launcher_ancestor(
    pid: u32,
    parent_by_pid: &HashMap<u32, u32>,
    name_by_pid: &HashMap<u32, String>,
) -> bool {
    let mut cur = pid;
    for _ in 0..3 {
        let Some(&ppid) = parent_by_pid.get(&cur) else {
            break;
        };
        if ppid == 0 || ppid == cur {
            break;
        }
        if let Some(pname) = name_by_pid.get(&ppid) {
            if GAME_LAUNCHERS.contains(&pname.as_str()) {
                return true;
            }
        }
        cur = ppid;
    }
    false
}

fn query_process_image_path(pid: u32) -> Option<String> {
    let handle = open_for_query(pid).ok()?;
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: handle opened for query; buffer length matches capacity.
    unsafe {
        QueryFullProcessImageNameW(handle.raw(), PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
    }
    .ok()?;
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

#[derive(Default)]
struct ModuleFlags {
    hard_game_dll: bool,
    has_3d_api: bool,
    has_game_input: bool,
}

fn inspect_loaded_modules(pid: u32) -> ModuleFlags {
    let mut flags = ModuleFlags::default();
    let Ok(handle) = open_process(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ) else {
        return flags;
    };
    let mut mods = [HMODULE::default(); 256];
    let mut needed = 0u32;
    // SAFETY: valid process handle and writable HMODULE array.
    let ok = unsafe {
        EnumProcessModulesEx(
            handle.raw(),
            mods.as_mut_ptr(),
            std::mem::size_of_val(&mods) as u32,
            &mut needed,
            LIST_MODULES_ALL,
        )
    };
    if ok.is_err() {
        return flags;
    }
    let count = (needed as usize / std::mem::size_of::<HMODULE>()).min(mods.len());
    let mut name_buf = [0u16; 128];
    for &m in &mods[..count] {
        // SAFETY: valid handle, module, and writable UTF-16 buffer.
        let n = unsafe { GetModuleBaseNameW(handle.raw(), m, &mut name_buf) } as usize;
        if n == 0 {
            continue;
        }
        let mod_name = String::from_utf16_lossy(&name_buf[..n]).to_ascii_lowercase();
        if HARD_GAME_MODULES.contains(&mod_name.as_str()) {
            flags.hard_game_dll = true;
            return flags;
        }
        if GRAPHICS_3D_MODULES.contains(&mod_name.as_str()) {
            flags.has_3d_api = true;
        }
        if GAME_INPUT_AUDIO_MODULES.contains(&mod_name.as_str()) {
            flags.has_game_input = true;
        }
    }
    flags
}

/// Returns `(covers_monitor_fullscreen, windows_reports_d3d_exclusive)` for `fg_pid`.
fn query_foreground_fullscreen_state(fg_pid: u32) -> (bool, bool) {
    if fg_pid == 0 {
        return (false, false);
    }
    // SAFETY: plain Win32 shell state query.
    let d3d_exclusive = unsafe { SHQueryUserNotificationState() }
        .is_ok_and(|st| st == QUNS_RUNNING_D3D_FULL_SCREEN);

    // SAFETY: plain Win32 window/monitor rect queries.
    let hwnd: HWND = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return (false, d3d_exclusive);
    }
    let mut win_pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
    }
    if win_pid != fg_pid {
        return (false, d3d_exclusive);
    }
    let mut wr = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut wr) }.is_err() {
        return (false, d3d_exclusive);
    }
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if hmon.is_invalid() {
        return (false, d3d_exclusive);
    }
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
        return (false, d3d_exclusive);
    }
    let mw = (mi.rcMonitor.right - mi.rcMonitor.left).max(1);
    let mh = (mi.rcMonitor.bottom - mi.rcMonitor.top).max(1);
    let ww = (wr.right - wr.left).max(0);
    let wh = (wr.bottom - wr.top).max(0);
    let covers_monitor = ww * 100 >= mw * 94 && wh * 100 >= mh * 94;
    (covers_monitor, d3d_exclusive)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_proc(pid: u32, parent_pid: u32, name: &str, ws_mb: f64, cpu_pct: f32, is_fg: bool) -> ProcessEntry {
        ProcessEntry {
            pid,
            parent_pid,
            name: name.into(),
            cpu_pct,
            working_set_mb: ws_mb,
            private_mb: ws_mb * 0.8,
            is_foreground: is_fg,
            ..Default::default()
        }
    }

    #[test]
    fn path_and_denylist_classify_games_without_false_positives() {
        assert!(path_matches_game_signature(
            r"c:\games\victory body\victorybody.exe",
            "VictoryBody.exe"
        ));
        assert!(path_matches_game_signature(
            r"d:\steamlibrary\steamapps\common\elden ring\game\eldenring.exe",
            "eldenring.exe"
        ));
        assert!(path_matches_game_signature(
            r"c:\users\player\downloads\indie\project-win64-shipping.exe",
            "Project-Win64-Shipping.exe"
        ));
        // Helpers, browsers, launchers, and OS binaries must never match.
        assert!(!path_matches_game_signature(
            r"c:\games\victory body\unitycrashhandler64.exe",
            "UnityCrashHandler64.exe"
        ));
        assert!(!path_matches_game_signature(
            r"c:\program files (x86)\steam\steamwebhelper.exe",
            "steamwebhelper.exe"
        ));
        assert!(!path_matches_game_signature(
            r"c:\windows\system32\notepad.exe",
            "notepad.exe"
        ));
        assert!(is_non_game_exe("chrome.exe"));
        assert!(is_non_game_exe("Discord.exe"));
        assert!(is_non_game_exe("quasar.exe"));
    }

    #[test]
    fn sibling_engine_files_detect_standalone_games_in_any_folder() {
        let tmp = std::env::temp_dir().join(format!("quasar_game_detect_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let fake_exe = tmp.join("VictoryBody.exe");
        std::fs::write(&fake_exe, b"").unwrap();
        assert!(!dir_has_game_engine_files(fake_exe.to_str().unwrap()));

        // Unity `<ExeStem>_Data` folder or `UnityPlayer.dll` immediately identifies the game.
        std::fs::create_dir_all(tmp.join("VictoryBody_Data")).unwrap();
        assert!(dir_has_game_engine_files(fake_exe.to_str().unwrap()));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn launcher_chain_and_sticky_session_survive_alt_tab() {
        let mut det = GameDetector::new();
        let mut procs = vec![
            make_proc(100, 1, "steam.exe", 200.0, 0.5, false),
            make_proc(200, 100, "VictoryBody.exe", 950.0, 22.0, true),
            make_proc(201, 200, "ShaderWorker.exe", 180.0, 15.0, false),
            make_proc(300, 1, "chrome.exe", 900.0, 1.0, false),
        ];
        let cts = HashMap::from([(100, 1), (200, 2), (201, 3), (300, 4)]);

        let (active_pid, active_name) = det.detect(&mut procs, &cts, 200, Some(65.0), 10_000);
        assert_eq!(active_pid, Some(200));
        assert_eq!(active_name.as_deref(), Some("VictoryBody.exe"));
        assert!(procs[1].is_game);
        assert!(procs[2].is_game); // child of game is also shielded
        assert!(!procs[0].is_game); // steam.exe itself is a launcher, not the game
        assert!(!procs[3].is_game);

        // User alt-tabs to Chrome and game drops to 0.5% CPU (paused menu):
        // Within 120s grace, Gaming stays active AND `is_game` stays sticky forever until exit.
        procs[1].is_foreground = false;
        procs[1].cpu_pct = 0.5;
        procs[3].is_foreground = true;
        let (active_pid2, _) = det.detect(&mut procs, &cts, 300, Some(5.0), 50_000);
        assert_eq!(active_pid2, Some(200));
        assert!(procs[1].is_game);

        // 5 minutes later while still minimized: while child ShaderWorker is still compiling at 15% CPU,
        // Gaming stays active; once both game and child idle, Gaming yields while `is_game` stays sticky!
        let (active_while_compiling, _) = det.detect(&mut procs, &cts, 300, Some(5.0), 400_000);
        assert_eq!(active_while_compiling, Some(201));

        procs[2].cpu_pct = 0.0;
        let (active_pid3, _) = det.detect(&mut procs, &cts, 300, Some(5.0), 401_000);
        assert_eq!(active_pid3, None);
        assert!(procs[1].is_game);
        assert!(procs[2].is_game);
    }
}
