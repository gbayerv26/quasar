//! Storage Health, BypassIO & NTFS Hygiene View (1:1 port of StorageView.tsx).

use egui::{Align, Layout, RichText, Ui, Vec2};

use crate::app::{QuasarApp, ViewId};
use crate::ui::format::{fmt_mb, fmt_mb_s};
use crate::ui::theme::{load_tone, QuasarTheme, Tone};
use crate::ui::widgets::{
    badge, btn_primary_sm, btn_sm, card_header, empty_state, glass_card, glass_well, help_tip,
    legend_popover_button, meter, notice, page_header, setting_row, toggle_switch,
};

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    if !app.storage_ui.loaded_once {
        app.storage_ui.loaded_once = true;
        app.refresh_storage();
    }

    let st_live = app.snap.storage.clone();
    let refreshing = app.is_busy("storage_refresh");

    let mut guide_open = app.active_view_legend == Some(ViewId::Storage);
    let mut guide_opened = false;
    page_header(
        ui,
        theme,
        "Pro Mode · SSD & NVMe Intelligence",
        "Storage Health, BypassIO & NTFS Hygiene",
        "NVMe SMART telemetry, DirectStorage BypassIO filter diagnostics, strict ReTrim-only SSD care, and dry-run safe cache cleanup.",
        |ui| {
            let items = [
                (theme.ok, "TRIM / ReTrim", "Tells your SSD which deleted blocks are empty so writes stay fast. Safe for SSDs — Quasar never defrags SSDs."),
                (theme.accent, "DirectStorage BypassIO", "Lets games stream textures straight from NVMe to GPU, skipping slow legacy Windows filters for faster load times."),
                (theme.info, "SMART Health / Wear / Spare", "Drive self-diagnostics: Wear Used shows consumed lifespan %, Avail. Spare is backup flash reserve %, and Media Errors should stay 0."),
                (theme.fg_muted, "NTFS Last Access Timestamps", "Windows normally writes a tiny update every time you just open a folder or read a file. Disabling it cuts pointless SSD writes."),
                (theme.warn, "8.3 Short Names (8dot3)", "Legacy DOS-style filenames (e.g. PROGRA~1). Disabling them on non-OS drives slightly speeds up folders with thousands of files."),
                (theme.ok, "Safe Cache Cleaner", "Removes only unlocked temp/shader scratch files — never deletes documents, downloads, or saved browser logins."),
            ];
            guide_opened = legend_popover_button(ui, theme, &mut guide_open, "storage_guide", "Storage & SSD Guide", &items);
            if ui
                .add_enabled_ui(!refreshing, |ui| {
                    btn_sm(ui, theme, if refreshing { "Refreshing..." } else { "Refresh SMART" })
                })
                .inner
                .clicked()
            {
                app.refresh_storage();
            }
            badge(
                ui,
                theme,
                &format!("R {} · W {}", fmt_mb_s(st_live.read_mb_s), fmt_mb_s(st_live.write_mb_s)),
                Tone::Info,
                false,
            );
        },
    );
    if guide_opened {
        app.palette_open = false;
        app.quick_tune_open = false;
        app.legend_open = false;
        app.active_view_legend = Some(ViewId::Storage);
    } else if !guide_open && app.active_view_legend == Some(ViewId::Storage) {
        app.active_view_legend = None;
    }

    // 1) Guarantee Banner
    notice(
        ui,
        theme,
        Tone::Ok,
        "Strict SSD Endurance Guarantee: ReTrim ONLY on SSDs (Never Defrag)",
        "Quasar inspects physical drive media descriptors before every volume action. Solid-State Drives (NVMe & SATA SSDs) receive ReTrim (/L) exclusively to maintain sustained write speed without wasting NAND write cycles. Traditional defragmentation (/O) is strictly limited to mechanical spinning HDDs.",
        |_| {},
    );
    ui.add_space(14.0);

    let report = app.storage_health.clone();

    // 2) Physical Drives & NVMe SMART Telemetry
    let drive_cnt = report.as_ref().map(|r| r.drives.len()).unwrap_or(0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Physical Drives & NVMe SMART Telemetry").size(14.0).strong().color(theme.fg));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{drive_cnt} physical drive(s) detected"))
                    .size(11.5)
                    .color(theme.fg_muted),
            );
        });
    });
    ui.add_space(6.0);

    if let Some(ref rep) = report {
        if rep.drives.is_empty() {
            glass_card(ui, theme, 14, |ui| {
                empty_state(
                    ui,
                    theme,
                    "Querying Physical Storage Descriptors",
                    "Click Refresh SMART to inspect NVMe/SATA drives, temperatures, wear level, and write cache.",
                    |_| {},
                );
            });
        } else {
            for pair in rep.drives.chunks(2) {
                ui.columns(pair.len().max(1), |cols| {
                    for (ci, drv) in pair.iter().enumerate() {
                        glass_card(&mut cols[ci], theme, 14, |ui| {
                            card_header(
                                ui,
                                theme,
                                Some(&format!("PhysicalDrive{} · {}", drv.index, drv.bus_type)),
                                &drv.model,
                                None,
                                |ui| {
                                    badge(
                                        ui,
                                        theme,
                                        &drv.media_type,
                                        if drv.is_ssd { Tone::Accent } else { Tone::Neutral },
                                        false,
                                    );
                                },
                            );
                            ui.columns(4, |tiles| {
                                // Temp
                                glass_well(&mut tiles[0], theme, 8, |ui| {
                                    ui.label(RichText::new("Temp").size(10.0).color(theme.fg_subtle));
                                    ui.label(
                                        RichText::new(drv.temp_c.map(|t| format!("{t}°C")).unwrap_or_else(|| "N/A".into()))
                                            .size(14.0)
                                            .monospace()
                                            .strong()
                                            .color(theme.fg),
                                    );
                                    if let Some(t) = drv.temp_c {
                                        let warn = drv.temp_warning_c.unwrap_or(68);
                                        let (lbl, tone) = if t >= warn {
                                            ("Hot", Tone::Danger)
                                        } else if t >= warn - 10 {
                                            ("Warm", Tone::Warn)
                                        } else {
                                            ("Nominal", Tone::Ok)
                                        };
                                        badge(ui, theme, lbl, tone, false);
                                    }
                                });
                                // Wear
                                glass_well(&mut tiles[1], theme, 8, |ui| {
                                    ui.label(RichText::new("Wear Used").size(10.0).color(theme.fg_subtle));
                                    ui.label(
                                        RichText::new(drv.wear_pct.map(|w| format!("{w}%")).unwrap_or_else(|| "N/A".into()))
                                            .size(14.0)
                                            .monospace()
                                            .strong()
                                            .color(theme.fg),
                                    );
                                    if let Some(w) = drv.wear_pct {
                                        meter(ui, theme, w as f32, 100.0, load_tone(w as f32, 70.0, 90.0), 4.0);
                                    }
                                });
                                // Spare
                                glass_well(&mut tiles[2], theme, 8, |ui| {
                                    ui.label(RichText::new("Avail. Spare").size(10.0).color(theme.fg_subtle));
                                    ui.label(
                                        RichText::new(drv.spare_pct.map(|s| format!("{s}%")).unwrap_or_else(|| "N/A".into()))
                                            .size(14.0)
                                            .monospace()
                                            .strong()
                                            .color(theme.fg),
                                    );
                                    ui.label(
                                        RichText::new(format!("Errors: {}", drv.media_errors.unwrap_or(0)))
                                            .size(10.0)
                                            .monospace()
                                            .color(theme.fg_subtle),
                                    );
                                });
                                // Write Cache
                                glass_well(&mut tiles[3], theme, 8, |ui| {
                                    ui.label(RichText::new("Write Cache").size(10.0).color(theme.fg_subtle));
                                    ui.add_space(4.0);
                                    match drv.write_cache_enabled {
                                        Some(true) => badge(ui, theme, "Enabled", Tone::Ok, false),
                                        Some(false) => badge(ui, theme, "Disabled", Tone::Warn, false),
                                        None => badge(ui, theme, "Unknown", Tone::Neutral, false),
                                    }
                                });
                            });
                        });
                    }
                });
                ui.add_space(8.0);
            }
        }
    } else {
        glass_card(ui, theme, 14, |ui| {
            empty_state(
                ui,
                theme,
                "Querying Physical Storage Descriptors",
                "Inspecting NVMe/SATA drives, SMART temperatures, wear level, and DirectStorage BypassIO...",
                |_| {},
            );
        });
    }

    ui.add_space(12.0);

    // 3) Volumes, DirectStorage BypassIO & 8dot3 Table
    if let Some(ref rep) = report {
        glass_card(ui, theme, 14, |ui| {
            card_header(
                ui,
                theme,
                None,
                "Volumes, DirectStorage BypassIO & 8dot3",
                Some("Inspect DirectStorage BypassIO compatibility (and any blocking legacy filter driver) plus safe per-volume optimization."),
                |_| {},
            );

            let mut opt_drive: Option<String> = None;
            let mut disable_8dot3_drive: Option<String> = None;

            egui::Grid::new("storage_volumes_grid")
                .num_columns(5)
                .striped(true)
                .spacing(Vec2::new(14.0, 8.0))
                .show(ui, |ui| {
                    for hdr in ["Volume", "Capacity", "BypassIO / DirectStorage", "8dot3 Short Names", "Optimize"] {
                        ui.label(RichText::new(hdr).size(11.0).strong().color(theme.fg_subtle));
                    }
                    ui.end_row();

                    for vol in &rep.volumes {
                        let is_os = vol.drive_letter.to_uppercase().starts_with("C:");
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&vol.drive_letter).size(13.0).monospace().strong().color(theme.fg));
                            badge(ui, theme, if vol.is_ssd { "SSD" } else { "HDD" }, if vol.is_ssd { Tone::Accent } else { Tone::Neutral }, false);
                            if is_os {
                                badge(ui, theme, "OS", Tone::Info, false);
                            }
                        });

                        ui.vertical(|ui| {
                            ui.set_width(210.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("{}% used", vol.used_pct)).size(11.0).monospace().color(theme.fg));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("{:.1} GB free / {:.0} GB", vol.free_gb, vol.total_gb))
                                            .size(10.5)
                                            .monospace()
                                            .color(theme.fg_muted),
                                    );
                                });
                            });
                            meter(ui, theme, vol.used_pct as f32, 100.0, load_tone(vol.used_pct as f32, 78.0, 90.0), 5.0);
                        });

                        ui.vertical(|ui| match vol.bypass_io_supported {
                            Some(true) => badge(ui, theme, "BypassIO Ready", Tone::Ok, true),
                            Some(false) => {
                                badge(ui, theme, "Blocked", Tone::Warn, false);
                                if let Some(ref bl) = vol.bypass_io_blocker {
                                    ui.label(RichText::new(format!("Filter: {bl}")).size(10.0).color(theme.fg_muted));
                                }
                            }
                            None => badge(ui, theme, "Not Reported", Tone::Neutral, false),
                        });

                        ui.horizontal(|ui| {
                            match vol.eight_dot_three_disabled {
                                Some(true) => badge(ui, theme, "Disabled (Fast)", Tone::Ok, false),
                                Some(false) => badge(ui, theme, "Enabled", Tone::Neutral, false),
                                None => badge(ui, theme, "Unknown", Tone::Neutral, false),
                            }
                            if is_os {
                                ui.label(RichText::new("OS protected").size(10.5).color(theme.fg_subtle));
                            } else if vol.eight_dot_three_disabled != Some(true) {
                                let bk = format!("8dot3-{}", vol.drive_letter);
                                if ui.add_enabled_ui(!app.is_busy(&bk), |ui| btn_sm(ui, theme, "Disable 8dot3")).inner.clicked() {
                                    disable_8dot3_drive = Some(vol.drive_letter.clone());
                                }
                            }
                        });

                        let bk = format!("opt-{}", vol.drive_letter);
                        let busy = app.is_busy(&bk);
                        let lbl = if vol.is_ssd { "ReTrim SSD" } else { "Optimize HDD" };
                        let r = ui
                            .add_enabled_ui(!busy, |ui| {
                                if vol.is_ssd {
                                    btn_primary_sm(ui, theme, lbl)
                                } else {
                                    btn_sm(ui, theme, lbl)
                                }
                            })
                            .inner;
                        if r.clicked() {
                            opt_drive = Some(vol.drive_letter.clone());
                        }
                        ui.end_row();
                    }
                });

            if let Some(d) = opt_drive {
                let bk = format!("opt-{d}");
                app.optimize_volume(&bk, &d);
            }
            if let Some(d) = disable_8dot3_drive {
                app.set_volume_8dot3(&d, true);
            }
        });

        ui.add_space(14.0);

        // 4) Bottom 2-Column Row: NTFS & TRIM Hygiene | Dry-Run Safe Cache Hygiene
        ui.columns(2, |cols| {
            // Left: NTFS & TRIM
            glass_card(&mut cols[0], theme, 14, |ui| {
                card_header(
                    ui,
                    theme,
                    None,
                    "NTFS & TRIM Kernel Hygiene",
                    Some("Eliminates redundant metadata writes and ensures SSD garbage collection stays active."),
                    |_| {},
                );
                let trim_ok = rep.trim_enabled;
                setting_row(
                    ui,
                    theme,
                    "NTFS TRIM (DisableDeleteNotify)",
                    "Ensures Windows notifies NVMe/SATA controllers immediately when files are deleted.",
                    |ui| {
                        help_tip(
                            ui,
                            theme,
                            "Windows TRIM (DisableDeleteNotify) notifies SSDs right when files are deleted so free space stays fast and wears evenly.",
                        );
                        badge(
                            ui,
                            theme,
                            if trim_ok { "Verified Active" } else { "Needs Activation" },
                            if trim_ok { Tone::Ok } else { Tone::Warn },
                            true,
                        );
                    },
                    |ui| {
                        let busy = app.is_busy("trim_en");
                        let r = ui
                            .add_enabled_ui(!busy, |ui| {
                                if trim_ok {
                                    btn_sm(ui, theme, "✓ Ensure TRIM")
                                } else {
                                    btn_primary_sm(ui, theme, "✓ Ensure TRIM")
                                }
                            })
                            .inner;
                        if r.clicked() {
                            app.ensure_trim_enabled();
                        }
                    },
                );

                let last_acc_cur = matches!(rep.disable_last_access, Some(1 | 3));
                let mut last_acc_dis = last_acc_cur;
                setting_row(
                    ui,
                    theme,
                    "Disable Last Access Timestamps",
                    "Prevents NTFS from writing a timestamp update on every directory/file read, reducing SSD I/O.",
                    |ui| {
                        help_tip(
                            ui,
                            theme,
                            "Stops Windows from updating a 'last read' timestamp on every file read, reducing needless SSD write wear.",
                        );
                        badge(
                            ui,
                            theme,
                            if last_acc_cur { "Disabled (Recommended)" } else { "Tracking Active" },
                            if last_acc_cur { Tone::Ok } else { Tone::Neutral },
                            false,
                        );
                    },
                    |ui| {
                        if toggle_switch(ui, theme, &mut last_acc_dis, !app.is_busy("last_acc")) {
                            app.set_disable_last_access(last_acc_dis);
                        }
                    },
                );
            });

            // Right: Dry-Run Safe Cache Hygiene
            glass_card(&mut cols[1], theme, 14, |ui| {
                let total_reclaim = rep.reclaimable_temp_mb
                    + rep.reclaimable_win_temp_mb
                    + if app.storage_ui.include_shader {
                        rep.reclaimable_shader_mb
                    } else {
                        0.0
                    };
                card_header(
                    ui,
                    theme,
                    None,
                    "Dry-Run Safe Cache Hygiene",
                    Some("Non-destructive temporary file preview. Skips locked files and never touches user documents or browser logins."),
                    |ui| {
                        badge(ui, theme, &format!("{} reclaimable", fmt_mb(total_reclaim, 1)), Tone::Accent, false);
                    },
                );

                glass_well(ui, theme, 9, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("User Temp (%TEMP%)").size(12.0).strong().color(theme.fg));
                            ui.label(RichText::new("Unlocked installer & scratch artifacts").size(10.5).color(theme.fg_muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(fmt_mb(rep.reclaimable_temp_mb, 1)).size(12.0).monospace().strong().color(theme.fg));
                        });
                    });
                });
                ui.add_space(6.0);

                glass_well(ui, theme, 9, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("DirectX Shader Cache (D3DSCache)").size(12.0).strong().color(theme.fg));
                            ui.label(RichText::new("Rebuilt automatically by GPU drivers if cleared").size(10.5).color(theme.fg_muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            toggle_switch(ui, theme, &mut app.storage_ui.include_shader, true);
                            ui.label(RichText::new(fmt_mb(rep.reclaimable_shader_mb, 1)).size(12.0).monospace().strong().color(theme.fg));
                        });
                    });
                });
                ui.add_space(6.0);

                glass_well(ui, theme, 9, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Windows Temp (C:\\Windows\\Temp)").size(12.0).strong().color(theme.fg));
                            ui.label(RichText::new("System temporary files (requires elevation for some items)").size(10.5).color(theme.fg_muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(fmt_mb(rep.reclaimable_win_temp_mb, 1)).size(12.0).monospace().strong().color(theme.fg));
                        });
                    });
                });
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Safe cleanup logs reclaimed bytes in the Decision Ledger.").size(11.0).color(theme.fg_subtle));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let busy = app.is_busy("clean_cache");
                        if ui
                            .add_enabled_ui(!busy, |ui| btn_primary_sm(ui, theme, "Clean Safe Caches"))
                            .inner
                            .clicked()
                        {
                            app.clean_safe_caches(app.storage_ui.include_shader);
                        }
                    });
                });
            });
        });
    }
}
