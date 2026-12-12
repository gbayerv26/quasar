pub mod commands;
pub mod governor;
pub mod sys;

use std::sync::Arc;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};

use crate::governor::autopilot::{apply_backdrop_to_main_window, ArbiterEngine};

fn show_main_window(app: &tauri::AppHandle, engine: &ArbiterEngine) {
    engine.set_ui_active(true);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = window.emit("arbiter://render-active", true);
        return;
    }

    // Recreate the WebView2 UI on demand after tray teardown (~150ms, 0% GPU & ~15 MiB RAM while in tray).
    if let Some(win_cfg) = app.config().app.windows.first() {
        if let Ok(builder) = WebviewWindowBuilder::from_config(app, win_cfg) {
            if let Ok(win) = builder.build() {
                let cfg = engine.config();
                apply_backdrop_to_main_window(app, engine.effective_is_dark(), &cfg.surface_material);
                let _ = win.show();
                let _ = win.set_focus();
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let engine = Arc::new(ArbiterEngine::new());
    let engine_setup = Arc::clone(&engine);
    let engine_win = Arc::clone(&engine);
    let engine_run = Arc::clone(&engine);

    let app = tauri::Builder::default()
        .manage(engine)
        .setup(move |app| {
            let cfg = engine_setup.config();
            let is_dark = engine_setup.effective_is_dark();

            let start_hidden = cfg.start_minimized
                || std::env::args()
                    .any(|a| a.eq_ignore_ascii_case("--minimized") || a.eq_ignore_ascii_case("--tray"));
            if start_hidden {
                engine_setup.set_ui_active(false);
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.destroy();
                }
            } else {
                engine_setup.set_ui_active(true);
                apply_backdrop_to_main_window(app.handle(), is_dark, &cfg.surface_material);
            }

            // Build native Windows 11 System Tray menu
            let item_open = MenuItem::with_id(app, "open", "Open Quasar", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let item_adaptive =
                MenuItem::with_id(app, "mode_adaptive", "Adaptive Auto", true, None::<&str>)?;
            let item_focus = MenuItem::with_id(app, "mode_focus", "Focus", true, None::<&str>)?;
            let item_throughput =
                MenuItem::with_id(app, "mode_throughput", "Throughput", true, None::<&str>)?;
            let item_quiet = MenuItem::with_id(app, "mode_quiet", "Quiet", true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let item_quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

            let tray_menu = Menu::with_items(
                app,
                &[
                    &item_open,
                    &sep1,
                    &item_adaptive,
                    &item_focus,
                    &item_throughput,
                    &item_quiet,
                    &sep2,
                    &item_quit,
                ],
            )?;

            let engine_menu = Arc::clone(&engine_setup);
            let engine_tray_click = Arc::clone(&engine_setup);
            let mut tray_builder = TrayIconBuilder::with_id("arbiter-tray")
                .menu(&tray_menu)
                .tooltip("Quasar — Running in Background (Right-click to Quit)")
                .show_menu_on_left_click(false)
                .on_menu_event(move |app_handle, event| match event.id.as_ref() {
                    "open" => show_main_window(app_handle, &engine_menu),
                    "mode_adaptive" => {
                        if engine_menu.set_intent_mode("adaptive".to_string()).is_ok()
                            && engine_menu.is_ui_active()
                        {
                            let _ = app_handle
                                .emit("arbiter://telemetry", engine_menu.latest_snapshot());
                        }
                    }
                    "mode_focus" => {
                        if engine_menu.set_intent_mode("focus".to_string()).is_ok()
                            && engine_menu.is_ui_active()
                        {
                            let _ = app_handle
                                .emit("arbiter://telemetry", engine_menu.latest_snapshot());
                        }
                    }
                    "mode_throughput" => {
                        if engine_menu
                            .set_intent_mode("throughput".to_string())
                            .is_ok()
                            && engine_menu.is_ui_active()
                        {
                            let _ = app_handle
                                .emit("arbiter://telemetry", engine_menu.latest_snapshot());
                        }
                    }
                    "mode_quiet" => {
                        if engine_menu.set_intent_mode("quiet".to_string()).is_ok()
                            && engine_menu.is_ui_active()
                        {
                            let _ = app_handle
                                .emit("arbiter://telemetry", engine_menu.latest_snapshot());
                        }
                    }
                    "quit" => {
                        engine_menu.request_explicit_quit();
                        engine_menu.shutdown();
                        app_handle.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(move |tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle(), &engine_tray_click);
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            tray_builder.build(app)?;

            // Start the background adaptive governor & telemetry loop
            engine_setup.start_background_loop(app.handle().clone());

            Ok(())
        })
        .on_window_event(move |window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    // Destroy WebView2 completely on tray minimize so 0% GPU & ~15 MiB RAM remain in tray.
                    api.prevent_close();
                    engine_win.set_ui_active(false);
                    let _ = window.emit("arbiter://render-active", false);
                    let _ = window.destroy();
                }
                WindowEvent::Resized(_) => {
                    let minimized = window.is_minimized().unwrap_or(false);
                    let should_be_active = !minimized;
                    if engine_win.is_ui_active() != should_be_active {
                        engine_win.set_ui_active(should_be_active);
                        let _ = window.emit("arbiter://render-active", should_be_active);
                    }
                }
                WindowEvent::Focused(true) => {
                    if !window.is_minimized().unwrap_or(false) && !engine_win.is_ui_active() {
                        engine_win.set_ui_active(true);
                        let _ = window.emit("arbiter://render-active", true);
                    }
                }
                WindowEvent::Destroyed => {
                    engine_win.set_ui_active(false);
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_tcp_stack,
            commands::set_congestion_provider,
            commands::set_tcp_option,
            commands::set_network_throttling,
            commands::flush_dns_cache,
            commands::get_topology,
            commands::get_telemetry_snapshot,
            commands::get_privilege_status,
            commands::get_windows_theme,
            commands::get_power_plans,
            commands::get_config,
            commands::update_config,
            commands::set_intent_mode,
            commands::apply_process_action,
            commands::upsert_rule,
            commands::delete_rule,
            commands::export_config_json,
            commands::import_config_json,
            commands::set_power_overlay,
            commands::set_power_scheme,
            commands::set_epp_value,
            commands::set_keep_awake,
            commands::run_memory_reclaim,
            commands::get_ledger,
            commands::undo_ledger_entry,
            commands::clear_ledger,
            commands::request_elevation,
            commands::set_autostart,
            commands::get_autostart,
            commands::get_elevated_autostart,
            commands::set_elevated_autostart,
            commands::get_storage_health,
            commands::optimize_volume,
            commands::ensure_trim_enabled,
            commands::set_disable_last_access,
            commands::set_volume_8dot3,
            commands::clean_safe_caches,
            commands::benchmark_dns,
            commands::set_dns_doh,
            commands::get_nic_advanced,
            commands::set_nic_eee,
            commands::set_nic_interrupt_moderation,
            commands::set_nic_property,
            commands::get_qos_policies,
            commands::add_qos_policy,
            commands::remove_qos_policy,
            commands::reset_tcp_defaults,
            commands::get_graphics_state,
            commands::set_app_gpu_preference,
            commands::get_startup_items,
            commands::set_startup_item_enabled,
            commands::preview_calibration,
            commands::apply_calibration,
            commands::restore_windows_defaults,
            commands::set_surface_material,
            commands::quit_app,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Quasar");

    app.run(move |_app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            if !engine_run.is_explicit_quit() {
                api.prevent_exit();
            }
        }
    });
}
