//! Root `QuasarApp` state store, non-blocking async command workers, and `eframe::App` loop.

use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use egui::{Color32, Pos2, ViewportCommand};
use raw_window_handle::HasWindowHandle;

use crate::gpu::silicon_die::{SiliconDieGpuResources, SiliconDieState};
use crate::gpu::singularity::{SingularityGpuResources, SingularityState};
use crate::governor::autopilot::{apply_backdrop_to_hwnd, resolve_effective_dark, ArbiterEngine, EngineEvent};
use crate::sys::power::list_power_plans;
use crate::sys::privileges::{
    get_autostart, get_elevated_autostart, relaunch_elevated, set_autostart, set_elevated_autostart,
};
use crate::sys::single_instance::SingleInstanceGuard;
use crate::sys::types::*;
use crate::sys::updater::{
    check_latest_release, cleanup_previous_update_backup, download_verify_and_apply_update,
    ReleaseUpdateInfo, UpdateCheckOutcome, CURRENT_VERSION,
};
use crate::tray::{SystemTray, TrayAction};
use crate::ui::charts::ChartDeckState;
use crate::ui::format::now_ms;
use crate::ui::theme::{resolve_accent_hex, QuasarTheme, SurfaceMaterial};

pub const HISTORY_CAPACITY: usize = 120;
pub const LEDGER_CAP: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewId {
    Deck,
    Lab,
    Processes,
    Interrupts,
    Memory,
    Storage,
    Network,
    Energy,
    Startup,
    Rules,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

#[derive(Debug, Clone)]
pub struct ToastItem {
    pub id: u64,
    pub kind: ToastKind,
    pub message: String,
    pub detail: Option<String>,
    pub expires_at: f64,
}

#[derive(Debug, Clone)]
pub struct TelemetryHistoryPoint {
    pub timestamp_sec: f64,
    pub cpu: f32,
    pub dpc: f32,
    pub ram: f32,
    pub standby_pct: f32,
    pub disk_read_mb: f32,
    pub disk_write_mb: f32,
    pub gpu_util: f32,
    pub net_rx_kb: f32,
    pub net_tx_kb: f32,
    pub ping_ms: f32,
    pub event_tag: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseUpdateInfo),
    Applying(String),
    Error(String),
}

pub enum AppMsg {
    Engine(EngineEvent),
    Tray(TrayAction),
    PowerPlans(Vec<PowerPlanInfo>),
    TcpStack(TcpStackState),
    StorageHealth(StorageHealthReport),
    NicAdvanced(NicAdvancedState),
    QosPolicies(Vec<QosPolicyInfo>),
    GraphicsState(SystemGraphicsState),
    StartupItems(Vec<StartupItem>),
    LatencyState(LatencyTuningState),
    UpdateChecked {
        result: Result<UpdateCheckOutcome, String>,
        manual: bool,
        auto_apply: bool,
    },
    UpdateApplied(Result<String, String>),
    DnsBench(Vec<DnsBenchmarkResult>),
    Autostart(bool, bool),
    CalibrationPreview(CalibrationBlueprint),
    CalibrationApplied(Result<CalibrationApplyResult, String>),
    RestoredDefaults(Result<(Vec<LedgerEntry>, ArbiterConfig, bool), String>),
    ActionDone {
        busy_key: Option<String>,
        result: Result<LedgerEntry, String>,
        quiet: bool,
        post_refresh: PostRefresh,
    },
    BoolActionDone {
        busy_key: Option<String>,
        title: String,
        result: Result<bool, String>,
        is_elevated_autostart: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostRefresh {
    None,
    Snapshot,
    Network,
    PowerPlans,
    Storage,
    Graphics,
    Startup,
    Interrupts,
    Ledger,
    Config,
}

/* ============================================================================
   Per-View Persistent UI State Structs
   ============================================================================ */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessLens {
    All,
    Memory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessSortKey {
    Name,
    CpuPct,
    WorkingSetMb,
    PrivateMb,
    Io,
    Priority,
    PageFaults,
    MemoryPriority,
}

pub struct ProcessesUiState {
    pub search: String,
    pub lens: ProcessLens,
    pub filter_high_cpu: bool,
    pub filter_restrained: bool,
    pub filter_eco_qos: bool,
    pub filter_rule_active: bool,
    pub filter_hide_protected: bool,
    pub sort_key: ProcessSortKey,
    pub sort_desc: bool,
    pub selected_pid: Option<u32>,
    // Inspector state synced per PID
    pub inspector_pid: Option<u32>,
    pub cap_draft: u8,
    pub selected_preset: String,
    pub selected_cores: Vec<u32>,
}

impl Default for ProcessesUiState {
    fn default() -> Self {
        Self {
            search: String::new(),
            lens: ProcessLens::All,
            filter_high_cpu: false,
            filter_restrained: false,
            filter_eco_qos: false,
            filter_rule_active: false,
            filter_hide_protected: false,
            sort_key: ProcessSortKey::CpuPct,
            sort_desc: true,
            selected_pid: None,
            inspector_pid: None,
            cap_draft: 0,
            selected_preset: "default".into(),
            selected_cores: Vec::new(),
        }
    }
}

pub struct MemoryUiState {
    pub search: String,
    pub sort_key: ProcessSortKey,
    pub sort_desc: bool,
    pub confirm_emergency: bool,
}

impl Default for MemoryUiState {
    fn default() -> Self {
        Self {
            search: String::new(),
            sort_key: ProcessSortKey::WorkingSetMb,
            sort_desc: true,
            confirm_emergency: false,
        }
    }
}

pub struct StorageUiState {
    pub include_shader: bool,
    pub loaded_once: bool,
}

impl Default for StorageUiState {
    fn default() -> Self {
        Self {
            include_shader: true,
            loaded_once: false,
        }
    }
}

pub struct NetworkUiState {
    pub confirm_reset: bool,
    pub qos_name: String,
    pub qos_app: String,
    pub qos_dscp: u8,
    pub loaded_once: bool,
}

impl Default for NetworkUiState {
    fn default() -> Self {
        Self {
            confirm_reset: false,
            qos_name: String::new(),
            qos_app: String::new(),
            qos_dscp: 46,
            loaded_once: false,
        }
    }
}

pub struct EnergyUiState {
    pub epp_ac_draft: u32,
    pub epp_dc_draft: u32,
    pub epp_synced: bool,
}

impl Default for EnergyUiState {
    fn default() -> Self {
        Self {
            epp_ac_draft: 33,
            epp_dc_draft: 65,
            epp_synced: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupFilter {
    All,
    Enabled,
    High,
}

pub struct StartupUiState {
    pub search: String,
    pub filter: StartupFilter,
    pub new_gpu_exe: String,
    pub new_gpu_pref: u8,
    pub loaded_once: bool,
}

impl Default for StartupUiState {
    fn default() -> Self {
        Self {
            search: String::new(),
            filter: StartupFilter::All,
            new_gpu_exe: String::new(),
            new_gpu_pref: 2,
            loaded_once: false,
        }
    }
}

pub struct RulesUiState {
    pub modal_open: bool,
    pub draft: ProcessRule,
    pub confirm_delete_id: Option<String>,
    pub confirm_clear_ledger: bool,
    pub ledger_filter: String,
    pub ledger_search: String,
}

impl Default for RulesUiState {
    fn default() -> Self {
        Self {
            modal_open: false,
            draft: ProcessRule {
                enabled: true,
                ..Default::default()
            },
            confirm_delete_id: None,
            confirm_clear_ledger: false,
            ledger_filter: "All".into(),
            ledger_search: String::new(),
        }
    }
}

pub struct SettingsUiState {
    pub confirm_restore: bool,
    pub loaded_once: bool,
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self {
            confirm_restore: false,
            loaded_once: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrqFilter {
    All,
    Gpu,
    Usb,
    Network,
    Audio,
    Storage,
    LegacyOnly,
}

pub struct InterruptsUiState {
    pub loaded_once: bool,
    pub search: String,
    pub filter: IrqFilter,
    pub show_locked: bool,
    pub selected_instance_id: Option<String>,
    pub draft_instance_id: Option<String>,
    pub draft_mask: u64,
    pub preview_open: bool,
    pub confirm_revert_all: bool,
}

impl Default for InterruptsUiState {
    fn default() -> Self {
        Self {
            loaded_once: false,
            search: String::new(),
            filter: IrqFilter::All,
            show_locked: false,
            selected_instance_id: None,
            draft_instance_id: None,
            draft_mask: 0,
            preview_open: false,
            confirm_revert_all: false,
        }
    }
}

pub struct WizardUiState {
    pub step: u8,
    pub persona: String,
    pub acoustics_bias: u8,
    pub auto_dns_doh: bool,
    pub enable_bbr2: bool,
    pub verify_ssd_care: bool,
    pub blueprint: Option<CalibrationBlueprint>,
    pub loading_blueprint: bool,
    pub applying: bool,
}

impl Default for WizardUiState {
    fn default() -> Self {
        Self {
            step: 1,
            persona: "balanced".into(),
            acoustics_bias: 55,
            auto_dns_doh: true,
            enable_bbr2: true,
            verify_ssd_care: true,
            blueprint: None,
            loading_blueprint: false,
            applying: false,
        }
    }
}

/* ============================================================================
   Main QuasarApp
   ============================================================================ */

pub struct QuasarApp {
    pub engine: Arc<ArbiterEngine>,
    pub tx: Sender<AppMsg>,
    rx: Receiver<AppMsg>,
    pub ctx: egui::Context,
    pub hwnd: isize,
    render_state: Option<eframe::egui_wgpu::RenderState>,
    startup_trimmed: bool,
    startup_instant: std::time::Instant,
    _tray: SystemTray,
    single_instance: Option<SingleInstanceGuard>,

    // Core telemetry & system state
    pub topology: HardwareTopology,
    pub snap: TelemetrySnapshot,
    pub config: ArbiterConfig,
    pub privilege: PrivilegeStatus,
    pub windows_theme: WindowsThemeInfo,
    pub power_plans: Vec<PowerPlanInfo>,
    pub tcp_stack: Option<TcpStackState>,
    pub storage_health: Option<StorageHealthReport>,
    pub nic_advanced: Option<NicAdvancedState>,
    pub qos_policies: Vec<QosPolicyInfo>,
    pub graphics_state: Option<SystemGraphicsState>,
    pub startup_items: Vec<StartupItem>,
    pub latency_state: Option<LatencyTuningState>,
    pub ledger: Vec<LedgerEntry>,
    pub history: VecDeque<TelemetryHistoryPoint>,
    pub dns_results: Vec<DnsBenchmarkResult>,
    pub autostart: bool,
    pub elevated_autostart: bool,
    pub update_status: UpdateStatus,
    pub last_update_check: Option<std::time::Instant>,

    // UI chrome & navigation state
    pub active_view: ViewId,
    pub force_wizard: bool,
    pub palette_open: bool,
    pub quick_tune_open: bool,
    pub legend_open: bool,
    pub active_view_legend: Option<ViewId>,
    pub close_prompt_open: bool,
    pub remember_tray: bool,
    pub always_minimize_to_tray: bool,
    pub window_hidden: bool,
    pub busy_keys: HashSet<String>,
    pub toasts: Vec<ToastItem>,
    next_toast_id: u64,
    last_theme_key: (bool, SurfaceMaterial, String),

    // Interactive graphics & per-view state
    pub singularity: SingularityState,
    pub silicon_die: SiliconDieState,
    pub charts: ChartDeckState,
    pub selected_core_id: Option<u32>,
    pub processes_ui: ProcessesUiState,
    pub interrupts_ui: InterruptsUiState,
    pub memory_ui: MemoryUiState,
    pub storage_ui: StorageUiState,
    pub network_ui: NetworkUiState,
    pub energy_ui: EnergyUiState,
    pub startup_ui: StartupUiState,
    pub rules_ui: RulesUiState,
    pub settings_ui: SettingsUiState,
    pub wizard_ui: WizardUiState,
}

impl QuasarApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        start_hidden: bool,
        single_instance: Option<SingleInstanceGuard>,
    ) -> Self {
        let engine = Arc::new(ArbiterEngine::new());
        let (tx, rx) = mpsc::channel::<AppMsg>();

        // Register wgpu custom 3D shader pipelines
        if let Some(ref rs) = cc.wgpu_render_state {
            SingularityGpuResources::init(rs);
            SiliconDieGpuResources::init(rs);
        }

        // Extract raw Win32 HWND for native Windows 11 DWM Mica/Acrylic/Rounded Corners
        let hwnd = extract_hwnd(cc);

        let topology = engine.topology();
        let snap = engine.latest_snapshot();
        let config = engine.config();
        let privilege = engine.privilege_status();
        let windows_theme = engine.windows_theme();
        let ledger = engine.get_ledger(Some(LEDGER_CAP));

        let is_dark = resolve_effective_dark(&windows_theme, &config.theme_preference);
        apply_backdrop_to_hwnd(hwnd, is_dark, &config.surface_material);

        // Build theme & apply immediately
        let material = SurfaceMaterial::from_str_key(&config.surface_material);
        let accent_hex = resolve_accent_hex(&config.accent_preset, is_dark, &windows_theme.accent_hex);
        let theme = QuasarTheme::build(is_dark, material, &accent_hex);
        theme.apply_to_egui(&cc.egui_ctx);

        // Configure crisp proportional + monospace font defaults
        configure_fonts(&cc.egui_ctx);

        // Start native Windows System Tray
        let tray_tx = tx.clone();
        let tray_ctx = cc.egui_ctx.clone();
        let tray = SystemTray::new(move |act| {
            let _ = tray_tx.send(AppMsg::Tray(act));
            tray_ctx.request_repaint();
        });

        // Listen for second-instance launch wake signals to restore & focus this window
        if let Some(ref guard) = single_instance {
            let wake_tx = tx.clone();
            let wake_ctx = cc.egui_ctx.clone();
            guard.start_wake_listener(move || {
                let _ = wake_tx.send(AppMsg::Tray(TrayAction::Open));
                wake_ctx.request_repaint();
            });
        }

        // Start background adaptive governor & telemetry engine loop
        let eng_tx = tx.clone();
        let eng_ctx = cc.egui_ctx.clone();
        engine.set_ui_active(!start_hidden);
        engine.start_background_loop(move |ev| {
            let _ = eng_tx.send(AppMsg::Engine(ev));
            eng_ctx.request_repaint();
        });

        let selected_core_id = topology.cores.first().map(|c| c.id);
        let mut history = VecDeque::with_capacity(HISTORY_CAPACITY);
        history.push_back(snapshot_to_point(&snap));

        let mut wizard_ui = WizardUiState::default();
        wizard_ui.persona = config.persona.clone();
        wizard_ui.acoustics_bias = config.acoustics_bias;

        let mut energy_ui = EnergyUiState::default();
        if let Some(ac) = snap.power.epp_ac {
            energy_ui.epp_ac_draft = ac;
        }
        if let Some(dc) = snap.power.epp_dc {
            energy_ui.epp_dc_draft = dc;
        }

        let mut app = Self {
            engine,
            tx,
            rx,
            ctx: cc.egui_ctx.clone(),
            hwnd,
            render_state: cc.wgpu_render_state.clone(),
            startup_trimmed: false,
            startup_instant: std::time::Instant::now(),
            _tray: tray,
            single_instance,
            topology,
            snap,
            config,
            privilege,
            windows_theme,
            power_plans: Vec::new(),
            tcp_stack: None,
            storage_health: None,
            nic_advanced: None,
            qos_policies: Vec::new(),
            graphics_state: None,
            startup_items: Vec::new(),
            latency_state: None,
            ledger,
            history,
            dns_results: Vec::new(),
            autostart: false,
            elevated_autostart: false,
            update_status: UpdateStatus::Idle,
            last_update_check: None,
            active_view: ViewId::Deck,
            force_wizard: false,
            palette_open: false,
            quick_tune_open: false,
            legend_open: false,
            active_view_legend: None,
            close_prompt_open: false,
            remember_tray: false,
            always_minimize_to_tray: false,
            window_hidden: start_hidden,
            busy_keys: HashSet::new(),
            toasts: Vec::new(),
            next_toast_id: 1,
            last_theme_key: (is_dark, material, accent_hex),
            singularity: SingularityState::default(),
            silicon_die: SiliconDieState::default(),
            charts: ChartDeckState::default(),
            selected_core_id,
            processes_ui: ProcessesUiState::default(),
            interrupts_ui: InterruptsUiState::default(),
            memory_ui: MemoryUiState::default(),
            storage_ui: StorageUiState::default(),
            network_ui: NetworkUiState::default(),
            energy_ui,
            startup_ui: StartupUiState::default(),
            rules_ui: RulesUiState::default(),
            settings_ui: SettingsUiState::default(),
            wizard_ui,
        };

        // Clean up any `.old` executable left over from a previous self-update.
        cleanup_previous_update_backup();
        if let Some(prev) = std::env::args()
            .find_map(|a| a.strip_prefix("--updated-from=").map(str::to_string))
        {
            app.push_toast(
                ToastKind::Success,
                format!("Updated to Quasar v{CURRENT_VERSION}"),
                Some(format!("Upgraded cleanly from v{prev}.")),
            );
        }

        // Kick off non-blocking initial async fetches (power plans, TCP stack, NIC, graphics)
        app.refresh_power_plans();
        app.refresh_network();
        app.refresh_graphics();
        if app.config.auto_update_enabled {
            app.check_for_updates(false, true);
        }

        if start_hidden {
            cc.egui_ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }

        app
    }

    pub fn is_dark(&self) -> bool {
        resolve_effective_dark(&self.windows_theme, &self.config.theme_preference)
    }

    pub fn material(&self) -> SurfaceMaterial {
        SurfaceMaterial::from_str_key(&self.config.surface_material)
    }

    pub fn accent_hex(&self) -> String {
        resolve_accent_hex(
            &self.config.accent_preset,
            self.is_dark(),
            &self.windows_theme.accent_hex,
        )
    }

    pub fn current_theme(&self) -> QuasarTheme {
        QuasarTheme::build(self.is_dark(), self.material(), &self.accent_hex())
    }

    pub fn sync_theme_and_backdrop(&mut self) {
        let is_dark = self.is_dark();
        let material = self.material();
        let accent = self.accent_hex();
        let key = (is_dark, material, accent.clone());
        if key != self.last_theme_key {
            self.last_theme_key = key;
            let theme = QuasarTheme::build(is_dark, material, &accent);
            theme.apply_to_egui(&self.ctx);
            apply_backdrop_to_hwnd(self.hwnd, is_dark, material.as_str());
        }
    }

    pub fn is_busy(&self, key: &str) -> bool {
        self.busy_keys.contains(key)
    }

    pub fn push_toast(&mut self, kind: ToastKind, message: impl Into<String>, detail: Option<String>) {
        let now = self.ctx.input(|i| i.time);
        let ttl = if kind == ToastKind::Error { 7.0 } else { 4.2 };
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(ToastItem {
            id,
            kind,
            message: message.into(),
            detail: detail.filter(|s| !s.trim().is_empty()),
            expires_at: now + ttl,
        });
        if self.toasts.len() > 4 {
            let drain = self.toasts.len() - 4;
            self.toasts.drain(0..drain);
        }
    }

    pub fn navigate(&mut self, view: ViewId) {
        self.palette_open = false;
        self.quick_tune_open = false;
        self.legend_open = false;
        self.active_view_legend = None;
        if view != ViewId::Processes {
            self.processes_ui.selected_pid = None;
        }
        if self.active_view == ViewId::Lab && view != ViewId::Lab {
            self.release_unused_gpu_targets(false);
        }
        self.active_view = view;
    }

    pub fn inspect_process(&mut self, pid: u32) {
        self.processes_ui.selected_pid = Some(pid);
        if !self.config.pro_mode {
            self.set_pro_mode(true);
        }
        self.active_view = ViewId::Processes;
    }

    pub fn inspect_core(&mut self, core_id: u32) {
        self.selected_core_id = Some(core_id);
        self.active_view = ViewId::Lab;
    }

    pub fn set_pro_mode(&mut self, pro: bool) {
        if self.config.pro_mode == pro {
            return;
        }
        let mut next = self.config.clone();
        next.pro_mode = pro;
        self.update_config(next);
        if !pro && self.active_view != ViewId::Deck && self.active_view != ViewId::Lab {
            self.active_view = ViewId::Deck;
        }
    }

    pub fn toggle_pro_mode(&mut self) {
        self.set_pro_mode(!self.config.pro_mode);
    }

    pub fn update_config(&mut self, next: ArbiterConfig) {
        match self.engine.update_config(next) {
            Ok((updated, is_dark)) => {
                apply_backdrop_to_hwnd(self.hwnd, is_dark, &updated.surface_material);
                self.config = updated;
                self.sync_theme_and_backdrop();
            }
            Err(e) => {
                self.push_toast(ToastKind::Error, "Failed to update settings", Some(e));
            }
        }
    }

    pub fn set_surface_material(&mut self, mat: &str) {
        match self.engine.set_surface_material(mat.to_string()) {
            Ok((updated, is_dark)) => {
                apply_backdrop_to_hwnd(self.hwnd, is_dark, &updated.surface_material);
                self.config = updated;
                self.sync_theme_and_backdrop();
            }
            Err(e) => self.push_toast(ToastKind::Error, "Material update failed", Some(e)),
        }
    }

    pub fn set_intent_mode(&mut self, mode: &str) {
        match self.engine.set_intent_mode(mode.to_string()) {
            Ok(updated) => {
                self.config = updated;
                self.snap = self.engine.latest_snapshot();
                self.push_toast(
                    ToastKind::Success,
                    format!("Intent mode: {}", crate::ui::format::intent_label(mode)),
                    None,
                );
            }
            Err(e) => self.push_toast(ToastKind::Error, "Failed to set intent mode", Some(e)),
        }
    }

    pub fn upsert_rule(&mut self, rule: ProcessRule) {
        let pat = rule.process_pattern.clone();
        match self.engine.upsert_rule(rule) {
            Ok(rules) => {
                self.config.rules = rules;
                self.push_toast(
                    ToastKind::Success,
                    format!("Rule saved for {pat}"),
                    Some("Auto-applies to matching live & future instances.".into()),
                );
            }
            Err(e) => self.push_toast(ToastKind::Error, "Failed to save rule", Some(e)),
        }
    }

    pub fn delete_rule(&mut self, id: &str) {
        match self.engine.delete_rule(id) {
            Ok(rules) => {
                self.config.rules = rules;
                self.push_toast(ToastKind::Info, "Process rule deleted", None);
            }
            Err(e) => self.push_toast(ToastKind::Error, "Failed to delete rule", Some(e)),
        }
    }

    pub fn clear_ledger(&mut self) {
        self.engine.clear_ledger();
        self.ledger.clear();
        self.push_toast(ToastKind::Info, "Decision Ledger cleared", None);
    }

    pub fn request_elevation(&mut self) {
        match relaunch_elevated() {
            Ok(()) => {
                self.single_instance.take();
                self.engine.request_explicit_quit();
                self.engine.shutdown();
                self.ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Err(e) => self.push_toast(ToastKind::Error, "Elevation cancelled or failed", Some(e)),
        }
    }

    pub fn release_unused_gpu_targets(&self, release_all: bool) {
        if let Some(ref rs) = self.render_state {
            let mut renderer = rs.renderer.write();
            if release_all {
                if let Some(s) = renderer.callback_resources.get_mut::<SingularityGpuResources>() {
                    s.release_offscreen(&rs.device);
                }
            }
            if release_all || self.active_view != ViewId::Lab {
                if let Some(d) = renderer.callback_resources.get_mut::<SiliconDieGpuResources>() {
                    d.release_offscreen(&rs.device);
                }
            }
        }
    }

    pub fn minimize_to_tray(&mut self) {
        self.window_hidden = true;
        self.close_prompt_open = false;
        self.engine.set_ui_active(false);
        self.release_unused_gpu_targets(true);
        self.ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        trim_process_working_set();
    }

    pub fn restore_from_tray(&mut self) {
        self.window_hidden = false;
        self.engine.set_ui_active(true);
        self.snap = self.engine.latest_snapshot();
        self.ledger = self.engine.get_ledger(Some(LEDGER_CAP));
        self.ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        self.ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        self.ctx.send_viewport_cmd(ViewportCommand::Focus);
        #[cfg(windows)]
        if self.hwnd != 0 {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_RESTORE};
            // SAFETY: valid top-level HWND owned by this window.
            unsafe {
                let h = HWND(self.hwnd as *mut core::ffi::c_void);
                let _ = ShowWindow(h, SW_RESTORE);
                let _ = SetForegroundWindow(h);
            }
        }
        apply_backdrop_to_hwnd(self.hwnd, self.is_dark(), &self.config.surface_material);
        // Re-check GitHub releases when opening from tray if >1 hour has passed since last check.
        let stale = self
            .last_update_check
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(3600));
        if self.config.auto_update_enabled && stale {
            self.check_for_updates(false, true);
        }
    }

    pub fn quit_completely(&mut self) {
        self.single_instance.take();
        self.engine.request_explicit_quit();
        self.engine.shutdown();
        self.ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /* ---------------- Async Background Worker Spawners ---------------- */

    fn spawn_action(
        &mut self,
        busy_key: Option<&str>,
        quiet: bool,
        post_refresh: PostRefresh,
        work: impl FnOnce(Arc<ArbiterEngine>) -> Result<LedgerEntry, String> + Send + 'static,
    ) {
        let bk = busy_key.map(|s| s.to_string());
        if let Some(ref k) = bk {
            self.busy_keys.insert(k.clone());
        }
        let eng = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = work(eng);
            let _ = tx.send(AppMsg::ActionDone {
                busy_key: bk,
                result,
                quiet,
                post_refresh,
            });
            ctx.request_repaint();
        });
    }

    pub fn refresh_power_plans(&self) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let plans = list_power_plans();
            let _ = tx.send(AppMsg::PowerPlans(plans));
            ctx.request_repaint();
        });
    }

    pub fn refresh_network(&self) {
        let eng = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let tcp = crate::sys::network::query_tcp_stack();
            let _ = tx.send(AppMsg::TcpStack(tcp));
            let nic = eng.get_nic_advanced();
            let _ = tx.send(AppMsg::NicAdvanced(nic));
            let qos = eng.get_qos_policies();
            let _ = tx.send(AppMsg::QosPolicies(qos));
            ctx.request_repaint();
        });
    }

    pub fn refresh_storage(&mut self) {
        self.busy_keys.insert("storage_refresh".into());
        let eng = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let rep = eng.get_storage_health();
            let _ = tx.send(AppMsg::StorageHealth(rep));
            ctx.request_repaint();
        });
    }

    pub fn refresh_graphics(&self) {
        let eng = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let st = eng.get_graphics_state();
            let _ = tx.send(AppMsg::GraphicsState(st));
            ctx.request_repaint();
        });
    }

    pub fn refresh_startup(&mut self) {
        self.busy_keys.insert("startup_refresh".into());
        let eng = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let items = eng.get_startup_items();
            let _ = tx.send(AppMsg::StartupItems(items));
            let gfx = eng.get_graphics_state();
            let _ = tx.send(AppMsg::GraphicsState(gfx));
            ctx.request_repaint();
        });
    }

    pub fn refresh_interrupts(&mut self) {
        self.busy_keys.insert("irq_refresh".into());
        let eng = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let state = eng.get_latency_tuning_state();
            let _ = tx.send(AppMsg::LatencyState(state));
            ctx.request_repaint();
        });
    }

    pub fn apply_device_interrupt_change(&mut self, busy_key: &str, req: InterruptChangeRequest) {
        self.spawn_action(Some(busy_key), false, PostRefresh::Interrupts, move |eng| {
            eng.apply_device_interrupt_change(req).1
        });
    }

    pub fn apply_optimal_irq_plan(&mut self) {
        self.spawn_action(Some("irq_plan"), false, PostRefresh::Interrupts, |eng| {
            eng.apply_optimal_irq_plan().1
        });
    }

    pub fn revert_all_interrupt_changes(&mut self) {
        self.spawn_action(Some("irq_revert"), false, PostRefresh::Interrupts, |eng| {
            eng.revert_all_interrupt_changes().1
        });
    }

    pub fn set_pcie_aspm(&mut self, mode: u32, on_ac: bool) {
        self.spawn_action(Some("irq_aspm"), false, PostRefresh::Interrupts, move |eng| {
            eng.set_pcie_aspm(mode, on_ac).1
        });
    }

    pub fn set_usb_selective_suspend(&mut self, enabled: bool, on_ac: bool) {
        self.spawn_action(Some("irq_usb"), false, PostRefresh::Interrupts, move |eng| {
            eng.set_usb_selective_suspend(enabled, on_ac).1
        });
    }

    pub fn check_for_updates(&mut self, manual: bool, auto_apply: bool) {
        if self.is_busy("update_check") || self.is_busy("update_apply") {
            return;
        }
        self.busy_keys.insert("update_check".into());
        self.update_status = UpdateStatus::Checking;
        self.last_update_check = Some(std::time::Instant::now());
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = check_latest_release();
            let _ = tx.send(AppMsg::UpdateChecked {
                result,
                manual,
                auto_apply,
            });
            ctx.request_repaint();
        });
    }

    pub fn apply_available_update(&mut self, info: ReleaseUpdateInfo) {
        if self.is_busy("update_apply") {
            return;
        }
        self.busy_keys.insert("update_apply".into());
        self.update_status = UpdateStatus::Applying(info.version.clone());
        let relaunch_minimized = self.window_hidden;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = download_verify_and_apply_update(&info, relaunch_minimized);
            let _ = tx.send(AppMsg::UpdateApplied(result));
            ctx.request_repaint();
        });
    }

    pub fn refresh_autostart(&self) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let a = get_autostart();
            let ea = get_elevated_autostart();
            let _ = tx.send(AppMsg::Autostart(a, ea));
            ctx.request_repaint();
        });
    }

    pub fn apply_process_action(&mut self, busy_key: Option<&str>, req: ProcessActionRequest) {
        self.spawn_action(busy_key, false, PostRefresh::Snapshot, move |eng| {
            eng.apply_process_action(req).1
        });
    }

    pub fn run_memory_reclaim(&mut self, busy_key: &str, mode: &str) {
        let mode_s = mode.to_string();
        self.spawn_action(Some(busy_key), false, PostRefresh::Snapshot, move |eng| {
            eng.run_memory_reclaim(&mode_s).1
        });
    }

    pub fn optimize_volume(&mut self, busy_key: &str, drive_letter: &str) {
        let dl = drive_letter.to_string();
        self.spawn_action(Some(busy_key), false, PostRefresh::Storage, move |eng| {
            eng.optimize_volume(&dl).1
        });
    }

    pub fn ensure_trim_enabled(&mut self) {
        self.spawn_action(Some("trim_en"), false, PostRefresh::Storage, |eng| {
            eng.ensure_trim_enabled().1
        });
    }

    pub fn set_disable_last_access(&mut self, disabled: bool) {
        self.spawn_action(Some("last_acc"), false, PostRefresh::Storage, move |eng| {
            eng.set_disable_last_access(disabled).1
        });
    }

    pub fn set_volume_8dot3(&mut self, drive_letter: &str, disable: bool) {
        let dl = drive_letter.to_string();
        let key = format!("8dot3-{drive_letter}");
        self.spawn_action(Some(&key), false, PostRefresh::Storage, move |eng| {
            eng.set_volume_8dot3(&dl, disable).1
        });
    }

    pub fn clean_safe_caches(&mut self, include_shader: bool) {
        self.spawn_action(Some("clean_cache"), false, PostRefresh::Storage, move |eng| {
            eng.clean_safe_caches(include_shader).1
        });
    }

    pub fn benchmark_dns(&mut self) {
        if self.is_busy("dns_bench") {
            return;
        }
        self.busy_keys.insert("dns_bench".into());
        let eng = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = eng.benchmark_dns();
            let _ = tx.send(AppMsg::DnsBench(res));
            ctx.request_repaint();
        });
    }

    pub fn set_dns_doh(&mut self, provider_id: &str) {
        let pid = provider_id.to_string();
        let key = format!("dns-{provider_id}");
        self.spawn_action(Some(&key), false, PostRefresh::Network, move |eng| {
            eng.set_dns_doh(&pid).1
        });
    }

    pub fn set_congestion_provider(&mut self, provider: &str) {
        let prov = provider.to_string();
        self.spawn_action(Some("tcp_cc"), false, PostRefresh::Network, move |eng| {
            let entry = eng.network_action(
                "Set congestion provider",
                "netsh int tcp set supplemental",
                || {
                    crate::sys::network::set_congestion_provider(&prov)
                        .map(|(msg, undo)| (msg, Some(undo)))
                },
            );
            if entry.success { Ok(entry) } else { Err(entry.detail) }
        });
    }

    pub fn set_tcp_option(&mut self, key: &str, value: &str) {
        let k = key.to_string();
        let v = value.to_string();
        let bk = format!("tcp-{key}");
        self.spawn_action(Some(&bk), false, PostRefresh::Network, move |eng| {
            let entry = eng.network_action("Set TCP option", "netsh int tcp set global", || {
                crate::sys::network::set_tcp_global_option(&k, &v)
                    .map(|(msg, undo)| (msg, Some(undo)))
            });
            if entry.success { Ok(entry) } else { Err(entry.detail) }
        });
    }

    pub fn set_network_throttling(&mut self, disabled: bool) {
        self.spawn_action(Some("tcp_throt"), false, PostRefresh::Network, move |eng| {
            let entry = eng.network_action("Set network throttling", "RegSetKeyValueW", || {
                crate::sys::network::set_network_throttling_disabled(disabled)
                    .map(|(msg, undo)| (msg, Some(undo)))
            });
            if entry.success { Ok(entry) } else { Err(entry.detail) }
        });
    }

    pub fn flush_dns_cache(&mut self) {
        self.spawn_action(Some("flush_dns"), false, PostRefresh::None, |eng| {
            let entry = eng.network_action("Flush DNS cache", "ipconfig /flushdns", || {
                crate::sys::network::flush_dns_cache().map(|msg| (msg, None))
            });
            if entry.success { Ok(entry) } else { Err(entry.detail) }
        });
    }

    pub fn reset_tcp_defaults(&mut self) {
        self.spawn_action(Some("reset_tcp"), false, PostRefresh::Network, |eng| {
            eng.reset_tcp_defaults().1
        });
    }

    pub fn set_nic_property(&mut self, keyword: &str, value: &str) {
        let kw = keyword.to_string();
        let val = value.to_string();
        let bk = format!("nic-{keyword}");
        self.spawn_action(Some(&bk), false, PostRefresh::Network, move |eng| {
            eng.set_nic_property(&kw, &val).1
        });
    }

    pub fn add_qos_policy(&mut self, name: &str, app_name: &str, dscp: u8) {
        let n = name.to_string();
        let a = app_name.to_string();
        self.spawn_action(Some("qos_add"), false, PostRefresh::Network, move |eng| {
            eng.add_qos_policy(&n, &a, dscp).1
        });
    }

    pub fn remove_qos_policy(&mut self, name: &str) {
        let n = name.to_string();
        let bk = format!("qos-del-{name}");
        self.spawn_action(Some(&bk), false, PostRefresh::Network, move |eng| {
            eng.remove_qos_policy(&n).1
        });
    }

    pub fn set_power_overlay(&mut self, overlay: &str) {
        let ov = overlay.to_string();
        let bk = format!("ov-{overlay}");
        self.spawn_action(Some(&bk), false, PostRefresh::PowerPlans, move |eng| {
            eng.set_power_overlay(&ov).1
        });
    }

    pub fn set_power_scheme(&mut self, guid: &str) {
        let g = guid.to_string();
        let bk = format!("plan-{guid}");
        self.spawn_action(Some(&bk), false, PostRefresh::PowerPlans, move |eng| {
            eng.set_power_scheme(&g).1
        });
    }

    pub fn set_epp_value(&mut self, value: u32, on_ac: bool) {
        let bk = if on_ac { "epp_ac" } else { "epp_dc" };
        self.spawn_action(Some(bk), false, PostRefresh::Snapshot, move |eng| {
            eng.set_epp_value(value, on_ac).1
        });
    }

    pub fn set_keep_awake(&mut self, enabled: bool) {
        self.spawn_action(Some("keep_awake"), false, PostRefresh::Config, move |eng| {
            eng.set_keep_awake(enabled).1
        });
    }

    pub fn set_app_gpu_preference(&mut self, exe_path: &str, pref: u8) {
        let p = exe_path.to_string();
        self.spawn_action(Some("gpu_pref"), false, PostRefresh::Graphics, move |eng| {
            eng.set_app_gpu_preference(&p, pref).1
        });
    }

    pub fn set_startup_item_enabled(&mut self, id: &str, enabled: bool) {
        let i = id.to_string();
        let bk = format!("st-{id}");
        self.spawn_action(Some(&bk), false, PostRefresh::Startup, move |eng| {
            eng.set_startup_item_enabled(&i, enabled).1
        });
    }

    pub fn undo_ledger_entry(&mut self, entry_id: u64) {
        let bk = format!("undo-{entry_id}");
        self.spawn_action(Some(&bk), false, PostRefresh::Ledger, move |eng| {
            eng.undo_ledger_entry(entry_id).1
        });
    }

    pub fn set_autostart_async(&mut self, enabled: bool) {
        self.busy_keys.insert("autostart".into());
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = set_autostart(enabled);
            let _ = tx.send(AppMsg::BoolActionDone {
                busy_key: Some("autostart".into()),
                title: if enabled { "Autostart enabled".into() } else { "Autostart disabled".into() },
                result: res,
                is_elevated_autostart: false,
            });
            ctx.request_repaint();
        });
    }

    pub fn set_elevated_autostart_async(&mut self, enabled: bool) {
        self.busy_keys.insert("elev_autostart".into());
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = set_elevated_autostart(enabled);
            let _ = tx.send(AppMsg::BoolActionDone {
                busy_key: Some("elev_autostart".into()),
                title: if enabled {
                    "Silent Auto-Elevate task scheduled".into()
                } else {
                    "Auto-Elevate task removed".into()
                },
                result: res,
                is_elevated_autostart: true,
            });
            ctx.request_repaint();
        });
    }

    pub fn preview_calibration(&mut self, answers: CalibrationAnswers) {
        self.wizard_ui.loading_blueprint = true;
        let eng = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let bp = eng.preview_calibration(answers);
            let _ = tx.send(AppMsg::CalibrationPreview(bp));
            ctx.request_repaint();
        });
    }

    pub fn apply_calibration(&mut self, answers: CalibrationAnswers) {
        self.wizard_ui.applying = true;
        let eng = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = eng.apply_calibration(answers).map(|(r, _)| r);
            let _ = tx.send(AppMsg::CalibrationApplied(res));
            ctx.request_repaint();
        });
    }

    pub fn restore_windows_defaults(&mut self) {
        self.busy_keys.insert("restore_defaults".into());
        let eng = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = eng.restore_windows_defaults();
            let _ = tx.send(AppMsg::RestoredDefaults(res));
            ctx.request_repaint();
        });
    }

    fn merge_ledger_entry(&mut self, entry: LedgerEntry) {
        let now_sec = self.ctx.input(|i| i.time);
        self.singularity.on_ledger_entry(&entry, now_sec);
        if entry.success {
            if let Some(last) = self.history.back_mut() {
                last.event_tag = Some(entry.action.clone());
            }
        }
        if let Some(pos) = self.ledger.iter().position(|e| e.id == entry.id) {
            self.ledger[pos] = entry;
        } else {
            self.ledger.insert(0, entry);
            if self.ledger.len() > LEDGER_CAP {
                self.ledger.truncate(LEDGER_CAP);
            }
        }
    }

    fn drain_messages(&mut self) {
        let mut drained = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            drained.push(msg);
        }
        for msg in drained {
            match msg {
                AppMsg::Engine(EngineEvent::Telemetry(snap)) => {
                    if !self.energy_ui.epp_synced {
                        if let Some(ac) = snap.power.epp_ac {
                            self.energy_ui.epp_ac_draft = ac;
                        }
                        if let Some(dc) = snap.power.epp_dc {
                            self.energy_ui.epp_dc_draft = dc;
                        }
                        self.energy_ui.epp_synced = true;
                    }
                    let pt = snapshot_to_point(&snap);
                    if self.history.len() >= HISTORY_CAPACITY {
                        self.history.pop_front();
                    }
                    self.history.push_back(pt);
                    self.snap = snap;
                }
                AppMsg::Engine(EngineEvent::Ledger(entry)) => {
                    self.merge_ledger_entry(entry);
                }
                AppMsg::Engine(EngineEvent::Theme {
                    info,
                    effective_dark,
                    material,
                }) => {
                    self.windows_theme = info;
                    apply_backdrop_to_hwnd(self.hwnd, effective_dark, &material);
                    self.sync_theme_and_backdrop();
                }
                AppMsg::Tray(act) => match act {
                    TrayAction::Open => self.restore_from_tray(),
                    TrayAction::SetIntent(mode) => self.set_intent_mode(mode),
                    TrayAction::Quit => self.quit_completely(),
                },
                AppMsg::PowerPlans(plans) => self.power_plans = plans,
                AppMsg::TcpStack(tcp) => self.tcp_stack = Some(tcp),
                AppMsg::StorageHealth(rep) => {
                    self.busy_keys.remove("storage_refresh");
                    self.storage_health = Some(rep);
                }
                AppMsg::NicAdvanced(nic) => self.nic_advanced = Some(nic),
                AppMsg::QosPolicies(qos) => self.qos_policies = qos,
                AppMsg::GraphicsState(gfx) => self.graphics_state = Some(gfx),
                AppMsg::StartupItems(items) => {
                    self.busy_keys.remove("startup_refresh");
                    self.startup_items = items;
                }
                AppMsg::LatencyState(st) => {
                    self.busy_keys.remove("irq_refresh");
                    self.latency_state = Some(st);
                }
                AppMsg::UpdateChecked {
                    result,
                    manual,
                    auto_apply,
                } => {
                    self.busy_keys.remove("update_check");
                    match result {
                        Ok(UpdateCheckOutcome::UpToDate { current }) => {
                            self.update_status = UpdateStatus::UpToDate;
                            if manual {
                                self.push_toast(
                                    ToastKind::Info,
                                    format!("Quasar v{current} is up to date"),
                                    None,
                                );
                            }
                        }
                        Ok(UpdateCheckOutcome::UpdateAvailable(info)) => {
                            let ver = info.version.clone();
                            if auto_apply && self.config.auto_update_enabled {
                                self.push_toast(
                                    ToastKind::Info,
                                    format!("Updating to Quasar v{ver}..."),
                                    Some("Downloading & verifying SHA-256 from GitHub Releases.".into()),
                                );
                                self.apply_available_update(info);
                            } else {
                                self.update_status = UpdateStatus::Available(info);
                                self.push_toast(
                                    ToastKind::Info,
                                    format!("Quasar v{ver} is available"),
                                    Some("Click the update pill or Settings to install.".into()),
                                );
                            }
                        }
                        Err(e) => {
                            self.update_status = UpdateStatus::Error(e.clone());
                            if manual {
                                self.push_toast(ToastKind::Error, "Update check failed", Some(e));
                            }
                        }
                    }
                }
                AppMsg::UpdateApplied(res) => {
                    self.busy_keys.remove("update_apply");
                    match res {
                        Ok(_msg) => {
                            // Updated binary has already been verified, swapped, and spawned; exit cleanly.
                            self.quit_completely();
                        }
                        Err(e) => {
                            self.update_status = UpdateStatus::Error(e.clone());
                            self.push_toast(ToastKind::Error, "Auto-update failed", Some(e));
                        }
                    }
                }
                AppMsg::DnsBench(res) => {
                    self.busy_keys.remove("dns_bench");
                    if let Some(best) = res.iter().find(|r| r.recommended).or_else(|| res.first()) {
                        let detail = match best.median_ms {
                            Some(ms) => format!("{ms:.1} ms median ({})", best.primary_ip),
                            None => best.primary_ip.clone(),
                        };
                        self.push_toast(
                            ToastKind::Info,
                            format!("Fastest DNS: {}", best.name),
                            Some(detail),
                        );
                    }
                    self.dns_results = res;
                }
                AppMsg::Autostart(a, ea) => {
                    self.autostart = a;
                    self.elevated_autostart = ea;
                }
                AppMsg::CalibrationPreview(bp) => {
                    self.wizard_ui.loading_blueprint = false;
                    self.wizard_ui.blueprint = Some(bp);
                }
                AppMsg::CalibrationApplied(res) => {
                    self.wizard_ui.applying = false;
                    match res {
                        Ok(applied) => {
                            for e in applied.entries {
                                self.merge_ledger_entry(e);
                            }
                            self.config = applied.config;
                            self.force_wizard = false;
                            self.active_view = ViewId::Deck;
                            self.sync_theme_and_backdrop();
                            let detail = if applied.skipped_elevation_count > 0 {
                                format!(
                                    "{} settings applied ({} require Admin — ready anytime in Settings).",
                                    applied.applied_count, applied.skipped_elevation_count
                                )
                            } else {
                                format!("{} hardware & governor optimizations active.", applied.applied_count)
                            };
                            self.push_toast(ToastKind::Success, "Calibration Complete", Some(detail));
                        }
                        Err(e) => {
                            self.push_toast(ToastKind::Error, "Calibration failed", Some(e));
                        }
                    }
                }
                AppMsg::RestoredDefaults(res) => {
                    self.busy_keys.remove("restore_defaults");
                    self.settings_ui.confirm_restore = false;
                    match res {
                        Ok((entries, cfg, is_dark)) => {
                            for e in entries {
                                self.merge_ledger_entry(e);
                            }
                            apply_backdrop_to_hwnd(self.hwnd, is_dark, &cfg.surface_material);
                            self.config = cfg;
                            self.sync_theme_and_backdrop();
                            self.refresh_network();
                            self.refresh_power_plans();
                            self.push_toast(
                                ToastKind::Success,
                                "Windows Defaults Restored",
                                Some("All Quasar tweaks reverted cleanly.".into()),
                            );
                        }
                        Err(e) => {
                            self.push_toast(ToastKind::Error, "Restore failed", Some(e));
                        }
                    }
                }
                AppMsg::ActionDone {
                    busy_key,
                    result,
                    quiet,
                    post_refresh,
                } => {
                    if let Some(k) = busy_key {
                        self.busy_keys.remove(&k);
                    }
                    match result {
                        Ok(entry) => {
                            let ok = entry.success;
                            let act = entry.action.clone();
                            let det = if entry.detail.is_empty() {
                                entry.reason.clone()
                            } else {
                                entry.detail.clone()
                            };
                            self.merge_ledger_entry(entry);
                            if !quiet {
                                self.push_toast(
                                    if ok { ToastKind::Success } else { ToastKind::Error },
                                    act,
                                    Some(det),
                                );
                            }
                        }
                        Err(err) => {
                            if !quiet {
                                self.push_toast(ToastKind::Error, "Action failed", Some(err));
                            }
                        }
                    }
                    match post_refresh {
                        PostRefresh::None => {}
                        PostRefresh::Snapshot => {
                            self.snap = self.engine.latest_snapshot();
                        }
                        PostRefresh::Network => self.refresh_network(),
                        PostRefresh::PowerPlans => {
                            self.snap = self.engine.latest_snapshot();
                            self.refresh_power_plans();
                        }
                        PostRefresh::Storage => self.refresh_storage(),
                        PostRefresh::Graphics => self.refresh_graphics(),
                        PostRefresh::Startup => self.refresh_startup(),
                        PostRefresh::Interrupts => self.refresh_interrupts(),
                        PostRefresh::Ledger => {
                            self.snap = self.engine.latest_snapshot();
                            self.ledger = self.engine.get_ledger(Some(LEDGER_CAP));
                        }
                        PostRefresh::Config => {
                            self.snap = self.engine.latest_snapshot();
                            self.config = self.engine.config();
                        }
                    }
                }
                AppMsg::BoolActionDone {
                    busy_key,
                    title,
                    result,
                    is_elevated_autostart,
                } => {
                    if let Some(k) = busy_key {
                        self.busy_keys.remove(&k);
                    }
                    match result {
                        Ok(val) => {
                            if is_elevated_autostart || self.privilege.is_elevated {
                                self.elevated_autostart = val;
                                self.autostart = val;
                            } else {
                                self.autostart = val;
                            }
                            self.push_toast(ToastKind::Success, title, None);
                        }
                        Err(e) => {
                            self.push_toast(ToastKind::Error, "Autostart update failed", Some(e));
                        }
                    }
                }
            }
        }

        // Expire stale toasts
        let now = self.ctx.input(|i| i.time);
        self.toasts.retain(|t| t.expires_at > now);
    }

    pub fn build_diagnostics_json(&self) -> String {
        let val = serde_json::json!({
            "app": format!("Quasar v{CURRENT_VERSION} (100% Pure Rust)"),
            "generatedAtMs": now_ms(),
            "topology": &self.topology,
            "privilege": &self.privilege,
            "config": &self.config,
            "selfEfficiency": {
                "arbiterCpuPct": self.snap.arbiter_cpu_pct,
                "arbiterRamMb": self.snap.arbiter_ram_mb,
                "vitalityScore": self.snap.vitality_score,
            },
            "gpu": &self.snap.gpu,
            "tcpStack": &self.tcp_stack,
            "nicAdvanced": &self.nic_advanced,
            "storageHealth": &self.storage_health,
            "recentLedger": &self.ledger[..self.ledger.len().min(25)],
        });
        serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into())
    }
}

impl eframe::App for QuasarApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_messages();

        // Intercept OS close button -> hide to tray unless explicit quit
        if ctx.input(|i| i.viewport().close_requested()) && !self.engine.is_explicit_quit() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.always_minimize_to_tray {
                self.minimize_to_tray();
            } else {
                self.close_prompt_open = true;
            }
        }

        // Pause telemetry/GPU work when minimized
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let active = !self.window_hidden && !minimized;
        if self.engine.is_ui_active() != active {
            self.engine.set_ui_active(active);
        }

        // One-shot post-startup working-set trim once initial shader compile & font upload settle
        if !self.startup_trimmed && self.startup_instant.elapsed().as_secs_f32() >= 3.0 {
            self.startup_trimmed = true;
            trim_process_working_set();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.sync_theme_and_backdrop();
        let theme = self.current_theme();

        // Global Ctrl+Shift+P shortcut toggles Standard <-> Pro Mode
        if ctx.input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::P)) {
            self.toggle_pro_mode();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.palette_open = false;
            self.quick_tune_open = false;
            self.legend_open = false;
            self.active_view_legend = None;
            self.close_prompt_open = false;
        }

        // Multi-radial Dark Obsidian / Light Frost atmospheric ambient backdrop (matches index.css)
        let full_rect = ui.max_rect();
        let p = ui.painter();
        p.rect_filled(full_rect, 0.0, theme.window_bg);
        if theme.material != SurfaceMaterial::Solid {
            let [ar, ag, ab] = theme.accent_rgb;
            if theme.is_dark {
                // Soft concentric top-left accent aura
                for (rad, alpha) in [(480.0, 9u8), (320.0, 12u8), (180.0, 14u8)] {
                    p.circle_filled(
                        Pos2::new(full_rect.left() + full_rect.width() * 0.12, full_rect.top() - 20.0),
                        rad,
                        Color32::from_rgba_unmultiplied(ar, ag, ab, alpha),
                    );
                }
                // Top-right cosmic obsidian-violet aura
                for (rad, alpha) in [(440.0, 16u8), (260.0, 18u8)] {
                    p.circle_filled(
                        Pos2::new(full_rect.right() - full_rect.width() * 0.06, full_rect.top() + 40.0),
                        rad,
                        Color32::from_rgba_unmultiplied(64, 34, 128, alpha),
                    );
                }
                // Bottom-center deep teal horizon sheen
                p.circle_filled(
                    Pos2::new(full_rect.center().x, full_rect.bottom() + 40.0),
                    420.0,
                    Color32::from_rgba_unmultiplied(16, 68, 86, 16),
                );
            } else {
                p.circle_filled(
                    Pos2::new(full_rect.left() + 180.0, full_rect.top() - 40.0),
                    360.0,
                    Color32::from_rgba_unmultiplied(ar, ag, ab, 22),
                );
                p.circle_filled(
                    Pos2::new(full_rect.right() - 100.0, full_rect.top() + 30.0),
                    320.0,
                    Color32::from_rgba_unmultiplied(150, 120, 255, 18),
                );
            }
        }

        // Native borderless edge resize handles
        handle_frameless_resize(&ctx, full_rect);

        let show_wizard = self.force_wizard || !self.config.onboarding_completed;
        if show_wizard {
            crate::ui::views::ignition_wizard::show(self, ui, &theme);
        } else {
            crate::ui::shell::show(self, ui, &theme);
        }

        // Crisp 1px outer frameless window glass edge hairline
        ui.painter().rect_stroke(
            full_rect.shrink(0.5),
            0.0,
            egui::Stroke::new(1.0, theme.border),
            egui::StrokeKind::Inside,
        );
    }

    fn on_exit(&mut self) {
        self.single_instance.take();
        self.engine.shutdown();
    }
}

fn snapshot_to_point(s: &TelemetrySnapshot) -> TelemetryHistoryPoint {
    let standby_pct = if s.memory.total_mb > 0 {
        ((s.memory.cached_standby_mb as f32 / s.memory.total_mb as f32) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    TelemetryHistoryPoint {
        timestamp_sec: s.timestamp_ms as f64 / 1000.0,
        cpu: s.total_cpu_pct,
        dpc: s.total_dpc_pct,
        ram: s.memory.load_pct as f32,
        standby_pct,
        disk_read_mb: s.storage.read_mb_s as f32,
        disk_write_mb: s.storage.write_mb_s as f32,
        gpu_util: s.gpu.util_pct.unwrap_or(0.0),
        net_rx_kb: s.network.rx_kb_s as f32,
        net_tx_kb: s.network.tx_kb_s as f32,
        ping_ms: s.network.ping_ms.unwrap_or(0.0),
        event_tag: None,
    }
}

fn extract_hwnd(cc: &eframe::CreationContext<'_>) -> isize {
    #[cfg(windows)]
    {
        if let Ok(handle) = cc.window_handle() {
            if let raw_window_handle::RawWindowHandle::Win32(h) = handle.as_raw() {
                return h.hwnd.get();
            }
        }
    }
    #[cfg(not(windows))]
    let _ = cc;
    0
}

fn configure_fonts(ctx: &egui::Context) {
    // Load crisp Windows system fonts (Segoe UI + Cascadia Mono) and drop unused bundled
    // fallback fonts (Ubuntu-Light, Hack, NotoEmoji, emoji-icon-font) to minimize RAM.
    let prop_bytes = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\SegUIVar.ttf",
    ]
    .into_iter()
    .find_map(|p| std::fs::read(p).ok());

    let mono_bytes = [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ]
    .into_iter()
    .find_map(|p| std::fs::read(p).ok());

    if let (Some(prop), Some(mono)) = (prop_bytes, mono_bytes) {
        let mut fonts = egui::FontDefinitions::empty();
        fonts
            .font_data
            .insert("segoe_ui".into(), Arc::new(egui::FontData::from_owned(prop)));
        fonts.font_data.insert(
            "cascadia_mono".into(),
            Arc::new(egui::FontData::from_owned(mono)),
        );
        fonts
            .families
            .insert(egui::FontFamily::Proportional, vec!["segoe_ui".into()]);
        fonts.families.insert(
            egui::FontFamily::Monospace,
            vec!["cascadia_mono".into(), "segoe_ui".into()],
        );
        ctx.set_fonts(fonts);
    } else {
        ctx.set_fonts(egui::FontDefinitions::default());
    }
}

fn trim_process_working_set() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Memory::{
            SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS,
        };
        use windows::Win32::System::Threading::GetCurrentProcess;
        let _ = SetProcessWorkingSetSizeEx(
            GetCurrentProcess(),
            usize::MAX,
            usize::MAX,
            SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
        );
    }
}

fn handle_frameless_resize(ctx: &egui::Context, rect: egui::Rect) {
    use egui::ResizeDirection;
    let margin = 6.0;
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let left = pos.x < rect.left() + margin;
    let right = pos.x > rect.right() - margin;
    let top = pos.y < rect.top() + margin;
    let bottom = pos.y > rect.bottom() - margin;
    let dir = match (left, right, top, bottom) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (_, true, true, _) => Some(ResizeDirection::NorthEast),
        (true, _, _, true) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, _, _, _) => Some(ResizeDirection::West),
        (_, true, _, _) => Some(ResizeDirection::East),
        (_, _, true, _) => Some(ResizeDirection::North),
        (_, _, _, true) => Some(ResizeDirection::South),
        _ => None,
    };
    if let Some(d) = dir {
        let icon = match d {
            ResizeDirection::North | ResizeDirection::South => egui::CursorIcon::ResizeVertical,
            ResizeDirection::East | ResizeDirection::West => egui::CursorIcon::ResizeHorizontal,
            ResizeDirection::NorthWest | ResizeDirection::SouthEast => egui::CursorIcon::ResizeNwSe,
            ResizeDirection::NorthEast | ResizeDirection::SouthWest => egui::CursorIcon::ResizeNeSw,
        };
        ctx.set_cursor_icon(icon);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }
}
