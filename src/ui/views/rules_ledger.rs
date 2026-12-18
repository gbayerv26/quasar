//! Persistent Rules & Explainable Decision Ledger View (1:1 port of RulesLedgerView.tsx).

use egui::{Align, Area, Color32, Layout, Order, RichText, ScrollArea, Sense, Ui, Vec2};

use crate::app::{QuasarApp, ToastKind, ViewId};
use crate::sys::types::ProcessRule;
use crate::ui::format::{fmt_ago, fmt_time_hms, now_ms};
use crate::ui::theme::{QuasarTheme, Tone};
use crate::ui::widgets::{
    badge, btn_danger, btn_ghost, btn_primary_sm, btn_sm, card_header, chip, empty_state, eyebrow,
    glass_card, glass_well, help_tip, kbd_tag, legend_popover_button, page_header, toggle_switch,
};

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    let mut guide_open = app.active_view_legend == Some(ViewId::Rules);
    let mut guide_opened = false;
    page_header(
        ui,
        theme,
        "Pro Mode · Automation & Auditability",
        "Persistent Rules & Decision Ledger",
        "Define wildcard process rules that survive restarts and audit every Win32/NT kernel action with one-click Undo.",
        |ui| {
            let items = [
                (theme.accent, "Wildcards (* and ?)", "* matches any characters (e.g. rustc*.exe matches rustc.exe & rustc_old.exe). ? matches any single character."),
                (theme.warn, "Exclude ProBalance", "Keeps Quasar from ever lowering this app's CPU priority, even if it runs hot in the background."),
                (theme.info, "Exclude SmartTrim", "Prevents Quasar from trimming or demoting this app's memory (useful for audio DAWs or databases)."),
                (theme.ok, "Decision Ledger & Undo", "Every automatic or manual tweak is recorded with its plain-English reason and exact Windows API call. Click Undo to roll it back."),
                (theme.violet, "Rule Badges (Prio / EcoQoS / M1–M5)", "Saved settings auto-apply whenever matching apps launch — surviving Quasar and PC restarts."),
            ];
            guide_opened = legend_popover_button(ui, theme, &mut guide_open, "rules_guide", "Rules & Ledger Guide", &items);
            if btn_primary_sm(ui, theme, "+ New Rule").clicked() {
                app.rules_ui.draft = ProcessRule {
                    id: format!("rule-{}", now_ms()),
                    enabled: true,
                    ..Default::default()
                };
                app.rules_ui.modal_open = true;
            }
            if btn_sm(ui, theme, "Export JSON").clicked() {
                if let Ok(json) = app.engine.export_config_json() {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("quasar-config.json")
                        .add_filter("JSON", &["json"])
                        .save_file()
                    {
                        match std::fs::write(&path, json) {
                            Ok(()) => app.push_toast(
                                ToastKind::Success,
                                "Configuration exported to JSON",
                                Some(path.display().to_string()),
                            ),
                            Err(e) => app.push_toast(ToastKind::Error, "Export failed", Some(e.to_string())),
                        }
                    }
                }
            }
            if btn_sm(ui, theme, "Import JSON").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .pick_file()
                {
                    match std::fs::read_to_string(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|txt| app.engine.import_config_json(&txt))
                    {
                        Ok((cfg, _)) => {
                            app.config = cfg;
                            app.sync_theme_and_backdrop();
                            app.push_toast(ToastKind::Success, "Configuration imported", None);
                        }
                        Err(e) => app.push_toast(ToastKind::Error, "Import failed", Some(e)),
                    }
                }
            }
        },
    );
    if guide_opened {
        app.palette_open = false;
        app.quick_tune_open = false;
        app.legend_open = false;
        app.active_view_legend = Some(ViewId::Rules);
    } else if !guide_open && app.active_view_legend == Some(ViewId::Rules) {
        app.active_view_legend = None;
    }

    // 1) Persistent Process Rules Card
    let rules = app.config.rules.clone();
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            &format!("Persistent Process Rules ({})", rules.len()),
            Some("Rules auto-apply to live and newly launched matching processes."),
            |_| {},
        );

        if rules.is_empty() {
            empty_state(
                ui,
                theme,
                "No persistent rules configured",
                "Create a wildcard rule (e.g. rustc*.exe, chrome.exe) to enforce priority, EcoQoS, CPU Sets, or caps automatically.",
                |ui| {
                    if btn_primary_sm(ui, theme, "+ Create First Rule").clicked() {
                        app.rules_ui.draft = ProcessRule {
                            id: format!("rule-{}", now_ms()),
                            enabled: true,
                            ..Default::default()
                        };
                        app.rules_ui.modal_open = true;
                    }
                },
            );
        } else {
            let mut toggle_rule: Option<ProcessRule> = None;
            let mut edit_rule: Option<ProcessRule> = None;
            let mut delete_id: Option<String> = None;

            for rule in &rules {
                glass_well(ui, theme, 10, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(&rule.process_pattern)
                                        .size(13.0)
                                        .monospace()
                                        .strong()
                                        .color(theme.fg),
                                );
                                if let Some(ref p) = rule.priority {
                                    badge(ui, theme, &format!("Prio: {p}"), Tone::Accent, false);
                                }
                                if let Some(ref e) = rule.eco_qos {
                                    let lbl = if e == "backgroundOnly" { "Auto-BG" } else { e.as_str() };
                                    badge(ui, theme, &format!("EcoQoS: {lbl}"), Tone::Ok, false);
                                }
                                if let Some(ref io) = rule.io_priority {
                                    badge(ui, theme, &format!("IO: {io}"), Tone::Neutral, false);
                                }
                                if let Some(mp) = rule.memory_priority {
                                    badge(ui, theme, &format!("M{mp}"), Tone::Neutral, false);
                                }
                                if let Some(ref cs) = rule.cpu_set_preset {
                                    badge(ui, theme, &format!("CPU Set: {cs}"), Tone::Info, false);
                                }
                                if let Some(cap) = rule.cpu_cap_pct {
                                    badge(ui, theme, &format!("Cap {cap}%"), Tone::Warn, false);
                                }
                                if rule.exclude_probalance {
                                    badge(ui, theme, "Skip ProBalance", Tone::Neutral, false);
                                }
                                if rule.exclude_smart_trim {
                                    badge(ui, theme, "Skip SmartTrim", Tone::Neutral, false);
                                }
                            });
                            if !rule.notes.trim().is_empty() {
                                ui.label(RichText::new(&rule.notes).size(11.5).color(theme.fg_muted));
                            }
                        });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let confirming = app.rules_ui.confirm_delete_id.as_deref() == Some(rule.id.as_str());
                            if confirming {
                                if btn_danger(ui, theme, "Delete").clicked() {
                                    delete_id = Some(rule.id.clone());
                                    app.rules_ui.confirm_delete_id = None;
                                }
                                if btn_sm(ui, theme, "Cancel").clicked() {
                                    app.rules_ui.confirm_delete_id = None;
                                }
                            } else {
                                if btn_ghost(ui, theme, "Delete").clicked() {
                                    app.rules_ui.confirm_delete_id = Some(rule.id.clone());
                                }
                                if btn_ghost(ui, theme, "Edit").clicked() {
                                    edit_rule = Some(rule.clone());
                                }
                                let mut en = rule.enabled;
                                if toggle_switch(ui, theme, &mut en, true) {
                                    let mut updated = rule.clone();
                                    updated.enabled = en;
                                    toggle_rule = Some(updated);
                                }
                            }
                        });
                    });
                });
                ui.add_space(5.0);
            }

            if let Some(r) = toggle_rule {
                app.upsert_rule(r);
            }
            if let Some(r) = edit_rule {
                app.rules_ui.draft = r;
                app.rules_ui.modal_open = true;
            }
            if let Some(id) = delete_id {
                app.delete_rule(&id);
            }
        }
    });

    ui.add_space(14.0);

    // 2) Explainable Decision Ledger Card
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            "Explainable Decision Ledger",
            Some("Full audit log of every Win32/NT kernel adjustment with plain-English rationale and 1-click rollback."),
            |ui| {
                if app.rules_ui.confirm_clear_ledger {
                    if btn_danger(ui, theme, "Confirm Clear").clicked() {
                        app.rules_ui.confirm_clear_ledger = false;
                        app.clear_ledger();
                    }
                    if btn_sm(ui, theme, "Cancel").clicked() {
                        app.rules_ui.confirm_clear_ledger = false;
                    }
                } else if ui
                    .add_enabled_ui(!app.ledger.is_empty(), |ui| btn_danger(ui, theme, "Clear Ledger"))
                    .inner
                    .clicked()
                {
                    app.rules_ui.confirm_clear_ledger = true;
                }
            },
        );

        // Subsystem Filter Chips + Search
        let mut subs: Vec<String> = vec![
            "All".into(),
            "ProBalance".into(),
            "SmartTrim".into(),
            "Energy".into(),
            "Rule".into(),
            "Manual".into(),
            "JobCap".into(),
        ];
        for e in &app.ledger {
            if !subs.contains(&e.subsystem) {
                subs.push(e.subsystem.clone());
            }
        }
        glass_well(ui, theme, 8, |ui| {
            ui.horizontal_wrapped(|ui| {
                for s in &subs {
                    if chip(ui, theme, s, &app.rules_ui.ledger_filter == s).clicked() {
                        app.rules_ui.ledger_filter = s.clone();
                    }
                }
                ui.add(
                    egui::TextEdit::singleline(&mut app.rules_ui.ledger_search)
                        .hint_text("Search WHY, target, or NT API...")
                        .desired_width(220.0),
                );
            });
        });

        ui.add_space(8.0);
        let q = app.rules_ui.ledger_search.trim().to_lowercase();
        let sub_f = app.rules_ui.ledger_filter.clone();
        let filtered: Vec<_> = app
            .ledger
            .iter()
            .filter(|e| {
                if sub_f != "All" && e.subsystem != sub_f {
                    return false;
                }
                q.is_empty()
                    || e.action.to_lowercase().contains(&q)
                    || e.target_name.to_lowercase().contains(&q)
                    || e.reason.to_lowercase().contains(&q)
                    || e.api_call.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();

        if filtered.is_empty() {
            empty_state(
                ui,
                theme,
                "No ledger entries match",
                "Try switching the subsystem filter or clearing your search.",
                |_| {},
            );
        } else {
            let mut undo_id: Option<u64> = None;
            ScrollArea::vertical()
                .id_salt("full_ledger_scroll")
                .max_height(520.0)
                .show(ui, |ui| {
                    for e in &filtered {
                        glass_well(ui, theme, 9, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(if e.success { "✓" } else { "✕" })
                                        .size(13.0)
                                        .strong()
                                        .color(if e.success { theme.ok } else { theme.danger }),
                                );
                                badge(
                                    ui,
                                    theme,
                                    &e.subsystem,
                                    if e.success { Tone::Accent } else { Tone::Danger },
                                    false,
                                );
                                ui.label(RichText::new(&e.action).size(12.5).strong().color(theme.fg));
                                let pid_s = e.target_pid.map(|p| format!(" (PID {p})")).unwrap_or_default();
                                ui.label(
                                    RichText::new(format!("→ {}{pid_s}", e.target_name))
                                        .size(12.0)
                                        .monospace()
                                        .color(theme.accent_text),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if e.undoable {
                                        let bk = format!("undo-{}", e.id);
                                        if ui
                                            .add_enabled_ui(!app.is_busy(&bk), |ui| btn_sm(ui, theme, "Undo"))
                                            .inner
                                            .clicked()
                                        {
                                            undo_id = Some(e.id);
                                        }
                                    }
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {}",
                                            fmt_time_hms(e.timestamp_ms),
                                            fmt_ago(e.timestamp_ms)
                                        ))
                                        .size(10.5)
                                        .monospace()
                                        .color(theme.fg_subtle),
                                    );
                                });
                            });
                            let why = if e.detail.is_empty() {
                                format!("WHY: {}", e.reason)
                            } else {
                                format!("WHY: {} — {}", e.reason, e.detail)
                            };
                            ui.label(RichText::new(why).size(11.5).color(theme.fg_muted));
                            if !e.api_call.is_empty() {
                                ui.add_space(2.0);
                                kbd_tag(ui, theme, &e.api_call);
                            }
                        });
                        ui.add_space(5.0);
                    }
                });
            if let Some(id) = undo_id {
                app.undo_ledger_entry(id);
            }
        }
    });

    // 3) Persistent Rule Editor Modal
    if app.rules_ui.modal_open {
        show_rule_modal(app, ui.ctx(), theme);
    }
}

fn show_rule_modal(app: &mut QuasarApp, ctx: &egui::Context, theme: &QuasarTheme) {
    let screen = ctx.content_rect();
    Area::new(egui::Id::unique("rule_modal_bg"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, r) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 165));
            if r.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                app.rules_ui.modal_open = false;
            }
        });

    let is_edit = app.config.rules.iter().any(|r| r.id == app.rules_ui.draft.id);
    let mut save_clicked = false;
    let mut close_clicked = false;

    Area::new(egui::Id::unique("rule_modal_card"))
        .order(Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            crate::ui::widgets::popover_card(ui, theme, 18, |ui| {
                ui.set_width(520.0);
                eyebrow(ui, theme, "Rule Editor");
                ui.label(
                    RichText::new(if is_edit { "Edit Process Rule" } else { "New Process Rule" })
                        .size(16.0)
                        .strong()
                        .color(theme.fg),
                );
                ui.add_space(10.0);

                let d = &mut app.rules_ui.draft;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Process Pattern (supports * and ? wildcards)").size(11.5).color(theme.fg_muted));
                    help_tip(
                        ui,
                        theme,
                        "Use * to match any characters (e.g. rustc*.exe) and ? for any single character. Matching is case-insensitive.",
                    );
                });
                ui.add(
                    egui::TextEdit::singleline(&mut d.process_pattern)
                        .hint_text("e.g. chrome.exe, rustc*.exe, ffmpeg.exe")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(10.0);

                ui.columns(2, |cols| {
                    // Priority
                    cols[0].label(RichText::new("CPU Priority Class").size(11.5).color(theme.fg_muted));
                    let p_lbl = d.priority.as_deref().unwrap_or("Leave OS Default");
                    egui::ComboBox::from_id_salt("rule_prio")
                        .selected_text(p_lbl)
                        .width(235.0)
                        .show_ui(&mut cols[0], |ui| {
                            if ui.selectable_label(d.priority.is_none(), "Leave OS Default").clicked() {
                                d.priority = None;
                            }
                            for opt in ["Idle", "BelowNormal", "Normal", "AboveNormal", "High"] {
                                if ui.selectable_label(d.priority.as_deref() == Some(opt), opt).clicked() {
                                    d.priority = Some(opt.into());
                                }
                            }
                        });

                    // EcoQoS
                    cols[1].label(RichText::new("Efficiency Mode (EcoQoS)").size(11.5).color(theme.fg_muted));
                    let e_lbl = match d.eco_qos.as_deref() {
                        Some("on") => "Always ON",
                        Some("off") => "Always OFF",
                        Some("backgroundOnly") => "Auto-Background Only",
                        _ => "Leave OS Default",
                    };
                    egui::ComboBox::from_id_salt("rule_eco")
                        .selected_text(e_lbl)
                        .width(235.0)
                        .show_ui(&mut cols[1], |ui| {
                            if ui.selectable_label(d.eco_qos.is_none(), "Leave OS Default").clicked() {
                                d.eco_qos = None;
                            }
                            for (v, l) in [("on", "Always ON"), ("off", "Always OFF"), ("backgroundOnly", "Auto-Background Only")] {
                                if ui.selectable_label(d.eco_qos.as_deref() == Some(v), l).clicked() {
                                    d.eco_qos = Some(v.into());
                                }
                            }
                        });
                });
                ui.add_space(8.0);

                ui.columns(2, |cols| {
                    // I/O Priority
                    cols[0].label(RichText::new("I/O Priority").size(11.5).color(theme.fg_muted));
                    let io_lbl = d.io_priority.as_deref().unwrap_or("Leave OS Default");
                    egui::ComboBox::from_id_salt("rule_io")
                        .selected_text(io_lbl)
                        .width(235.0)
                        .show_ui(&mut cols[0], |ui| {
                            if ui.selectable_label(d.io_priority.is_none(), "Leave OS Default").clicked() {
                                d.io_priority = None;
                            }
                            for opt in ["VeryLow", "Low", "Normal", "High"] {
                                if ui.selectable_label(d.io_priority.as_deref() == Some(opt), opt).clicked() {
                                    d.io_priority = Some(opt.into());
                                }
                            }
                        });

                    // Memory Priority
                    cols[1].label(RichText::new("Memory Priority").size(11.5).color(theme.fg_muted));
                    let mp_lbl = d.memory_priority.map(|m| format!("M{m}")).unwrap_or_else(|| "Leave OS Default".into());
                    egui::ComboBox::from_id_salt("rule_mp")
                        .selected_text(mp_lbl)
                        .width(235.0)
                        .show_ui(&mut cols[1], |ui| {
                            if ui.selectable_label(d.memory_priority.is_none(), "Leave OS Default").clicked() {
                                d.memory_priority = None;
                            }
                            for (v, l) in [(1, "M1 — Very Low"), (2, "M2 — Low"), (3, "M3 — Medium"), (4, "M4 — Below Normal"), (5, "M5 — Normal")] {
                                if ui.selectable_label(d.memory_priority == Some(v), l).clicked() {
                                    d.memory_priority = Some(v);
                                }
                            }
                        });
                });
                ui.add_space(8.0);

                // Soft CPU Set Preset
                ui.label(RichText::new("Soft CPU Set Preset").size(11.5).color(theme.fg_muted));
                let cs_lbl = match d.cpu_set_preset.as_deref() {
                    Some("pCores") => "P-Cores Only (Intel Hybrid)",
                    Some("eCores") => "E-Cores Only (Intel Hybrid)",
                    Some("ccd0") => "CCD 0 (Primary L3 Domain)",
                    Some("ccd1") => "CCD 1 (Secondary L3 Domain)",
                    Some("noSmt") => "Physical Cores Only (No-SMT)",
                    _ => "OS Default (All Cores)",
                };
                egui::ComboBox::from_id_salt("rule_cpuset")
                    .selected_text(cs_lbl)
                    .width(480.0)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(d.cpu_set_preset.is_none(), "OS Default (All Cores)").clicked() {
                            d.cpu_set_preset = None;
                        }
                        for (v, l) in [
                            ("pCores", "P-Cores Only (Intel Hybrid)"),
                            ("eCores", "E-Cores Only (Intel Hybrid)"),
                            ("ccd0", "CCD 0 (Primary L3 Domain)"),
                            ("ccd1", "CCD 1 (Secondary L3 Domain)"),
                            ("noSmt", "Physical Cores Only (No-SMT)"),
                        ] {
                            if ui.selectable_label(d.cpu_set_preset.as_deref() == Some(v), l).clicked() {
                                d.cpu_set_preset = Some(v.into());
                            }
                        }
                    });
                ui.add_space(8.0);

                // Job Object Hard CPU Cap
                glass_well(ui, theme, 8, |ui| {
                    let mut cap = d.cpu_cap_pct.unwrap_or(0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Job Object Hard CPU Cap").size(11.5).color(theme.fg));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(if cap == 0 { "Uncapped".into() } else { format!("{cap}%") })
                                    .size(11.5)
                                    .monospace()
                                    .strong()
                                    .color(theme.accent_text),
                            );
                        });
                    });
                    if ui.add(egui::Slider::new(&mut cap, 0..=100).step_by(5.0).show_value(false)).changed() {
                        d.cpu_cap_pct = if cap == 0 { None } else { Some(cap) };
                    }
                });
                ui.add_space(8.0);

                ui.columns(2, |cols| {
                    glass_well(&mut cols[0], theme, 8, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Exclude from ProBalance").size(11.5).color(theme.fg));
                            help_tip(
                                ui,
                                theme,
                                "Protects this app from automatic priority restraint even when it uses heavy background CPU.",
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                toggle_switch(ui, theme, &mut d.exclude_probalance, true);
                            });
                        });
                    });
                    glass_well(&mut cols[1], theme, 8, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Exclude from SmartTrim").size(11.5).color(theme.fg));
                            help_tip(
                                ui,
                                theme,
                                "Prevents automatic working-set trimming or memory priority demotion for this app.",
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                toggle_switch(ui, theme, &mut d.exclude_smart_trim, true);
                            });
                        });
                    });
                });
                ui.add_space(8.0);

                ui.label(RichText::new("Notes").size(11.5).color(theme.fg_muted));
                ui.add(
                    egui::TextEdit::singleline(&mut d.notes)
                        .hint_text("Optional explanation for this rule...")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(12.0);

                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_primary_sm(ui, theme, "Save Rule").clicked() {
                            save_clicked = true;
                        }
                        if btn_sm(ui, theme, "Cancel").clicked() {
                            close_clicked = true;
                        }
                    });
                });
            });
        });

    if close_clicked {
        app.rules_ui.modal_open = false;
    }
    if save_clicked {
        let pat = app.rules_ui.draft.process_pattern.trim().to_string();
        if pat.is_empty() {
            app.push_toast(ToastKind::Info, "Process pattern is required", None);
        } else {
            let mut rule = app.rules_ui.draft.clone();
            rule.process_pattern = pat;
            if rule.cpu_cap_pct == Some(0) {
                rule.cpu_cap_pct = None;
            }
            app.upsert_rule(rule);
            app.rules_ui.modal_open = false;
        }
    }
}
