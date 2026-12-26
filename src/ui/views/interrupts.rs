//! Pro Mode View: Interrupts & PCIe (MSI-X, IRQ Core Steering & Latency Governance).

use egui::{
    Align, Area, Color32, CornerRadius, FontId, Layout, Order, Pos2, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::app::{IrqFilter, QuasarApp, ViewId};
use crate::sys::interrupts::{compute_optimal_irq_plan, format_affinity_cores};
use crate::sys::types::{
    InterruptChangeRequest, IrqDeviceClass, IrqDevicePolicy, IrqMode, IrqPriority, IrqSafetyTier,
    PciDeviceInterruptInfo,
};
use crate::ui::theme::{with_alpha, QuasarTheme, Tone, R_CONTROL, R_TAG};
use crate::ui::widgets::{
    badge, btn_danger, btn_ghost, btn_primary, btn_primary_sm, btn_sm, card_header, chip,
    empty_state, eyebrow, glass_card, glass_well, help_tip, legend_popover_button, notice,
    page_header, popover_card, segmented, setting_row, toggle_switch,
};

fn class_tone(c: IrqDeviceClass) -> Tone {
    match c {
        IrqDeviceClass::Gpu => Tone::Accent,
        IrqDeviceClass::Usb => Tone::Info,
        IrqDeviceClass::Network => Tone::Ok,
        IrqDeviceClass::Audio => Tone::Warn,
        IrqDeviceClass::Storage => Tone::Neutral,
        _ => Tone::Neutral,
    }
}

fn safety_tone(t: IrqSafetyTier) -> Tone {
    match t {
        IrqSafetyTier::Recommended => Tone::Ok,
        IrqSafetyTier::Safe => Tone::Info,
        IrqSafetyTier::Caution => Tone::Warn,
        IrqSafetyTier::Locked => Tone::Neutral,
    }
}

fn mode_tone(m: IrqMode) -> Tone {
    match m {
        IrqMode::Msix => Tone::Ok,
        IrqMode::Msi => Tone::Info,
        IrqMode::LegacyIntx => Tone::Warn,
        IrqMode::Unknown => Tone::Neutral,
    }
}

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    if !app.interrupts_ui.loaded_once {
        app.interrupts_ui.loaded_once = true;
        app.refresh_interrupts();
    }

    let mut legend_open = app.active_view_legend == Some(ViewId::Interrupts);
    let busy_ref = app.is_busy("irq_refresh");

    page_header(
        ui,
        theme,
        "Pro Mode · PCIe & Interrupt Latency",
        "Interrupts & PCIe (MSI-X)",
        "Inspect hardware MSI/MSI-X capabilities, offload GPU/USB/NIC interrupts off Core 0 onto dedicated P-Cores or CCD 0, and tune PCIe/USB link latency.",
        |ui| {
            let legend_items = [
                (
                    theme.ok,
                    "MSI / MSI-X (Direct Message Interrupts)",
                    "Modern PCIe devices write interrupt messages directly to CPU APIC memory instead of sharing legacy INTx lines — eliminating IRQ line collisions and reducing ISR overhead.",
                ),
                (
                    theme.warn,
                    "Core 0 Contention",
                    "Windows defaults OS timers, ACPI, and many device interrupts onto Logical Core 0. Isolating GPU, 1–8 kHz USB mice, and NICs onto distinct physical cores tightens 1% / 0.1% frame lows.",
                ),
                (
                    theme.accent,
                    "Interrupt Affinity Mask",
                    "Pins a device's interrupts to specific unparked physical cores (Group 0, < 64). On hybrid Intel or AMD X3D CPUs, staying on upper P-Cores / CCD 0 avoids cross-CCD hops.",
                ),
                (
                    theme.info,
                    "Safety Shield (Locked / Caution)",
                    "SATA/RAID boot controllers, chipset bridges, and non-MSI silicon are immutably locked. HDAudio is never auto-forced to MSI (avoids crackle) and NVMe multi-queue spread stays intact.",
                ),
                (
                    theme.danger,
                    "Reboot Required Model",
                    "PCIe interrupt routing activates cleanly on your next Windows restart. Quasar never hot-restarts a live primary GPU or boot storage controller.",
                ),
            ];
            if legend_popover_button(
                ui,
                theme,
                &mut legend_open,
                "irq_view_legend",
                "INTERRUPTS & PCIE GUIDE",
                &legend_items,
            ) && legend_open
            {
                app.palette_open = false;
                app.quick_tune_open = false;
                app.legend_open = false;
            }
            if ui
                .add_enabled_ui(!busy_ref, |ui| {
                    btn_sm(ui, theme, if busy_ref { "Scanning..." } else { "Refresh" })
                })
                .inner
                .clicked()
            {
                app.refresh_interrupts();
            }
        },
    );
    app.active_view_legend = if legend_open {
        Some(ViewId::Interrupts)
    } else if app.active_view_legend == Some(ViewId::Interrupts) {
        None
    } else {
        app.active_view_legend
    };

    let Some(state) = app.latency_state.clone() else {
        glass_card(ui, theme, 18, |ui| {
            empty_state(
                ui,
                theme,
                "Scanning PCIe Interrupt Topology...",
                "Querying pci.sys hardware MSI/MSI-X capabilities and live ALLOC_LOG_CONF resource descriptors.",
                |_| {},
            );
        });
        return;
    };

    // Reboot-Required Banner (persists across app restarts until actual OS reboot)
    if !state.pending_reboot_ids.is_empty() {
        let cnt = state.pending_reboot_ids.len();
        notice(
            ui,
            theme,
            Tone::Warn,
            &format!("Reboot Required to Activate {cnt} Staged PCIe Interrupt Change(s)"),
            "Windows applies PCIe MSI & Interrupt Affinity Policy changes cleanly on boot. Quasar never force-restarts live GPUs or storage controllers.",
            |_| {},
        );
        ui.add_space(10.0);
    }

    // 1) Top 4 KPI Cards
    let cores = &app.snap.cores;
    let core0_total = cores
        .first()
        .map(|c| c.dpc_pct + c.interrupt_pct)
        .unwrap_or(0.0);
    let avg_core_total = if cores.is_empty() {
        0.0
    } else {
        cores.iter().map(|c| c.dpc_pct + c.interrupt_pct).sum::<f32>() / cores.len() as f32
    };
    let core0_skew = if avg_core_total > 0.05 {
        core0_total / avg_core_total
    } else {
        1.0
    };

    let eligible_cnt = state
        .devices
        .iter()
        .filter(|d| d.hw_supports_msi || d.hw_supports_msix)
        .count();
    let msi_active_cnt = state
        .devices
        .iter()
        .filter(|d| matches!(d.live_mode, IrqMode::Msi | IrqMode::Msix))
        .count();
    let legacy_cnt = state
        .devices
        .iter()
        .filter(|d| d.live_mode == IrqMode::LegacyIntx && (d.hw_supports_msi || d.hw_supports_msix))
        .count();

    let timer_str = state
        .timer_resolution
        .as_ref()
        .map(|t| format!("{:.2} ms", t.current_100ns as f64 / 10_000.0))
        .unwrap_or_else(|| "—".into());
    let timer_range = state
        .timer_resolution
        .as_ref()
        .map(|t| {
            format!(
                "Range {:.2}–{:.1} ms",
                t.max_100ns as f64 / 10_000.0,
                t.min_100ns as f64 / 10_000.0
            )
        })
        .unwrap_or_else(|| "NtQueryTimerResolution".into());

    ui.columns(4, |cols| {
        glass_card(&mut cols[0], theme, 12, |ui| {
            ui.horizontal(|ui| {
                eyebrow(ui, theme, "Core 0 DPC + ISR");
                help_tip(
                    ui,
                    theme,
                    "Live Deferred Procedure Call + Interrupt Service Routine load on Logical Core 0. High Core 0 skew indicates devices colliding with OS timers.",
                );
            });
            ui.add_space(4.0);
            let col = if core0_total >= 5.0 {
                theme.danger
            } else if core0_total >= 2.0 {
                theme.warn
            } else {
                theme.ok
            };
            ui.label(
                RichText::new(format!("{core0_total:.2}%"))
                    .size(20.0)
                    .monospace()
                    .strong()
                    .color(col),
            );
            ui.label(
                RichText::new(format!("Avg {avg_core_total:.2}% · Skew {core0_skew:.1}×"))
                    .size(10.5)
                    .color(theme.fg_muted),
            );
        });

        glass_card(&mut cols[1], theme, 12, |ui| {
            ui.horizontal(|ui| {
                eyebrow(ui, theme, "MSI / MSI-X Active");
                help_tip(
                    ui,
                    theme,
                    "PCIe devices actively using direct Message Signaled Interrupts (verified live from Windows ALLOC_LOG_CONF).",
                );
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("{msi_active_cnt} / {eligible_cnt}"))
                    .size(20.0)
                    .monospace()
                    .strong()
                    .color(if legacy_cnt == 0 { theme.ok } else { theme.accent_text }),
            );
            ui.label(
                RichText::new(if legacy_cnt > 0 {
                    format!("{legacy_cnt} eligible still on Legacy INTx")
                } else {
                    "All MSI-capable devices active".into()
                })
                .size(10.5)
                .color(theme.fg_muted),
            );
        });

        glass_card(&mut cols[2], theme, 12, |ui| {
            ui.horizontal(|ui| {
                eyebrow(ui, theme, "System Timer");
                help_tip(
                    ui,
                    theme,
                    "Current Windows kernel timer tick period from NtQueryTimerResolution. Lower periods wake threads more tightly during gaming/audio workloads.",
                );
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(&timer_str)
                    .size(20.0)
                    .monospace()
                    .strong()
                    .color(theme.fg),
            );
            ui.label(RichText::new(&timer_range).size(10.5).color(theme.fg_muted));
        });

        glass_card(&mut cols[3], theme, 12, |ui| {
            eyebrow(ui, theme, "Staged / Backups");
            ui.add_space(4.0);
            let p_cnt = state.pending_reboot_ids.len();
            ui.label(
                RichText::new(if p_cnt > 0 {
                    format!("{p_cnt} pending")
                } else {
                    "Synced".into()
                })
                .size(20.0)
                .strong()
                .color(if p_cnt > 0 { theme.warn } else { theme.ok }),
            );
            ui.label(
                RichText::new(if state.has_backup {
                    "Factory baseline saved"
                } else {
                    "Stock Windows IRQ state"
                })
                .size(10.5)
                .color(theme.fg_muted),
            );
        });
    });

    ui.add_space(12.0);

    // 2) Live Per-Core DPC & ISR Activity Chart
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            Some("Zero-Overhead Ring-3 NT Telemetry"),
            "Per-Core DPC & Hardware Interrupt (ISR) Distribution",
            Some("Live per-core interrupt load from NtQuerySystemInformation(8). Amber = DPC %, Cyan = ISR %. Watch Core 0 vs. dedicated GPU/USB cores."),
            |ui| {
                let total_irqs_s: u32 = cores.iter().map(|c| c.interrupts_per_sec).sum();
                badge(
                    ui,
                    theme,
                    &format!("{} IRQ/s", fmt_thousands(total_irqs_s)),
                    Tone::Info,
                    false,
                );
            },
        );
        paint_per_core_dpc_chart(ui, theme, cores, &app.topology.cores);
    });

    ui.add_space(12.0);

    // 3) Smart IRQ Balance (Left) + Companion PCIe & Bus Latency Controls (Right)
    let plan = compute_optimal_irq_plan(&state.devices, &app.topology);
    ui.columns(2, |cols| {
        glass_card(&mut cols[0], theme, 14, |ui| {
            card_header(
                ui,
                theme,
                Some("Topology-Aware Auto-Steering"),
                "Smart IRQ Balance",
                Some("Automatically isolates GPU, USB xHCI (mouse/keyboard), NIC, and Audio onto distinct unparked physical cores off Core 0 — preserving NVMe multi-queue spread and HDAudio safety."),
                |ui| {
                    badge(
                        ui,
                        theme,
                        &format!("{} step(s)", plan.steps.len()),
                        if plan.steps.is_empty() { Tone::Ok } else { Tone::Accent },
                        false,
                    );
                },
            );

            for note in &plan.notes {
                ui.label(RichText::new(format!("• {note}")).size(11.0).color(theme.fg_muted));
            }
            if let Some(ref skip) = plan.skipped_reason {
                ui.add_space(4.0);
                ui.label(RichText::new(skip).size(11.0).color(theme.warn));
            }

            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                let can_preview = !plan.steps.is_empty() && !app.is_busy("irq_plan");
                if ui
                    .add_enabled_ui(can_preview, |ui| {
                        btn_primary_sm(
                            ui,
                            theme,
                            if app.is_busy("irq_plan") {
                                "Applying..."
                            } else {
                                "Preview & Apply Smart Plan"
                            },
                        )
                    })
                    .inner
                    .clicked()
                {
                    app.interrupts_ui.preview_open = true;
                }

                if state.has_backup {
                    if !app.interrupts_ui.confirm_revert_all {
                        if btn_sm(ui, theme, "Revert All to OS Default").clicked() {
                            app.interrupts_ui.confirm_revert_all = true;
                        }
                    } else {
                        if btn_danger(ui, theme, "Confirm Revert All").clicked() {
                            app.interrupts_ui.confirm_revert_all = false;
                            app.revert_all_interrupt_changes();
                        }
                        if btn_ghost(ui, theme, "Cancel").clicked() {
                            app.interrupts_ui.confirm_revert_all = false;
                        }
                    }
                }
            });
        });

        glass_card(&mut cols[1], theme, 14, |ui| {
            card_header(
                ui,
                theme,
                Some("Companion Latency Controls"),
                "PCIe Link, USB HID & Timer Hygiene",
                Some("Proven AC-power latency optimizations. Laptop battery (DC) profiles stay protected by default."),
                |ui| {
                    if btn_ghost(ui, theme, "Network RSS ↗").clicked() {
                        app.navigate(ViewId::Network);
                    }
                },
            );

            let aspm_ac = state.aspm_ac.unwrap_or(1);
            let aspm_busy = app.is_busy("irq_aspm");
            setting_row(
                ui,
                theme,
                "PCIe ASPM (Plugged In / AC)",
                "Disabling ASPM on AC eliminates 100–130 µs PCIe L1.2 wakeup latency spikes for GPUs and NVMe drives.",
                |ui| {
                    help_tip(
                        ui,
                        theme,
                        "Active State Power Management puts idle PCIe lanes to sleep. Turning it Off on AC keeps the GPU link instantaneously ready while leaving battery mode untouched.",
                    );
                },
                |ui| {
                    if let Some(next_m) = segmented(
                        ui,
                        theme,
                        aspm_ac,
                        &[(0u32, "Off"), (1u32, "Moderate"), (2u32, "Max")],
                        !aspm_busy,
                    ) {
                        app.set_pcie_aspm(next_m, true);
                    }
                },
            );

            let mut usb_ac = state.usb_suspend_ac.unwrap_or(true);
            let usb_busy = app.is_busy("irq_usb");
            setting_row(
                ui,
                theme,
                "USB Selective Suspend (AC)",
                "Turn Off on AC to stop Windows from sleeping high-polling mice, keyboards, and USB DACs.",
                |ui| {
                    help_tip(
                        ui,
                        theme,
                        "When enabled, Windows can suspend idle USB ports, causing brief wake stutters on gaming peripherals and USB audio interfaces.",
                    );
                },
                |ui| {
                    if toggle_switch(ui, theme, &mut usb_ac, !usb_busy) {
                        app.set_usb_selective_suspend(usb_ac, true);
                    }
                },
            );

            ui.horizontal_wrapped(|ui| {
                badge(
                    ui,
                    theme,
                    if state.qpc_hygiene_ok {
                        "QPC Hygiene: Clean"
                    } else {
                        "QPC Check"
                    },
                    Tone::Ok,
                    true,
                );
                ui.label(
                    RichText::new(&state.qpc_hygiene_note)
                        .size(10.8)
                        .color(theme.fg_muted),
                );
            });
        });
    });

    ui.add_space(12.0);

    // 4) PCIe Device Table + Inspector
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            Some("Live PCIe Hardware Matrix"),
            "PCIe Devices & Interrupt Routing",
            Some("Select any unlocked device to inspect hardware capabilities, toggle MSI/MSI-X, or pin its interrupts to specific CPU cores."),
            |ui| {
                badge(
                    ui,
                    theme,
                    &format!("{} devices", state.devices.len()),
                    Tone::Neutral,
                    false,
                );
            },
        );

        // Search + Filter Chips
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.interrupts_ui.search)
                    .hint_text("Filter PCIe device or driver...")
                    .desired_width(210.0),
            );
            if !app.interrupts_ui.search.is_empty() && btn_ghost(ui, theme, "×").clicked() {
                app.interrupts_ui.search.clear();
            }
            for (f, lbl) in [
                (IrqFilter::All, "All"),
                (IrqFilter::Gpu, "GPU"),
                (IrqFilter::Usb, "USB"),
                (IrqFilter::Network, "Network"),
                (IrqFilter::Audio, "Audio"),
                (IrqFilter::Storage, "Storage"),
                (IrqFilter::LegacyOnly, "Legacy INTx"),
            ] {
                if chip(ui, theme, lbl, app.interrupts_ui.filter == f).clicked() {
                    app.interrupts_ui.filter = f;
                }
            }
            if chip(ui, theme, "Show Chipset/Locked", app.interrupts_ui.show_locked).clicked() {
                app.interrupts_ui.show_locked = !app.interrupts_ui.show_locked;
            }
        });

        ui.add_space(8.0);

        let q = app.interrupts_ui.search.trim().to_ascii_lowercase();
        let filtered: Vec<&PciDeviceInterruptInfo> = state
            .devices
            .iter()
            .filter(|d| {
                if !app.interrupts_ui.show_locked && d.safety_tier == IrqSafetyTier::Locked {
                    return false;
                }
                if !q.is_empty()
                    && !d.name.to_ascii_lowercase().contains(&q)
                    && !d.service.to_ascii_lowercase().contains(&q)
                    && !d.instance_id.to_ascii_lowercase().contains(&q)
                {
                    return false;
                }
                match app.interrupts_ui.filter {
                    IrqFilter::All => true,
                    IrqFilter::Gpu => d.class == IrqDeviceClass::Gpu,
                    IrqFilter::Usb => d.class == IrqDeviceClass::Usb,
                    IrqFilter::Network => d.class == IrqDeviceClass::Network,
                    IrqFilter::Audio => d.class == IrqDeviceClass::Audio,
                    IrqFilter::Storage => d.class == IrqDeviceClass::Storage,
                    IrqFilter::LegacyOnly => d.live_mode == IrqMode::LegacyIntx,
                }
            })
            .collect();

        if filtered.is_empty() {
            empty_state(
                ui,
                theme,
                "No matching PCIe devices",
                "Try clearing filters or enable 'Show Chipset/Locked' to inspect read-only platform controllers.",
                |ui| {
                    if btn_sm(ui, theme, "Reset Filters").clicked() {
                        app.interrupts_ui.search.clear();
                        app.interrupts_ui.filter = IrqFilter::All;
                        app.interrupts_ui.show_locked = true;
                    }
                },
            );
            return;
        }

        // Auto-select first unlocked device if nothing selected
        if app.interrupts_ui.selected_instance_id.is_none() {
            app.interrupts_ui.selected_instance_id = filtered
                .first()
                .map(|d| d.instance_id.clone());
        }

        let selected_dev = app
            .interrupts_ui
            .selected_instance_id
            .as_ref()
            .and_then(|id| state.devices.iter().find(|d| &d.instance_id == id))
            .cloned();

        let total_w = ui.available_width();
        let insp_w = if selected_dev.is_some() && total_w >= 860.0 {
            (total_w * 0.37).clamp(300.0, 390.0)
        } else {
            0.0
        };
        let gap = if insp_w > 0.0 { 14.0 } else { 0.0 };
        let list_w = (total_w - insp_w - gap).max(300.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;

            // Left: Device List
            ui.allocate_ui_with_layout(Vec2::new(list_w, 420.0), Layout::top_down(Align::Min), |ui| {
                ScrollArea::vertical()
                    .id_salt("irq_device_scroll")
                    .auto_shrink([false, false])
                    .min_scrolled_height(340.0)
                    .max_height(460.0)
                    .show(ui, |ui| {
                        for d in &filtered {
                            let is_sel = app.interrupts_ui.selected_instance_id.as_deref()
                                == Some(d.instance_id.as_str());
                            let frame_bg = if is_sel {
                                theme.accent_soft
                            } else {
                                theme.surface_2
                            };
                            let stroke = if is_sel {
                                Stroke::new(1.0, with_alpha(theme.accent_rgb, 0.55))
                            } else {
                                Stroke::new(1.0, theme.border)
                            };
                            let resp = egui::Frame::NONE
                                .fill(frame_bg)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(R_CONTROL))
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width((list_w - 28.0).max(240.0));
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.set_max_width((list_w - 190.0).max(140.0));
                                            ui.horizontal_wrapped(|ui| {
                                                badge(ui, theme, d.class.label(), class_tone(d.class), false);
                                                ui.label(
                                                    RichText::new(&d.name)
                                                        .size(12.2)
                                                        .strong()
                                                        .color(theme.fg),
                                                );
                                                if d.pending_reboot {
                                                    badge(ui, theme, "Reboot Pending", Tone::Warn, true);
                                                }
                                            });
                                            let hw_cap = if d.hw_supports_msix {
                                                format!("HW: MSI-X (max {} vec)", d.hw_max_messages.max(1))
                                            } else if d.hw_supports_msi {
                                                format!("HW: MSI (max {} vec)", d.hw_max_messages.max(1))
                                            } else {
                                                "HW: Legacy INTx only".into()
                                            };
                                            let aff_lbl = d
                                                .reg_affinity_mask
                                                .or(d.live_affinity_mask)
                                                .map(format_affinity_cores)
                                                .unwrap_or_else(|| "OS Default".into());
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · {hw_cap} · {aff_lbl}",
                                                    if d.service.is_empty() { "pci" } else { &d.service }
                                                ))
                                                .size(10.5)
                                                .color(theme.fg_muted),
                                            );
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            badge(
                                                ui,
                                                theme,
                                                d.safety_tier.label(),
                                                safety_tone(d.safety_tier),
                                                false,
                                            );
                                            badge(
                                                ui,
                                                theme,
                                                d.live_mode.label(),
                                                mode_tone(d.live_mode),
                                                matches!(d.live_mode, IrqMode::Msi | IrqMode::Msix),
                                            );
                                        });
                                    });
                                });
                            if resp.response.interact(Sense::click()).clicked() {
                                app.interrupts_ui.selected_instance_id = Some(d.instance_id.clone());
                            }
                            ui.add_space(5.0);
                        }
                    });
            });

            // Right: Selected Device Interrupt Inspector
            if let Some(dev) = selected_dev {
                if insp_w > 0.0 {
                    ui.allocate_ui_with_layout(
                        Vec2::new(insp_w, 420.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            show_device_inspector(app, ui, theme, &dev);
                        },
                    );
                }
            }
        });
    });

    // Smart IRQ Balance Dry-Run Diff Preview Modal
    if app.interrupts_ui.preview_open {
        show_plan_preview_modal(app, ui.ctx(), theme, &plan);
    }
}

fn show_device_inspector(
    app: &mut QuasarApp,
    ui: &mut Ui,
    theme: &QuasarTheme,
    d: &PciDeviceInterruptInfo,
) {
    if app.interrupts_ui.draft_instance_id.as_deref() != Some(d.instance_id.as_str()) {
        app.interrupts_ui.draft_instance_id = Some(d.instance_id.clone());
        app.interrupts_ui.draft_mask = d.reg_affinity_mask.unwrap_or(0);
    }

    let locked = d.safety_tier == IrqSafetyTier::Locked;
    let can_msi = !locked && (d.hw_supports_msi || d.hw_supports_msix);
    let busy = app.is_busy("irq_edit");

    glass_well(ui, theme, 12, |ui| {
        eyebrow(ui, theme, "PCIe Interrupt Inspector");
        ui.add_space(2.0);
        ui.label(RichText::new(&d.name).size(14.0).strong().color(theme.fg));
        ui.label(
            RichText::new(&d.instance_id)
                .size(9.8)
                .monospace()
                .color(theme.fg_subtle),
        );
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            badge(ui, theme, d.class.label(), class_tone(d.class), false);
            badge(ui, theme, d.live_mode.label(), mode_tone(d.live_mode), true);
            badge(ui, theme, d.safety_tier.label(), safety_tone(d.safety_tier), false);
        });
        ui.add_space(6.0);

        notice(
            ui,
            theme,
            safety_tone(d.safety_tier),
            if locked { "Protected Safety Shield" } else { "Hardware Guidance" },
            &d.safety_reason,
            |_| {},
        );
        ui.add_space(8.0);

        // MSI / MSI-X Toggle
        let cur_msi = d
            .reg_msi_supported
            .unwrap_or(matches!(d.live_mode, IrqMode::Msi | IrqMode::Msix));
        let mut msi_val = cur_msi;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Message Signaled Interrupts (MSI)")
                        .size(12.0)
                        .strong()
                        .color(theme.fg),
                );
                ui.label(
                    RichText::new(format!(
                        "Live: {} ({} vec) · Max HW: {}",
                        d.live_mode.label(),
                        d.live_vector_count,
                        d.hw_max_messages
                    ))
                    .size(10.5)
                    .color(theme.fg_muted),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let allow_toggle = can_msi && !busy && !(cur_msi && d.class == IrqDeviceClass::Storage);
                if toggle_switch(ui, theme, &mut msi_val, allow_toggle) {
                    app.apply_device_interrupt_change(
                        "irq_edit",
                        InterruptChangeRequest {
                            instance_id: d.instance_id.clone(),
                            msi_supported: Some(msi_val),
                            ..Default::default()
                        },
                    );
                }
            });
        });

        ui.add_space(10.0);

        // Priority selector (kept cautious; default recommended)
        ui.horizontal(|ui| {
            eyebrow(ui, theme, "Interrupt Priority");
            help_tip(
                ui,
                theme,
                "Leave at Default unless troubleshooting a specific device. Setting High on every device can starve storage and audio interrupts.",
            );
        });
        ui.add_space(4.0);
        let cur_prio = d.reg_priority.unwrap_or(IrqPriority::Undefined);
        if let Some(next_p) = segmented(
            ui,
            theme,
            cur_prio,
            &[
                (IrqPriority::Undefined, "Default"),
                (IrqPriority::Normal, "Normal"),
                (IrqPriority::High, "High"),
            ],
            !locked && !busy,
        ) {
            app.apply_device_interrupt_change(
                "irq_edit",
                InterruptChangeRequest {
                    instance_id: d.instance_id.clone(),
                    priority: Some(next_p),
                    ..Default::default()
                },
            );
        }

        ui.add_space(10.0);

        // Visual Core Affinity Picker (Group 0 < 64)
        ui.horizontal(|ui| {
            eyebrow(ui, theme, "CPU Core Affinity Pinning");
            help_tip(
                ui,
                theme,
                "Pick one or more unparked physical cores (avoid Core 0). Applies via DevicePolicy=SpecifiedProcessors + AssignmentSetOverride on next reboot.",
            );
        });
        ui.add_space(4.0);

        let draft = app.interrupts_ui.draft_mask;
        ui.label(
            RichText::new(format!("Selected: {}", format_affinity_cores(draft)))
                .size(11.0)
                .monospace()
                .color(theme.accent_text),
        );
        if (draft & 1) != 0 {
            ui.label(
                RichText::new("Tip: Core 0 handles OS timers — picking Core 2+ usually lowers jitter.")
                    .size(10.2)
                    .color(theme.warn),
            );
        }
        ui.add_space(4.0);

        let topo_cores = app.topology.cores.clone();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(3.0);
            for c in topo_cores.iter().filter(|c| c.id < 64) {
                let bit = 1u64 << c.id;
                let picked = (app.interrupts_ui.draft_mask & bit) != 0;
                let is_core0 = c.id == 0;
                let lbl = if c.core_kind == "P-Core" {
                    format!("P{}", c.id)
                } else if c.core_kind == "E-Core" {
                    format!("E{}", c.id)
                } else {
                    format!("{}", c.id)
                };
                let fill = if picked {
                    theme.accent_soft_strong
                } else if c.smt_sibling {
                    theme.surface
                } else {
                    theme.surface_2
                };
                let stroke_col = if picked {
                    theme.accent
                } else if is_core0 {
                    with_alpha([245, 158, 11], 0.45)
                } else {
                    theme.border
                };
                let r = ui
                    .add_enabled(
                        !locked && !busy,
                        egui::Button::new(
                            RichText::new(lbl)
                                .size(9.8)
                                .monospace()
                                .color(if picked { theme.accent_text } else { theme.fg_muted }),
                        )
                        .fill(fill)
                        .stroke(Stroke::new(1.0, stroke_col))
                        .corner_radius(CornerRadius::same(R_TAG))
                        .min_size(Vec2::new(26.0, 21.0)),
                    )
                    .on_hover_text(format!(
                        "Logical {} · Phys {} · {} · CCD {}{}",
                        c.id,
                        c.physical_core_index,
                        if c.core_kind.is_empty() { "Core" } else { &c.core_kind },
                        c.cache_domain_id,
                        if c.smt_sibling { " (SMT sibling)" } else { "" }
                    ));
                if r.clicked() {
                    app.interrupts_ui.draft_mask ^= bit;
                }
            }
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled_ui(!locked && !busy && app.interrupts_ui.draft_mask != 0, |ui| {
                    btn_primary_sm(ui, theme, "Pin Affinity")
                })
                .inner
                .clicked()
            {
                app.apply_device_interrupt_change(
                    "irq_edit",
                    InterruptChangeRequest {
                        instance_id: d.instance_id.clone(),
                        policy: Some(IrqDevicePolicy::SpecifiedProcessors),
                        affinity_mask: Some(app.interrupts_ui.draft_mask),
                        ..Default::default()
                    },
                );
            }
            if ui
                .add_enabled_ui(!locked && !busy, |ui| btn_sm(ui, theme, "OS Default"))
                .inner
                .clicked()
            {
                app.interrupts_ui.draft_mask = 0;
                app.apply_device_interrupt_change(
                    "irq_edit",
                    InterruptChangeRequest {
                        instance_id: d.instance_id.clone(),
                        clear_affinity: true,
                        ..Default::default()
                    },
                );
            }
        });
    });
}

fn show_plan_preview_modal(
    app: &mut QuasarApp,
    ctx: &egui::Context,
    theme: &QuasarTheme,
    plan: &crate::sys::types::InterruptTopologyPlan,
) {
    let screen = ctx.content_rect();
    Area::new(egui::Id::unique("irq_plan_bg"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, r) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 165));
            if r.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                app.interrupts_ui.preview_open = false;
            }
        });

    Area::new(egui::Id::unique("irq_plan_modal"))
        .order(Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            popover_card(ui, theme, 18, |ui| {
                ui.set_width(540.0);
                eyebrow(ui, theme, "Dry-Run Topology Preview");
                ui.label(
                    RichText::new("Smart IRQ Balance Plan")
                        .size(16.0)
                        .strong()
                        .color(theme.fg),
                );
                ui.label(
                    RichText::new(
                        "Review every planned change before touching the registry. Original settings are backed up automatically and reversible in 1 click.",
                    )
                    .size(11.5)
                    .color(theme.fg_muted),
                );
                ui.add_space(10.0);

                ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for s in &plan.steps {
                        glass_well(ui, theme, 10, |ui| {
                            ui.horizontal(|ui| {
                                badge(ui, theme, s.class.label(), class_tone(s.class), false);
                                ui.label(RichText::new(&s.device_name).size(12.2).strong().color(theme.fg));
                            });
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(format!("{}  →  {}", s.current_summary, s.proposed_summary))
                                    .size(11.2)
                                    .monospace()
                                    .color(theme.accent_text),
                            );
                            ui.label(RichText::new(&s.rationale).size(10.8).color(theme.fg_muted));
                        });
                        ui.add_space(6.0);
                    }
                });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if btn_primary(ui, theme, &format!("Apply {} Change(s)", plan.steps.len())).clicked() {
                        app.interrupts_ui.preview_open = false;
                        app.apply_optimal_irq_plan();
                    }
                    if btn_sm(ui, theme, "Cancel").clicked() {
                        app.interrupts_ui.preview_open = false;
                    }
                });
            });
        });
}

fn paint_per_core_dpc_chart(
    ui: &mut Ui,
    theme: &QuasarTheme,
    cores: &[crate::sys::types::CoreTelemetry],
    topo_cores: &[crate::sys::types::LogicalCoreInfo],
) {
    let w = ui.available_width().max(240.0);
    let h = 112.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    if !ui.is_rect_visible(rect) || cores.is_empty() {
        return;
    }

    let painter = ui.painter();
    let pad_l = 36.0;
    let pad_r = 10.0;
    let pad_t = 10.0;
    let pad_b = 20.0;
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + pad_l, rect.top() + pad_t),
        Pos2::new(rect.right() - pad_r, rect.bottom() - pad_b),
    );

    let max_val = cores
        .iter()
        .map(|c| c.dpc_pct + c.interrupt_pct)
        .fold(5.0f32, f32::max)
        .min(100.0);
    let ceil = (max_val * 1.2).ceil().max(5.0);

    // Subtle gridlines (0%, 50%, 100% of scale)
    for frac in [0.0f32, 0.5, 1.0] {
        let y = plot.bottom() - frac * plot.height();
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, theme.border),
        );
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            egui::Align2::RIGHT_CENTER,
            format!("{:.0}%", ceil * frac),
            FontId::monospace(9.5),
            theme.fg_subtle,
        );
    }

    let n = cores.len().min(64);
    let slot_w = plot.width() / n as f32;
    let bar_w = (slot_w * 0.68).clamp(4.0, 26.0);

    for (i, c) in cores.iter().take(n).enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot_w;
        let dpc_h = ((c.dpc_pct / ceil).clamp(0.0, 1.0) * plot.height()).max(if c.dpc_pct > 0.02 { 2.0 } else { 0.0 });
        let isr_h = ((c.interrupt_pct / ceil).clamp(0.0, 1.0) * plot.height()).max(if c.interrupt_pct > 0.02 { 2.0 } else { 0.0 });

        // Subtle track
        let track = Rect::from_min_max(
            Pos2::new(cx - bar_w * 0.5, plot.top()),
            Pos2::new(cx + bar_w * 0.5, plot.bottom()),
        );
        painter.rect_filled(track, CornerRadius::same(4), theme.surface_2);

        // DPC segment (amber/warn)
        if dpc_h > 0.5 {
            let dpc_rect = Rect::from_min_max(
                Pos2::new(cx - bar_w * 0.5, plot.bottom() - dpc_h),
                Pos2::new(cx + bar_w * 0.5, plot.bottom()),
            );
            painter.rect_filled(dpc_rect, CornerRadius::same(3), theme.warn);
        }
        // ISR segment stacked on top (cyan/accent)
        if isr_h > 0.5 {
            let y1 = (plot.bottom() - dpc_h).max(plot.top());
            let y0 = (y1 - isr_h).max(plot.top());
            let isr_rect = Rect::from_min_max(
                Pos2::new(cx - bar_w * 0.5, y0),
                Pos2::new(cx + bar_w * 0.5, y1),
            );
            painter.rect_filled(isr_rect, CornerRadius::same(3), theme.accent);
        }

        // Highlight Core 0 border so Core-0 contention stands out immediately
        if i == 0 {
            painter.rect_stroke(
                track.expand(1.0),
                CornerRadius::same(4),
                Stroke::new(1.2, with_alpha([245, 158, 11], 0.7)),
                StrokeKind::Outside,
            );
        }

        // X-axis label (show all if <= 20 cores, else every 2nd/4th)
        let stride = if n <= 20 { 1 } else if n <= 36 { 2 } else { 4 };
        if i % stride == 0 {
            let tag = topo_cores
                .get(i)
                .map(|t| {
                    if i == 0 {
                        "C0".to_string()
                    } else if t.core_kind == "P-Core" {
                        format!("P{i}")
                    } else if t.core_kind == "E-Core" {
                        format!("E{i}")
                    } else {
                        format!("{i}")
                    }
                })
                .unwrap_or_else(|| format!("{i}"));
            painter.text(
                Pos2::new(cx, plot.bottom() + 10.0),
                egui::Align2::CENTER_CENTER,
                tag,
                FontId::monospace(9.5),
                if i == 0 { theme.warn } else { theme.fg_subtle },
            );
        }
    }
}

fn fmt_thousands(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}
