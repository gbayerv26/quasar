//! Dual-mode Application Shell:
//! - Standard Mode: Full-viewport Command Deck / CPU Micro-Die + Floating Lucent Bottom Dock + Quick Tune Popover
//! - Pro Mode: 232px Left Navigation Rail (10 views + Quasar Overhead meter) + Scroll Viewport
//! - Floating Toast stack.

use egui::{
    Align, Area, Color32, CornerRadius, Frame, Layout, Margin, Order, Pos2, RichText, ScrollArea,
    Stroke, Ui, Vec2,
};

use crate::app::{QuasarApp, ToastKind, ViewId};
use crate::ui::format::intent_label;
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::theme::{with_alpha, QuasarTheme, Tone, R_CONTROL, R_PILL};
use crate::ui::widgets::{
    badge, btn_ghost, btn_glass_pill, eyebrow, glass_well, hud_card, icon_pill_btn, kbd_tag, meter,
    popover_card, toggle_switch,
};

struct NavItem {
    id: ViewId,
    label: &'static str,
    icon: Icon,
    group: &'static str,
}

const NAV_ITEMS: &[NavItem] = &[
    NavItem { id: ViewId::Deck, label: "Command Deck", icon: Icon::Grid, group: "Overview" },
    NavItem { id: ViewId::Lab, label: "CPU Micro-Die", icon: Icon::Cpu, group: "Overview" },
    NavItem { id: ViewId::Processes, label: "Processes", icon: Icon::Processes, group: "Subsystems" },
    NavItem { id: ViewId::Interrupts, label: "Interrupts & PCIe", icon: Icon::Pulse, group: "Subsystems" },
    NavItem { id: ViewId::Memory, label: "Memory", icon: Icon::Memory, group: "Subsystems" },
    NavItem { id: ViewId::Storage, label: "Storage & SSD", icon: Icon::Storage, group: "Subsystems" },
    NavItem { id: ViewId::Network, label: "Network & QoS", icon: Icon::Network, group: "Subsystems" },
    NavItem { id: ViewId::Energy, label: "Energy", icon: Icon::Energy, group: "Subsystems" },
    NavItem { id: ViewId::Startup, label: "Startup & GPU", icon: Icon::Startup, group: "Subsystems" },
    NavItem { id: ViewId::Rules, label: "Rules & Ledger", icon: Icon::Rules, group: "Control" },
    NavItem { id: ViewId::Settings, label: "Settings", icon: Icon::Settings, group: "Control" },
];

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    let ctx = ui.ctx().clone();

    // 1) Frameless TitleBar
    crate::ui::titlebar::show(app, ui, theme);

    // 2) Main body below titlebar
    let body_rect = ui.available_rect_before_wrap();
    let pro_mode = app.config.pro_mode;

    if pro_mode {
        let rail_w = 228.0;
        let rail_rect = egui::Rect::from_min_size(body_rect.min, Vec2::new(rail_w, body_rect.height()));
        let main_rect = egui::Rect::from_min_max(
            Pos2::new(body_rect.left() + rail_w, body_rect.top()),
            body_rect.max,
        );

        // Left Pro Navigation Rail
        ui.painter().rect_filled(rail_rect, 0.0, theme.chrome);
        ui.painter().line_segment(
            [
                Pos2::new(rail_rect.right(), rail_rect.top()),
                Pos2::new(rail_rect.right(), rail_rect.bottom()),
            ],
            Stroke::new(1.0, theme.border),
        );

        let mut rail_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rail_rect.shrink2(Vec2::new(10.0, 12.0)))
                .layout(Layout::top_down(Align::Min)),
        );
        show_pro_rail(app, &mut rail_ui, theme);

        // Main Scrollable Viewport
        let mut main_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(main_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        ScrollArea::vertical()
            .id_salt(("main_scroll", app.active_view as u8))
            .auto_shrink([false, false])
            .show(&mut main_ui, |ui| {
                Frame::NONE
                    .inner_margin(Margin::symmetric(22, 16))
                    .show(ui, |ui| {
                        render_active_view(app, ui, theme);
                    });
            });
    } else {
        // Standard Mode: Full-viewport stage (no extra outer scroll on Command Deck)
        let mut main_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(body_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        if app.active_view == ViewId::Deck {
            Frame::NONE
                .inner_margin(Margin {
                    left: 16,
                    right: 16,
                    top: 10,
                    bottom: 74,
                })
                .show(&mut main_ui, |ui| {
                    render_active_view(app, ui, theme);
                });
        } else {
            let lab_rect = egui::Rect::from_min_max(
                body_rect.min,
                Pos2::new(body_rect.max.x, (body_rect.max.y - 68.0).max(body_rect.min.y + 120.0)),
            );
            let mut lab_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(lab_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            ScrollArea::vertical()
                .id_salt("std_lab_scroll")
                .auto_shrink([false, false])
                .show(&mut lab_ui, |ui| {
                    Frame::NONE
                        .inner_margin(Margin {
                            left: 22,
                            right: 22,
                            top: 14,
                            bottom: 18,
                        })
                        .show(ui, |ui| {
                            ui.set_width((lab_rect.width() - 56.0).max(320.0));
                            render_active_view(app, ui, theme);
                        });
                });
        }

        // Floating Lucent Bottom Dock + Quick Tune Popover
        show_lucent_dock(app, &ctx, theme);
    }

    // Floating Toast Notifications
    show_toasts(app, &ctx, theme);
}

fn show_pro_rail(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    let nav_max_h = (ui.available_height() - 124.0).max(120.0);
    ScrollArea::vertical()
        .id_salt("pro_rail_nav_scroll")
        .max_height(nav_max_h)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let groups = ["Overview", "Subsystems", "Control"];
            for group in groups {
                eyebrow(ui, theme, group);
                ui.add_space(4.0);
                for item in NAV_ITEMS.iter().filter(|n| n.group == group) {
                    let active = app.active_view == item.id;
                    let (rect, r) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 33.0),
                        egui::Sense::click(),
                    );
                    if ui.is_rect_visible(rect) {
                        let fill = if active {
                            theme.accent_soft_strong
                        } else if r.hovered() {
                            theme.surface_2
                        } else {
                            Color32::TRANSPARENT
                        };
                        let stroke = if active {
                            Stroke::new(1.0, with_alpha(theme.accent_rgb, 0.36))
                        } else {
                            Stroke::NONE
                        };
                        ui.painter().rect(
                            rect,
                            CornerRadius::same(R_CONTROL),
                            fill,
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                        // Crisp left accent indicator bar on active item
                        if active {
                            let bar = egui::Rect::from_min_size(
                                Pos2::new(rect.left() + 3.0, rect.top() + 8.0),
                                Vec2::new(2.5, rect.height() - 16.0),
                            );
                            ui.painter().rect_filled(bar, CornerRadius::same(R_PILL), theme.accent);
                        }
                        let fg = if active {
                            theme.accent_text
                        } else if r.hovered() {
                            theme.fg
                        } else {
                            theme.fg_muted
                        };
                        let ic_col = if active {
                            theme.accent_text
                        } else if r.hovered() {
                            theme.fg
                        } else {
                            theme.fg_subtle
                        };
                        let ic_rect = egui::Rect::from_center_size(
                            Pos2::new(rect.left() + 20.0, rect.center().y),
                            Vec2::splat(14.5),
                        );
                        paint_icon(ui.painter(), ic_rect, item.icon, ic_col);
                        let galley = ui.painter().layout_no_wrap(
                            item.label.to_string(),
                            egui::FontId::proportional(12.5),
                            fg,
                        );
                        ui.painter().galley(
                            Pos2::new(rect.left() + 34.0, rect.center().y - galley.size().y * 0.5),
                            galley,
                            fg,
                        );
                        // Amber reboot-pending indicator dot on Interrupts & PCIe nav item
                        if item.id == ViewId::Interrupts
                            && app
                                .latency_state
                                .as_ref()
                                .is_some_and(|s| !s.pending_reboot_ids.is_empty())
                        {
                            ui.painter().circle_filled(
                                Pos2::new(rect.right() - 12.0, rect.center().y),
                                3.8,
                                theme.warn,
                            );
                        }
                    }
                    if r.clicked() {
                        app.navigate(item.id);
                    }
                    ui.add_space(2.0);
                }
                ui.add_space(8.0);
            }
        });

    // Bottom Quasar Self-Efficiency Mini-Meter
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Toggle Mode").size(11.0).color(theme.fg_subtle));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                kbd_tag(ui, theme, "Ctrl+Shift+P");
            });
        });
        ui.add_space(6.0);
        glass_well(ui, theme, 10, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Quasar Overhead")
                        .size(11.0)
                        .strong()
                        .color(theme.fg_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(
                        ui,
                        theme,
                        intent_label(&app.config.intent_mode),
                        Tone::Ok,
                        false,
                    );
                });
            });
            ui.add_space(4.0);
            let scpu = app.snap.arbiter_cpu_pct;
            let sram = app.snap.arbiter_ram_mb;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{scpu:.2}% CPU"))
                        .size(11.5)
                        .monospace()
                        .strong()
                        .color(theme.fg),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{sram:.0} MB RAM"))
                            .size(11.5)
                            .monospace()
                            .color(theme.fg_muted),
                    );
                });
            });
            ui.add_space(4.0);
            meter(
                ui,
                theme,
                (scpu * 12.0).min(100.0),
                100.0,
                if scpu > 2.0 { Tone::Warn } else { Tone::Ok },
                4.0,
            );
        });
    });
}

fn show_lucent_dock(app: &mut QuasarApp, ctx: &egui::Context, theme: &QuasarTheme) {
    let mut qt_trigger_rect = egui::Rect::NOTHING;

    // Bottom Floating Lucent Capsule Dock (drawn first so trigger_rect is known for click-outside check)
    Area::new(egui::Id::unique("lucent_bottom_dock"))
        .order(Order::Foreground)
        .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -14.0))
        .show(ctx, |ui| {
            hud_card(ui, theme, R_PILL, Margin::symmetric(6, 5), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    if icon_pill_btn(ui, theme, Icon::Grid, "Command Deck", app.active_view == ViewId::Deck, false, 32.0, R_PILL).clicked() {
                        app.navigate(ViewId::Deck);
                    }
                    if icon_pill_btn(ui, theme, Icon::Cpu, "CPU Micro-Die", app.active_view == ViewId::Lab, false, 32.0, R_PILL).clicked() {
                        app.navigate(ViewId::Lab);
                    }
                    let qt_btn = icon_pill_btn(ui, theme, Icon::Sliders, "Quick Tune", app.quick_tune_open, false, 32.0, R_PILL);
                    qt_trigger_rect = qt_btn.rect;
                    if qt_btn.clicked() {
                        app.quick_tune_open = !app.quick_tune_open;
                        if app.quick_tune_open {
                            app.palette_open = false;
                            app.legend_open = false;
                            app.active_view_legend = None;
                        }
                    }

                    // Separator
                    let (sep_r, _) = ui.allocate_exact_size(Vec2::new(8.0, 22.0), egui::Sense::hover());
                    ui.painter().line_segment(
                        [
                            Pos2::new(sep_r.center().x, sep_r.top() + 3.0),
                            Pos2::new(sep_r.center().x, sep_r.bottom() - 3.0),
                        ],
                        Stroke::new(1.0, theme.border),
                    );

                    if icon_pill_btn(ui, theme, Icon::PanelLeft, "Enable Pro Mode", false, true, 32.0, R_PILL)
                        .on_hover_text("Open full 10-view Pro Engineering Workbench (Ctrl+Shift+P)")
                        .clicked()
                    {
                        app.quick_tune_open = false;
                        app.set_pro_mode(true);
                    }
                });
            });
        });

    // Floating Quick Tune Popover above Dock
    if app.quick_tune_open {
        let qt_resp = Area::new(egui::Id::unique("quick_tune_popover"))
            .order(Order::Foreground)
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -76.0))
            .show(ctx, |ui| {
                popover_card(ui, theme, 14, |ui| {
                    ui.set_width(350.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            eyebrow(ui, theme, "Quick Tune");
                            ui.label(
                                RichText::new("Governor Posture & Actions")
                                    .size(13.5)
                                    .strong()
                                    .color(theme.fg),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if btn_ghost(ui, theme, "×").clicked() {
                                app.quick_tune_open = false;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    // 2x2 Intent Mode Selector
                    let cur_intent = app.config.intent_mode.clone();
                    let modes = [
                        ("adaptive", "Adaptive Auto"),
                        ("focus", "Focus"),
                        ("throughput", "Throughput"),
                        ("quiet", "Quiet"),
                    ];
                    egui::Grid::new("qt_intents")
                        .num_columns(2)
                        .spacing(Vec2::splat(6.0))
                        .show(ui, |ui| {
                            for (idx, (id, lbl)) in modes.into_iter().enumerate() {
                                let active = cur_intent == id;
                                let r = ui.add_sized(
                                    Vec2::new(166.0, 32.0),
                                    egui::Button::new(
                                        RichText::new(lbl).size(12.0).strong().color(if active {
                                            theme.accent_text
                                        } else {
                                            theme.fg_muted
                                        }),
                                    )
                                    .fill(if active { theme.accent_soft } else { theme.surface_2 })
                                    .stroke(Stroke::new(
                                        1.0,
                                        if active { theme.accent } else { theme.border },
                                    ))
                                    .corner_radius(CornerRadius::same(R_CONTROL)),
                                );
                                if r.clicked() {
                                    app.set_intent_mode(id);
                                }
                                if idx % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });

                    ui.add_space(8.0);
                    ui.columns(2, |cols| {
                        let trim_busy = app.is_busy("qt_trim");
                        if cols[0]
                            .add_enabled_ui(!trim_busy, |ui| {
                                btn_glass_pill(
                                    ui,
                                    theme,
                                    Some(Icon::Sparkle),
                                    if trim_busy { "Relieving..." } else { "Relieve RAM" },
                                    Tone::Accent,
                                )
                            })
                            .inner
                            .clicked()
                        {
                            app.run_memory_reclaim("qt_trim", "smartTrimCold");
                        }
                        let ssd_busy = app.is_busy("qt_ssd");
                        if cols[1]
                            .add_enabled_ui(!ssd_busy, |ui| {
                                btn_glass_pill(
                                    ui,
                                    theme,
                                    Some(Icon::Storage),
                                    if ssd_busy { "Trimming..." } else { "Trim C: SSD" },
                                    Tone::Ok,
                                )
                            })
                            .inner
                            .clicked()
                        {
                            app.optimize_volume("qt_ssd", "C:");
                        }
                    });

                    ui.add_space(8.0);
                    glass_well(ui, theme, 10, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new("Keep Awake").size(12.0).strong().color(theme.fg));
                                ui.label(
                                    RichText::new("Prevent idle display sleep")
                                        .size(11.0)
                                        .color(theme.fg_muted),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let mut awake = app.snap.power.keep_awake_active;
                                if toggle_switch(ui, theme, &mut awake, !app.is_busy("keep_awake")) {
                                    app.set_keep_awake(awake);
                                }
                            });
                        });
                    });
                });
            });

        let dismiss = ctx.input(|i| {
            i.key_pressed(egui::Key::Escape)
                || (i.pointer.primary_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !qt_resp.response.rect.contains(p) && !qt_trigger_rect.contains(p)
                    }))
        });
        if dismiss {
            app.quick_tune_open = false;
        }
    }
}

fn show_toasts(app: &mut QuasarApp, ctx: &egui::Context, theme: &QuasarTheme) {
    if app.toasts.is_empty() {
        return;
    }
    let offset_y = if app.config.pro_mode { -18.0 } else { -76.0 };
    let mut dismiss_id: Option<u64> = None;

    Area::new(egui::Id::unique("quasar_toasts"))
        .order(Order::Tooltip)
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-18.0, offset_y))
        .show(ctx, |ui| {
            ui.set_width(336.0);
            for t in &app.toasts {
                let (ic, col) = match t.kind {
                    ToastKind::Success => (Icon::Check, theme.ok),
                    ToastKind::Error => (Icon::Close, theme.danger),
                    ToastKind::Info => (Icon::Info, theme.info),
                };
                popover_card(ui, theme, 12, |ui| {
                    ui.horizontal(|ui| {
                        crate::ui::icons::icon(ui, ic, 14.0, col);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&t.message).size(12.5).strong().color(theme.fg));
                            if let Some(ref d) = t.detail {
                                ui.label(RichText::new(d).size(11.5).color(theme.fg_muted));
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            if btn_ghost(ui, theme, "×").clicked() {
                                dismiss_id = Some(t.id);
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
        });

    if let Some(id) = dismiss_id {
        app.toasts.retain(|t| t.id != id);
    }
}

fn render_active_view(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    use crate::ui::views;
    match app.active_view {
        ViewId::Deck => views::command_deck::show(app, ui, theme),
        ViewId::Lab => views::hardware_lab::show(app, ui, theme),
        ViewId::Processes => views::processes::show(app, ui, theme),
        ViewId::Interrupts => views::interrupts::show(app, ui, theme),
        ViewId::Memory => views::memory::show(app, ui, theme),
        ViewId::Storage => views::storage::show(app, ui, theme),
        ViewId::Network => views::network::show(app, ui, theme),
        ViewId::Energy => views::energy::show(app, ui, theme),
        ViewId::Startup => views::startup::show(app, ui, theme),
        ViewId::Rules => views::rules_ledger::show(app, ui, theme),
        ViewId::Settings => views::settings::show(app, ui, theme),
    }
}
