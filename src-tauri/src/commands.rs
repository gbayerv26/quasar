use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::governor::autopilot::{apply_backdrop_to_main_window, ArbiterEngine};
use crate::sys::power::list_power_plans;
use crate::sys::privileges::{
    get_autostart as sys_get_autostart, get_elevated_autostart as sys_get_elevated_autostart,
    relaunch_elevated, set_autostart as sys_set_autostart,
    set_elevated_autostart as sys_set_elevated_autostart,
};
use crate::sys::types::{
    ArbiterConfig, CalibrationAnswers, CalibrationApplyResult, CalibrationBlueprint,
    DnsBenchmarkResult, HardwareTopology, LedgerEntry, NicAdvancedState, PowerPlanInfo,
    PrivilegeStatus, ProcessActionRequest, ProcessRule, QosPolicyInfo, StartupItem,
    StorageHealthReport, SystemGraphicsState, TelemetrySnapshot, WindowsThemeInfo,
};

fn emit_optional_ledger(app: &AppHandle, entry: Option<LedgerEntry>) {
    if let Some(ref e) = entry {
        let _ = app.emit("arbiter://ledger", e);
    }
}

#[tauri::command]
pub fn get_topology(engine: State<'_, Arc<ArbiterEngine>>) -> Result<HardwareTopology, String> {
    Ok(engine.topology())
}

#[tauri::command]
pub fn get_telemetry_snapshot(
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<TelemetrySnapshot, String> {
    Ok(engine.latest_snapshot())
}

#[tauri::command]
pub fn get_privilege_status(
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<PrivilegeStatus, String> {
    Ok(engine.privilege_status())
}

#[tauri::command]
pub fn get_windows_theme(
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<WindowsThemeInfo, String> {
    Ok(engine.windows_theme())
}

#[tauri::command]
pub fn get_power_plans() -> Result<Vec<PowerPlanInfo>, String> {
    Ok(list_power_plans())
}

#[tauri::command]
pub fn get_config(engine: State<'_, Arc<ArbiterEngine>>) -> Result<ArbiterConfig, String> {
    Ok(engine.config())
}

#[tauri::command]
pub fn update_config(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    config: ArbiterConfig,
) -> Result<ArbiterConfig, String> {
    let (updated, is_dark) = engine.update_config(config)?;
    apply_backdrop_to_main_window(&app, is_dark, &updated.surface_material);
    Ok(updated)
}

#[tauri::command]
pub fn set_intent_mode(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    mode: String,
) -> Result<ArbiterConfig, String> {
    let updated = engine.set_intent_mode(mode)?;
    let _ = app.emit("arbiter://telemetry", engine.latest_snapshot());
    Ok(updated)
}

#[tauri::command]
pub fn apply_process_action(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    req: ProcessActionRequest,
) -> Result<LedgerEntry, String> {
    let (entry, res) = engine.apply_process_action(req);
    emit_optional_ledger(&app, entry);
    res
}

#[tauri::command]
pub fn upsert_rule(
    engine: State<'_, Arc<ArbiterEngine>>,
    rule: ProcessRule,
) -> Result<Vec<ProcessRule>, String> {
    engine.upsert_rule(rule)
}

#[tauri::command]
pub fn delete_rule(
    engine: State<'_, Arc<ArbiterEngine>>,
    rule_id: String,
) -> Result<Vec<ProcessRule>, String> {
    engine.delete_rule(&rule_id)
}

#[tauri::command]
pub fn export_config_json(engine: State<'_, Arc<ArbiterEngine>>) -> Result<String, String> {
    engine.export_config_json()
}

#[tauri::command]
pub fn import_config_json(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    json: String,
) -> Result<ArbiterConfig, String> {
    let (updated, is_dark) = engine.import_config_json(&json)?;
    apply_backdrop_to_main_window(&app, is_dark, &updated.surface_material);
    Ok(updated)
}

#[tauri::command]
pub fn set_power_overlay(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    overlay: String,
) -> Result<LedgerEntry, String> {
    let (entry, res) = engine.set_power_overlay(&overlay);
    emit_optional_ledger(&app, entry);
    res
}

#[tauri::command]
pub fn set_power_scheme(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    guid: String,
) -> Result<LedgerEntry, String> {
    let (entry, res) = engine.set_power_scheme(&guid);
    emit_optional_ledger(&app, entry);
    res
}

#[tauri::command]
pub fn set_epp_value(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    value: u32,
    on_ac: bool,
) -> Result<LedgerEntry, String> {
    let (entry, res) = engine.set_epp_value(value, on_ac);
    emit_optional_ledger(&app, entry);
    res
}

#[tauri::command]
pub fn set_keep_awake(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    enabled: bool,
) -> Result<LedgerEntry, String> {
    let (entry, res) = engine.set_keep_awake(enabled);
    emit_optional_ledger(&app, entry);
    res
}

#[tauri::command]
pub fn run_memory_reclaim(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    mode: String,
) -> Result<LedgerEntry, String> {
    let (entry, res) = engine.run_memory_reclaim(&mode);
    emit_optional_ledger(&app, entry);
    res
}

#[tauri::command]
pub fn get_ledger(
    engine: State<'_, Arc<ArbiterEngine>>,
    limit: Option<usize>,
) -> Result<Vec<LedgerEntry>, String> {
    Ok(engine.get_ledger(limit))
}

#[tauri::command]
pub fn undo_ledger_entry(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    entry_id: u64,
) -> Result<LedgerEntry, String> {
    let (entry, res) = engine.undo_ledger_entry(entry_id);
    emit_optional_ledger(&app, entry);
    res
}

#[tauri::command]
pub fn clear_ledger(engine: State<'_, Arc<ArbiterEngine>>) -> Result<(), String> {
    engine.clear_ledger();
    Ok(())
}

#[tauri::command]
pub fn request_elevation(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<(), String> {
    relaunch_elevated()?;
    engine.shutdown();
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub fn set_autostart(enabled: bool) -> Result<bool, String> {
    sys_set_autostart(enabled)
}

#[tauri::command]
pub fn get_autostart() -> Result<bool, String> {
    Ok(sys_get_autostart())
}

#[tauri::command]
pub fn get_elevated_autostart() -> Result<bool, String> {
    Ok(sys_get_elevated_autostart())
}

#[tauri::command]
pub fn set_elevated_autostart(enabled: bool) -> Result<bool, String> {
    sys_set_elevated_autostart(enabled)
}

#[tauri::command]
pub async fn get_tcp_stack() -> Result<crate::sys::types::TcpStackState, String> {
    Ok(crate::sys::network::query_tcp_stack())
}

fn network_result(app: &AppHandle, entry: LedgerEntry) -> Result<LedgerEntry, String> {
    let _ = app.emit("arbiter://ledger", &entry);
    if entry.success {
        Ok(entry)
    } else {
        Err(entry.detail)
    }
}

#[tauri::command]
pub async fn set_congestion_provider(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    provider: String,
) -> Result<LedgerEntry, String> {
    network_result(
        &app,
        engine.network_action(
            "Set congestion provider",
            "netsh int tcp set supplemental",
            || {
                crate::sys::network::set_congestion_provider(&provider)
                    .map(|(msg, undo)| (msg, Some(undo)))
            },
        ),
    )
}

#[tauri::command]
pub async fn set_tcp_option(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    key: String,
    value: String,
) -> Result<LedgerEntry, String> {
    network_result(
        &app,
        engine.network_action("Set TCP option", "netsh int tcp set global", || {
            crate::sys::network::set_tcp_global_option(&key, &value)
                .map(|(msg, undo)| (msg, Some(undo)))
        }),
    )
}

#[tauri::command]
pub async fn set_network_throttling(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    disabled: bool,
) -> Result<LedgerEntry, String> {
    network_result(
        &app,
        engine.network_action("Set network throttling", "RegSetKeyValueW", || {
            crate::sys::network::set_network_throttling_disabled(disabled)
                .map(|(msg, undo)| (msg, Some(undo)))
        }),
    )
}

#[tauri::command]
pub async fn flush_dns_cache(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<LedgerEntry, String> {
    network_result(
        &app,
        engine.network_action("Flush DNS cache", "ipconfig /flushdns", || {
            crate::sys::network::flush_dns_cache().map(|msg| (msg, None))
        }),
    )
}

fn emit_and_return(
    app: &AppHandle,
    (entry, res): (LedgerEntry, Result<LedgerEntry, String>),
) -> Result<LedgerEntry, String> {
    let _ = app.emit("arbiter://ledger", &entry);
    res
}

#[tauri::command]
pub async fn get_storage_health(
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<StorageHealthReport, String> {
    Ok(engine.get_storage_health())
}

#[tauri::command]
pub async fn optimize_volume(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    drive_letter: String,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.optimize_volume(&drive_letter))
}

#[tauri::command]
pub async fn ensure_trim_enabled(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.ensure_trim_enabled())
}

#[tauri::command]
pub async fn set_disable_last_access(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    disabled: bool,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.set_disable_last_access(disabled))
}

#[tauri::command]
pub async fn set_volume_8dot3(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    drive_letter: String,
    disable: bool,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.set_volume_8dot3(&drive_letter, disable))
}

#[tauri::command]
pub async fn clean_safe_caches(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    include_shader: bool,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.clean_safe_caches(include_shader))
}

#[tauri::command]
pub async fn benchmark_dns(
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<Vec<DnsBenchmarkResult>, String> {
    Ok(engine.benchmark_dns())
}

#[tauri::command]
pub async fn set_dns_doh(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    provider_id: String,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.set_dns_doh(&provider_id))
}

#[tauri::command]
pub async fn get_nic_advanced(
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<NicAdvancedState, String> {
    Ok(engine.get_nic_advanced())
}

#[tauri::command]
pub async fn set_nic_eee(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    enabled: bool,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.set_nic_eee(enabled))
}

#[tauri::command]
pub async fn set_nic_interrupt_moderation(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    enabled: bool,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.set_nic_interrupt_moderation(enabled))
}

#[tauri::command]
pub async fn set_nic_property(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    keyword: String,
    value: String,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.set_nic_property(&keyword, &value))
}

#[tauri::command]
pub async fn get_qos_policies(
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<Vec<QosPolicyInfo>, String> {
    Ok(engine.get_qos_policies())
}

#[tauri::command]
pub async fn add_qos_policy(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    name: String,
    app_name: String,
    dscp_value: u8,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.add_qos_policy(&name, &app_name, dscp_value))
}

#[tauri::command]
pub async fn remove_qos_policy(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    name: String,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.remove_qos_policy(&name))
}

#[tauri::command]
pub async fn reset_tcp_defaults(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.reset_tcp_defaults())
}

#[tauri::command]
pub async fn get_graphics_state(
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<SystemGraphicsState, String> {
    Ok(engine.get_graphics_state())
}

#[tauri::command]
pub async fn set_app_gpu_preference(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    exe_path: String,
    preference: u8,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.set_app_gpu_preference(&exe_path, preference))
}

#[tauri::command]
pub async fn get_startup_items(
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<Vec<StartupItem>, String> {
    Ok(engine.get_startup_items())
}

#[tauri::command]
pub async fn set_startup_item_enabled(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    id: String,
    enabled: bool,
) -> Result<LedgerEntry, String> {
    emit_and_return(&app, engine.set_startup_item_enabled(&id, enabled))
}

#[tauri::command]
pub async fn preview_calibration(
    engine: State<'_, Arc<ArbiterEngine>>,
    answers: CalibrationAnswers,
) -> Result<CalibrationBlueprint, String> {
    Ok(engine.preview_calibration(answers))
}

#[tauri::command]
pub async fn apply_calibration(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    answers: CalibrationAnswers,
) -> Result<CalibrationApplyResult, String> {
    let (res, is_dark) = engine.apply_calibration(answers)?;
    for entry in &res.entries {
        let _ = app.emit("arbiter://ledger", entry);
    }
    let _ = app.emit("arbiter://telemetry", engine.latest_snapshot());
    apply_backdrop_to_main_window(&app, is_dark, &res.config.surface_material);
    Ok(res)
}

#[tauri::command]
pub async fn restore_windows_defaults(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
) -> Result<Vec<LedgerEntry>, String> {
    let (entries, cfg, is_dark) = engine.restore_windows_defaults()?;
    for entry in &entries {
        let _ = app.emit("arbiter://ledger", entry);
    }
    let _ = app.emit("arbiter://telemetry", engine.latest_snapshot());
    apply_backdrop_to_main_window(&app, is_dark, &cfg.surface_material);
    Ok(entries)
}

#[tauri::command]
pub fn set_surface_material(
    app: AppHandle,
    engine: State<'_, Arc<ArbiterEngine>>,
    material: String,
) -> Result<ArbiterConfig, String> {
    let (updated, is_dark) = engine.set_surface_material(material)?;
    apply_backdrop_to_main_window(&app, is_dark, &updated.surface_material);
    Ok(updated)
}

#[tauri::command]
pub fn quit_app(app: AppHandle, engine: State<'_, Arc<ArbiterEngine>>) -> Result<(), String> {
    engine.request_explicit_quit();
    engine.shutdown();
    app.exit(0);
    Ok(())
}
