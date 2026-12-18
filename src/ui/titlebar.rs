//! Custom frameless Dark Obsidian Liquid Glass TitleBar (44px) + Appearance Popover + Close-to-Tray Dialog.

use egui::{
    Align, Area, Color32, CornerRadius, Frame, Layout, Margin, Order, Pos2, RichText, Sense,
    Stroke, Ui, Vec2, ViewportCommand,
};

use crate::app::{QuasarApp, UpdateStatus, ViewId};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::theme::{load_tone, parse_hex_rgb, QuasarTheme, SurfaceMaterial, Tone, ACCENT_PRESETS};
use crate::ui::widgets::{btn_danger, btn_ghost, btn_glass_pill, btn_primary_sm, eyebrow, popover_card, quasar_logo};

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    let ctx = ui.ctx().clone();
    let bar_h = 44.0;
    let (bar_rect, bar_resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), bar_h),
        Sense::click_and_drag(),
    );

    // Chrome bar backdrop + bottom hairline
    ui.painter().rect_filled(bar_rect, 0.0, theme.chrome);
    ui.painter().line_segment(
        [
            Pos2::new(bar_rect.left(), bar_rect.bottom()),
            Pos2::new(bar_rect.right(), bar_rect.bottom()),
        ],
        Stroke::new(1.0, theme.border),
    );

    // Drag window from empty chrome area & double-click to maximize/restore
    if bar_resp.drag_started_by(egui::PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if bar_resp.double_clicked() {
        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
    }

    let mut palette_anchor = Pos2::new(bar_rect.right() - 280.0, bar_rect.bottom() + 6.0);
    let mut palette_trigger_rect = egui::Rect::NOTHING;

    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar_rect.shrink2(Vec2::new(10.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );

    // Left: Brand + Vitality Pulse Pill + DPC Alert Pill
    child.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;

        let brand = ui.horizontal(|ui| {
            quasar_logo(ui, 22.0);
            ui.label(RichText::new("Quasar").size(13.5).strong().color(theme.fg));
        });
        if brand.response.interact(Sense::click()).clicked() {
            app.navigate(ViewId::Deck);
        }

        // System Vitality Pulse Pill
        let vit = app.snap.vitality_score;
        let vit_col = if vit >= 75 {
            theme.ok
        } else if vit >= 45 {
            theme.warn
        } else {
            theme.danger
        };
        let cpu_pct = app.snap.total_cpu_pct;
        let cpu_tone = load_tone(cpu_pct, 65.0, 85.0);
        let cpu_col = match cpu_tone {
            Tone::Danger => theme.danger,
            Tone::Warn => theme.warn,
            _ => theme.fg_subtle,
        };
        let vit_frame = Frame::NONE
            .fill(theme.surface_2)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(CornerRadius::same(20))
            .inner_margin(Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (dr, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                    ui.painter().circle_filled(dr.center(), 3.5, vit_col);
                    ui.label(RichText::new("Vitality").size(11.5).color(theme.fg_muted));
                    ui.label(
                        RichText::new(format!("{vit}"))
                            .size(11.5)
                            .monospace()
                            .strong()
                            .color(vit_col),
                    );
                    ui.label(RichText::new("|").size(10.5).color(theme.border));
                    ui.label(
                        RichText::new(format!("CPU {cpu_pct:.0}%"))
                            .size(11.0)
                            .monospace()
                            .color(cpu_col),
                    );
                    ui.label(
                        RichText::new(format!("RAM {}%", app.snap.memory.load_pct))
                            .size(11.0)
                            .monospace()
                            .color(theme.fg_subtle),
                    );
                    if let Some(gpu_u) = app.snap.gpu.util_pct {
                        ui.label(
                            RichText::new(format!("GPU {gpu_u:.0}%"))
                                .size(11.0)
                                .monospace()
                                .color(theme.fg_subtle),
                        );
                    }
                });
            });
        if vit_frame
            .response
            .interact(Sense::click())
            .on_hover_text("Click to toggle between Command Deck and CPU Micro-Die")
            .clicked()
        {
            let next = if app.active_view == ViewId::Deck {
                ViewId::Lab
            } else {
                ViewId::Deck
            };
            app.navigate(next);
        }

        if app.snap.dpc_alert {
            let dpc_lbl = format!("DPC {:.1}%", app.snap.total_dpc_pct);
            if btn_glass_pill(ui, theme, Some(Icon::Alert), &dpc_lbl, Tone::Warn).clicked() {
                app.navigate(ViewId::Lab);
            }
        }

        // Subtle live Update Pill (shown only when an update is available or installing)
        match app.update_status.clone() {
            UpdateStatus::Applying(ver) => {
                let _ = btn_glass_pill(
                    ui,
                    theme,
                    Some(Icon::Sparkle),
                    &format!("Updating v{ver}..."),
                    Tone::Accent,
                );
            }
            UpdateStatus::Available(info) => {
                let lbl = format!("Update v{}", info.version);
                if btn_glass_pill(ui, theme, Some(Icon::Sparkle), &lbl, Tone::Accent)
                    .on_hover_text("Click to download, verify SHA-256, and update Quasar now")
                    .clicked()
                {
                    app.apply_available_update(info);
                }
            }
            _ => {}
        }
    });

    // Right side: Caption Buttons, Privilege Pill, Standard|Pro Switch, Appearance Trigger
    child.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;

        // Close button
        let close_r = caption_btn(ui, theme, Icon::Close, true);
        if close_r
            .on_hover_text("Minimize to System Tray (or Quit Quasar)")
            .clicked()
        {
            if app.always_minimize_to_tray {
                app.minimize_to_tray();
            } else {
                app.close_prompt_open = true;
            }
        }

        // Maximize / Restore
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if caption_btn(ui, theme, if is_max { Icon::Restore } else { Icon::Maximize }, false).clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
        }

        // Minimize
        if caption_btn(ui, theme, Icon::Minimize, false).clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }

        ui.add_space(6.0);

        // Privilege Pill (Admin / Standard) with crisp vector Shield
        let elevated = app.privilege.is_elevated;
        let priv_r = btn_glass_pill(
            ui,
            theme,
            Some(Icon::Shield),
            if elevated { "Admin" } else { "Standard" },
            if elevated { Tone::Ok } else { Tone::Warn },
        );
        if priv_r
            .on_hover_text(if elevated {
                "Running with Administrator kernel privileges"
            } else {
                "Standard user token — click to elevate (UAC)"
            })
            .clicked()
        {
            if elevated {
                app.set_pro_mode(true);
                app.navigate(ViewId::Settings);
            } else {
                app.request_elevation();
            }
        }

        ui.add_space(4.0);

        // Standard | Pro Mode Switch
        let pro = app.config.pro_mode;
        Frame::NONE
            .fill(theme.surface_2)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(CornerRadius::same(20))
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let pro_btn = ui.add(
                        egui::Button::new(
                            RichText::new("Pro")
                                .size(11.5)
                                .strong()
                                .color(if pro { theme.accent_fg } else { theme.fg_muted }),
                        )
                        .fill(if pro { theme.accent } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(16))
                        .min_size(Vec2::new(48.0, 22.0)),
                    );
                    if pro_btn.clicked() && !pro {
                        app.set_pro_mode(true);
                    }
                    let std_btn = ui.add(
                        egui::Button::new(
                            RichText::new("Standard")
                                .size(11.5)
                                .strong()
                                .color(if !pro { theme.accent_fg } else { theme.fg_muted }),
                        )
                        .fill(if !pro { theme.accent } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(16))
                        .min_size(Vec2::new(66.0, 22.0)),
                    );
                    if std_btn.clicked() && pro {
                        app.set_pro_mode(false);
                    }
                });
            });

        ui.add_space(4.0);

        // Appearance Palette Popover Trigger (accent dot + half-moon vector contrast icon)
        let (pal_rect, pal_btn) = ui.allocate_exact_size(Vec2::new(46.0, 26.0), Sense::click());
        if ui.is_rect_visible(pal_rect) {
            let fill = if pal_btn.hovered() { theme.surface_2_hover } else { theme.surface_2 };
            let border = if app.palette_open { theme.accent } else { theme.border };
            ui.painter().rect(
                pal_rect,
                CornerRadius::same(20),
                fill,
                Stroke::new(1.0, border),
                egui::StrokeKind::Inside,
            );
            ui.painter().circle_filled(
                Pos2::new(pal_rect.left() + 14.0, pal_rect.center().y),
                4.8,
                theme.accent,
            );
            let ic_rect = egui::Rect::from_center_size(
                Pos2::new(pal_rect.right() - 14.0, pal_rect.center().y),
                Vec2::splat(13.0),
            );
            paint_icon(ui.painter(), ic_rect, Icon::Contrast, theme.fg_muted);
        }
        palette_trigger_rect = pal_rect;
        palette_anchor = Pos2::new(
            (pal_rect.right() - 296.0).clamp(8.0, (ctx.content_rect().right() - 304.0).max(8.0)),
            pal_rect.bottom() + 6.0,
        );
        if pal_btn
            .on_hover_text("Accent palette, glass material & theme")
            .clicked()
        {
            app.palette_open = !app.palette_open;
            if app.palette_open {
                app.quick_tune_open = false;
                app.legend_open = false;
                app.active_view_legend = None;
            }
        }
    });

    // Floating Appearance Popover
    if app.palette_open {
        let pop_resp = Area::new(egui::Id::unique("appearance_popover"))
            .order(Order::Foreground)
            .fixed_pos(palette_anchor)
            .show(&ctx, |ui| {
                popover_card(ui, theme, 14, |ui| {
                    ui.set_width(268.0);
                    eyebrow(ui, theme, "Accent Color");
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let is_dark = app.is_dark();
                        let cur_preset = app.config.accent_preset.clone();
                        for p in ACCENT_PRESETS {
                            let rgb = parse_hex_rgb(if is_dark { p.dark_hex } else { p.light_hex });
                            let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                            let active = cur_preset == p.id;
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                            ui.painter().circle_filled(r.center(), 13.0, col);
                            if active {
                                ui.painter()
                                    .circle_stroke(r.center(), 14.0, Stroke::new(2.0, theme.fg));
                                ui.painter().text(
                                    r.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "✓",
                                    egui::FontId::proportional(13.0),
                                    Color32::WHITE,
                                );
                            }
                            if resp.on_hover_text(p.label).clicked() {
                                let mut next = app.config.clone();
                                next.accent_preset = p.id.to_string();
                                app.update_config(next);
                            }
                        }
                    });

                    ui.add_space(10.0);
                    eyebrow(ui, theme, "Surface Material");
                    ui.add_space(4.0);
                    let cur = app.material();
                    let rows = [
                        [
                            (SurfaceMaterial::IosGlass, "iOS Glass", "Refraction"),
                            (SurfaceMaterial::LiquidGlass, "Obsidian", "Liquid Glass"),
                        ],
                        [
                            (SurfaceMaterial::Mica, "Mica", "Win11"),
                            (SurfaceMaterial::Solid, "Solid", "Contrast"),
                        ],
                    ];
                    for row in rows {
                        ui.columns(2, |cols| {
                            for (i, (m, lbl, hint)) in row.into_iter().enumerate() {
                                let active = cur == m;
                                let r = cols[i].add_sized(
                                    Vec2::new(cols[i].available_width(), 42.0),
                                    egui::Button::new(
                                        RichText::new(format!("{lbl}\n{hint}"))
                                            .size(10.5)
                                            .color(if active { theme.accent_text } else { theme.fg_muted }),
                                    )
                                    .fill(if active { theme.accent_soft } else { theme.surface_2 })
                                    .stroke(Stroke::new(
                                        1.0,
                                        if active { theme.accent } else { theme.border },
                                    ))
                                    .corner_radius(CornerRadius::same(10)),
                                );
                                if r.clicked() {
                                    app.set_surface_material(m.as_str());
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }

                    ui.add_space(10.0);
                    eyebrow(ui, theme, "Theme Mode");
                    ui.add_space(4.0);
                    ui.columns(3, |cols| {
                        let pref = app.config.theme_preference.clone();
                        for (i, (id, lbl)) in
                            [("system", "Auto"), ("dark", "Dark"), ("light", "Light")]
                                .into_iter()
                                .enumerate()
                        {
                            let active = pref == id;
                            let r = cols[i].add_sized(
                                Vec2::new(cols[i].available_width(), 28.0),
                                egui::Button::new(
                                    RichText::new(lbl)
                                        .size(11.5)
                                        .color(if active { theme.accent_text } else { theme.fg_muted }),
                                )
                                .fill(if active { theme.accent_soft } else { theme.surface_2 })
                                .stroke(Stroke::new(
                                    1.0,
                                    if active { theme.accent } else { theme.border },
                                ))
                                .corner_radius(CornerRadius::same(8)),
                            );
                            if r.clicked() {
                                let mut next = app.config.clone();
                                next.theme_preference = id.to_string();
                                app.update_config(next);
                            }
                        }
                    });

                    ui.add_space(6.0);
                    if btn_ghost(ui, theme, "Close").clicked() {
                        app.palette_open = false;
                    }
                });
            });
        let dismiss = ctx.input(|i| {
            i.key_pressed(egui::Key::Escape)
                || (i.pointer.primary_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !pop_resp.response.rect.contains(p) && !palette_trigger_rect.contains(p)
                    }))
        });
        if dismiss {
            app.palette_open = false;
        }
    }

    // Close-to-Tray Confirmation Modal
    if app.close_prompt_open {
        let screen = ctx.content_rect();
        Area::new(egui::Id::unique("close_tray_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(&ctx, |ui| {
                let (_, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 165));
                if bg_resp.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    app.close_prompt_open = false;
                }
            });

        Area::new(egui::Id::unique("close_tray_dialog"))
            .order(Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&ctx, |ui| {
                popover_card(ui, theme, 18, |ui| {
                    ui.set_width(400.0);
                    eyebrow(ui, theme, "Background Governance");
                    ui.label(
                        RichText::new("Quasar keeps running in the background")
                            .size(15.0)
                            .strong()
                            .color(theme.fg),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Closing this window minimizes Quasar to the Windows System Tray (0% GPU) so ProBalance, SmartTrim, and Energy governance stay active. Right-click the tray icon anytime to reopen or Quit completely.")
                            .size(12.0)
                            .color(theme.fg_muted),
                    );
                    ui.add_space(10.0);
                    ui.checkbox(&mut app.remember_tray, "Always minimize to tray (don't ask again)");
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if btn_primary_sm(ui, theme, "Minimize to Tray").clicked() {
                                if app.remember_tray {
                                    app.always_minimize_to_tray = true;
                                }
                                app.close_prompt_open = false;
                                app.minimize_to_tray();
                            }
                            if btn_danger(ui, theme, "Quit Completely").clicked() {
                                app.close_prompt_open = false;
                                app.quit_completely();
                            }
                            if btn_ghost(ui, theme, "Cancel").clicked() {
                                app.close_prompt_open = false;
                            }
                        });
                    });
                });
            });
    }
}

fn caption_btn(ui: &mut Ui, theme: &QuasarTheme, ic: Icon, is_close: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(36.0, 32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if resp.hovered() {
            if is_close {
                Color32::from_rgb(196, 43, 28)
            } else {
                theme.surface_2_hover
            }
        } else {
            Color32::TRANSPARENT
        };
        let fg = if resp.hovered() && is_close {
            Color32::WHITE
        } else if resp.hovered() {
            theme.fg
        } else {
            theme.fg_muted
        };
        ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
        let ic_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(12.0));
        paint_icon(ui.painter(), ic_rect, ic, fg);
    }
    resp
}
