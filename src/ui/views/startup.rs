//! Startup Apps & Per-App GPU Governor View (1:1 port of StartupView.tsx).

use egui::{Align, Layout, RichText, Ui};

use crate::app::{QuasarApp, StartupFilter, ToastKind, ViewId};
use crate::ui::theme::{QuasarTheme, Tone};
use crate::ui::widgets::{
    badge, btn_ghost, btn_primary_sm, btn_sm, card_header, chip, empty_state, glass_card,
    glass_well, help_tip, legend_popover_button, notice, page_header, segmented, toggle_switch,
};

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    if !app.startup_ui.loaded_once {
        app.startup_ui.loaded_once = true;
        app.refresh_startup();
    }

    let items = app.startup_items.clone();
    let total = items.len();
    let enabled_cnt = items.iter().filter(|i| i.enabled).count();
    let high_cnt = items.iter().filter(|i| i.impact.eq_ignore_ascii_case("high")).count();
    let refreshing = app.is_busy("startup_refresh");

    let mut guide_open = app.active_view_legend == Some(ViewId::Startup);
    let mut guide_opened = false;
    page_header(
        ui,
        theme,
        "Pro Mode · Boot & Graphics Routing",
        "Startup Apps & Per-App GPU Governor",
        "Non-destructive Windows StartupApproved management for HKCU/HKLM Run entries, plus DirectX iGPU/dGPU routing.",
        |ui| {
            let items = [
                (theme.ok, "StartupApproved", "The official Windows switch for boot apps. Toggling off disables auto-launch cleanly without deleting the entry."),
                (theme.accent, "HAGS (GPU Scheduling)", "Hardware-Accelerated GPU Scheduling lets your graphics card manage its own VRAM queue, lowering CPU overhead & latency."),
                (theme.info, "MPO (Multi-Plane Overlay)", "A Windows display compositor feature that renders videos/overlays on separate hardware planes. Occasionally causes flicker on some drivers."),
                (theme.warn, "VBS-HVCI (Memory Integrity)", "A virtualization security shield that protects the Windows kernel from tampering. Very safe, with a tiny overhead in some games."),
                (theme.violet, "DirectX iGPU vs. dGPU", "iGPU = power-saving integrated graphics (great for browsers/chat). dGPU = high-performance dedicated card (games, 3D, video)."),
            ];
            guide_opened = legend_popover_button(ui, theme, &mut guide_open, "startup_guide", "Startup & GPU Guide", &items);
            if ui
                .add_enabled_ui(!refreshing, |ui| {
                    btn_sm(ui, theme, if refreshing { "Refreshing..." } else { "Refresh" })
                })
                .inner
                .clicked()
            {
                app.refresh_startup();
            }
            if high_cnt > 0 {
                badge(ui, theme, &format!("{high_cnt} High Impact"), Tone::Warn, false);
            }
            badge(ui, theme, &format!("{enabled_cnt} active at boot"), Tone::Neutral, false);
        },
    );
    if guide_opened {
        app.palette_open = false;
        app.quick_tune_open = false;
        app.legend_open = false;
        app.active_view_legend = Some(ViewId::Startup);
    } else if !guide_open && app.active_view_legend == Some(ViewId::Startup) {
        app.active_view_legend = None;
    }

    // 1) Startup Apps Governor
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            "Startup Apps Governor",
            Some("Toggle entries safely via Windows StartupApproved registry keys — entries are never deleted."),
            |ui| {
                if chip(ui, theme, "High Impact", app.startup_ui.filter == StartupFilter::High).clicked() {
                    app.startup_ui.filter = StartupFilter::High;
                }
                if chip(ui, theme, &format!("Enabled ({enabled_cnt})"), app.startup_ui.filter == StartupFilter::Enabled).clicked() {
                    app.startup_ui.filter = StartupFilter::Enabled;
                }
                if chip(ui, theme, &format!("All ({total})"), app.startup_ui.filter == StartupFilter::All).clicked() {
                    app.startup_ui.filter = StartupFilter::All;
                }
                ui.add(
                    egui::TextEdit::singleline(&mut app.startup_ui.search)
                        .hint_text("Search startup apps...")
                        .desired_width(190.0),
                );
                if !app.startup_ui.search.is_empty() && btn_ghost(ui, theme, "✕").clicked() {
                    app.startup_ui.search.clear();
                }
            },
        );

        let q = app.startup_ui.search.trim().to_lowercase();
        let filtered: Vec<_> = items
            .into_iter()
            .filter(|i| {
                match app.startup_ui.filter {
                    StartupFilter::Enabled if !i.enabled => return false,
                    StartupFilter::High if !i.impact.eq_ignore_ascii_case("high") => return false,
                    _ => {}
                }
                q.is_empty()
                    || i.name.to_lowercase().contains(&q)
                    || i.command.to_lowercase().contains(&q)
            })
            .collect();

        if filtered.is_empty() {
            empty_state(
                ui,
                theme,
                "No matching startup entries",
                "Try clearing the search query or switching filter chips.",
                |_| {},
            );
        } else {
            let mut toggle_req: Option<(String, bool)> = None;
            for item in &filtered {
                glass_well(ui, theme, 9, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                if item.is_protected {
                                    crate::ui::icons::icon(ui, crate::ui::icons::Icon::Shield, 12.0, theme.warn);
                                }
                                ui.label(RichText::new(&item.name).size(12.5).strong().color(theme.fg));
                                badge(ui, theme, &item.location, Tone::Neutral, false);
                                let imp_tone = match item.impact.to_lowercase().as_str() {
                                    "high" => Tone::Danger,
                                    "medium" => Tone::Warn,
                                    _ => Tone::Ok,
                                };
                                badge(ui, theme, &format!("{} Impact", item.impact), imp_tone, false);
                                if item.is_protected {
                                    badge(ui, theme, "Protected OS", Tone::Warn, false);
                                }
                            });
                            let cmd_short: String = item.command.chars().take(110).collect();
                            ui.label(RichText::new(cmd_short).size(10.5).monospace().color(theme.fg_subtle));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let bk = format!("st-{}", item.id);
                            let mut en = item.enabled;
                            if toggle_switch(ui, theme, &mut en, !item.is_protected && !app.is_busy(&bk)) {
                                toggle_req = Some((item.id.clone(), en));
                            }
                            ui.label(
                                RichText::new(if item.enabled { "Enabled" } else { "Disabled" })
                                    .size(11.0)
                                    .color(if item.enabled { theme.ok } else { theme.fg_subtle }),
                            );
                        });
                    });
                });
                ui.add_space(5.0);
            }
            if let Some((id, en)) = toggle_req {
                app.set_startup_item_enabled(&id, en);
            }
        }
    });

    ui.add_space(14.0);

    // 2) Per-App GPU Routing & System Graphics
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            "Per-App GPU Routing & System Graphics",
            Some("Inspect Windows 11 graphics subsystem flags and assign DirectX iGPU/dGPU routing per executable."),
            |_| {},
        );

        let gfx = app.graphics_state.clone();
        ui.columns(3, |cols| {
            let flags = [
                (
                    "Hardware-Accelerated GPU Scheduling (HAGS)",
                    gfx.as_ref().and_then(|g| g.hags_enabled),
                    "Lets your GPU schedule its own memory queue instead of waiting on the CPU. Often lowers latency and enables DLSS Frame Gen.",
                ),
                (
                    "Core Isolation / Memory Integrity (VBS-HVCI)",
                    gfx.as_ref().and_then(|g| g.vbs_hvci_enabled),
                    "Security feature that guards the Windows kernel against malicious drivers. Recommended for safety; may add minor CPU overhead.",
                ),
                (
                    "Windows 11 Game Mode",
                    gfx.as_ref().and_then(|g| g.game_mode_enabled),
                    "Suppresses background Windows Update restarts and prioritizes active game threads while playing.",
                ),
            ];
            for (i, (lbl, val, tip)) in flags.into_iter().enumerate() {
                glass_well(&mut cols[i], theme, 10, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(lbl).size(11.5).strong().color(theme.fg));
                        help_tip(ui, theme, tip);
                    });
                    ui.add_space(4.0);
                    match val {
                        Some(true) => badge(ui, theme, "Enabled", Tone::Ok, true),
                        Some(false) => badge(ui, theme, "Disabled", Tone::Neutral, false),
                        None => badge(ui, theme, "Unknown", Tone::Warn, false),
                    }
                });
            }
        });

        ui.add_space(10.0);
        notice(
            ui,
            theme,
            Tone::Info,
            "Hybrid Laptop & Dual-GPU Efficiency",
            "Pin background browsers/chat apps to Power Saving (iGPU) and assign creative/3D/game binaries to High Performance (dGPU).",
            |_| {},
        );
        ui.add_space(10.0);

        // Add Override Form
        glass_well(ui, theme, 10, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.startup_ui.new_gpu_exe)
                        .hint_text(r"Executable path or name (e.g. C:\Program Files\Blender\blender.exe)")
                        .desired_width(360.0),
                );
                if let Some(p) = segmented(
                    ui,
                    theme,
                    app.startup_ui.new_gpu_pref,
                    &[(1u8, "iGPU Save"), (2u8, "dGPU High")],
                    true,
                ) {
                    app.startup_ui.new_gpu_pref = p;
                }
                if btn_primary_sm(ui, theme, "+ Assign").clicked() {
                    let exe = app.startup_ui.new_gpu_exe.trim().to_string();
                    if exe.is_empty() {
                        app.push_toast(
                            ToastKind::Info,
                            "Enter an executable path or filename",
                            None,
                        );
                    } else {
                        let pref = app.startup_ui.new_gpu_pref;
                        app.startup_ui.new_gpu_exe.clear();
                        app.set_app_gpu_preference(&exe, pref);
                    }
                }
            });
        });

        ui.add_space(10.0);
        let prefs = gfx.map(|g| g.app_preferences).unwrap_or_default();
        if prefs.is_empty() {
            empty_state(
                ui,
                theme,
                "No Per-App GPU Overrides Configured",
                "Assign an executable above or inside the Kernel Process Inspector.",
                |_| {},
            );
        } else {
            let mut update_pref: Option<(String, u8)> = None;
            for p in &prefs {
                let fname = p.exe_path.rsplit(['\\', '/']).next().unwrap_or(&p.exe_path);
                glass_well(ui, theme, 9, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(fname).size(12.5).strong().color(theme.fg));
                            ui.label(RichText::new(&p.exe_path).size(10.5).monospace().color(theme.fg_subtle));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if btn_ghost(ui, theme, "Remove").clicked() {
                                update_pref = Some((p.exe_path.clone(), 0));
                            }
                            if let Some(next) = segmented(
                                ui,
                                theme,
                                p.preference,
                                &[(0u8, "System"), (1u8, "iGPU"), (2u8, "dGPU")],
                                true,
                            ) {
                                update_pref = Some((p.exe_path.clone(), next));
                            }
                        });
                    });
                });
                ui.add_space(4.0);
            }
            if let Some((exe, pref)) = update_pref {
                app.set_app_gpu_preference(&exe, pref);
            }
        }
    });
}
