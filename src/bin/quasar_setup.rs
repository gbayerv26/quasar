//! Quasar — 100% Pure Rust Windows Setup Installer & Uninstaller.
//!
//! Installs Quasar into `C:\Program Files\Quasar`, creates Start Menu & Desktop shortcuts,
//! registers Windows Add/Remove Programs (`uninstall.exe --uninstall`), and configures the
//! battery-safe, zero-UAC Windows Task Scheduler logon task (`QuasarElevatedBoot`) so Quasar
//! starts automatically every time Windows boots.

#![windows_subsystem = "windows"]

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use egui::{Align, Color32, Layout, RichText, Vec2};
use quasar_lib::sys::privileges::{register_startup_task_for_exe, unregister_startup_task};
use quasar_lib::ui::theme::{QuasarTheme, SurfaceMaterial};
use quasar_lib::ui::widgets::{
    badge, btn, btn_danger, btn_primary, eyebrow, glass_card, glass_well, notice, quasar_logo,
    toggle_switch,
};
use quasar_lib::ui::theme::Tone;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const PAYLOAD_ZLIB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/quasar_payload.zlib"));

fn install_dir() -> PathBuf {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    PathBuf::from(pf).join("Quasar")
}

fn start_menu_lnk() -> PathBuf {
    let pd = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    PathBuf::from(pd)
        .join(r"Microsoft\Windows\Start Menu\Programs")
        .join("Quasar.lnk")
}

fn desktop_lnk() -> PathBuf {
    let pub_dir = std::env::var("PUBLIC").unwrap_or_else(|_| r"C:\Users\Public".into());
    PathBuf::from(pub_dir).join("Desktop").join("Quasar.lnk")
}

#[derive(Clone)]
struct InstallOpts {
    autostart: bool,
    start_menu: bool,
    desktop: bool,
    launch_after: bool,
}

impl Default for InstallOpts {
    fn default() -> Self {
        Self {
            autostart: true,
            start_menu: true,
            desktop: true,
            launch_after: true,
        }
    }
}

enum SetupMsg {
    Step(String),
    Done(Result<String, String>),
}

fn system32_exe(rel: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(root).join("System32").join(rel)
}

fn run_hidden(program: &str, args: &[&str]) -> Result<(), String> {
    let exe = system32_exe(program);
    let out = Command::new(&exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed launching {program}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        Err(format!("{program} exited with {}: {msg}", out.status))
    }
}

fn stop_running_quasar() {
    let _ = run_hidden("taskkill.exe", &["/F", "/IM", "quasar.exe"]);
    std::thread::sleep(std::time::Duration::from_millis(350));
}

fn create_shortcut(lnk: &Path, target: &Path, work_dir: &Path) -> Result<(), String> {
    if let Some(parent) = lnk.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    const SCRIPT: &str = "\
        $ws = New-Object -ComObject WScript.Shell; \
        $s = $ws.CreateShortcut($env:QUASAR_LNK); \
        $s.TargetPath = $env:QUASAR_TARGET; \
        $s.WorkingDirectory = $env:QUASAR_WORKDIR; \
        $s.IconLocation = ($env:QUASAR_TARGET + ',0'); \
        $s.Description = 'Quasar — Adaptive Windows 11 Resource Governor'; \
        $s.Save()";
    let exe = system32_exe(r"WindowsPowerShell\v1.0\powershell.exe");
    let out = Command::new(&exe)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            SCRIPT,
        ])
        .env("QUASAR_LNK", lnk)
        .env("QUASAR_TARGET", target)
        .env("QUASAR_WORKDIR", work_dir)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed launching powershell.exe: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(format!("Shortcut creation failed ({}): {stderr}", out.status))
    }
}

fn register_uninstall_entry(dir: &Path, exe: &Path, uninstaller: &Path, size_kb: u64) -> Result<(), String> {
    let key = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Quasar";
    let dir_s = dir.to_string_lossy();
    let exe_s = exe.to_string_lossy();
    let uninst_cmd = format!("\"{}\" --uninstall", uninstaller.to_string_lossy());
    let size_s = size_kb.to_string();

    for (name, kind, val) in [
        ("DisplayName", "REG_SZ", "Quasar"),
        ("DisplayVersion", "REG_SZ", APP_VERSION),
        ("Publisher", "REG_SZ", "Quasar Contributors"),
        ("DisplayIcon", "REG_SZ", exe_s.as_ref()),
        ("InstallLocation", "REG_SZ", dir_s.as_ref()),
        ("UninstallString", "REG_SZ", uninst_cmd.as_str()),
        ("NoModify", "REG_DWORD", "1"),
        ("NoRepair", "REG_DWORD", "1"),
        ("EstimatedSize", "REG_DWORD", size_s.as_str()),
    ] {
        run_hidden("reg.exe", &["add", key, "/v", name, "/t", kind, "/d", val, "/f"])?;
    }
    Ok(())
}

fn perform_install(opts: &InstallOpts, mut on_step: impl FnMut(&str)) -> Result<String, String> {
    let dir = install_dir();
    let exe = dir.join("quasar.exe");
    let uninstaller = dir.join("uninstall.exe");

    on_step("Stopping any running Quasar instance...");
    stop_running_quasar();

    on_step("Creating installation directory...");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed creating {}: {e}", dir.display()))?;

    on_step(&format!("Extracting Quasar v{APP_VERSION}..."));
    let mut decoder = flate2::read::ZlibDecoder::new(PAYLOAD_ZLIB);
    let mut raw_exe = Vec::with_capacity(16 * 1024 * 1024);
    decoder
        .read_to_end(&mut raw_exe)
        .map_err(|e| format!("Failed decompressing embedded Quasar binary: {e}"))?;
    let size_kb = (raw_exe.len() as u64).div_ceil(1024);
    std::fs::write(&exe, &raw_exe)
        .map_err(|e| format!("Failed writing {}: {e}", exe.display()))?;

    // Copy this setup executable as uninstall.exe for Windows Add/Remove Programs
    if let Ok(self_exe) = std::env::current_exe() {
        if self_exe != uninstaller {
            let _ = std::fs::copy(&self_exe, &uninstaller);
        }
    }

    if opts.start_menu {
        on_step("Creating Start Menu shortcut...");
        create_shortcut(&start_menu_lnk(), &exe, &dir)?;
    }
    if opts.desktop {
        on_step("Creating Desktop shortcut...");
        create_shortcut(&desktop_lnk(), &exe, &dir)?;
    }

    on_step("Registering Windows Add/Remove Programs entry...");
    register_uninstall_entry(&dir, &exe, &uninstaller, size_kb)?;

    if opts.autostart {
        on_step("Configuring silent Start with Windows (zero UAC, AC & battery)...");
        register_startup_task_for_exe(&exe.to_string_lossy())?;
    } else {
        let _ = unregister_startup_task();
    }

    if opts.launch_after {
        on_step("Launching Quasar...");
        let _ = Command::new(&exe).current_dir(&dir).spawn();
    }

    Ok(format!("Quasar v{APP_VERSION} installed to {}", dir.display()))
}

fn perform_uninstall(mut on_step: impl FnMut(&str)) -> Result<String, String> {
    let dir = install_dir();
    let exe = dir.join("quasar.exe");

    on_step("Stopping running Quasar instance...");
    stop_running_quasar();

    on_step("Removing Windows Startup scheduled task...");
    let _ = unregister_startup_task();

    on_step("Removing shortcuts...");
    let _ = std::fs::remove_file(start_menu_lnk());
    let _ = std::fs::remove_file(desktop_lnk());

    on_step("Removing Add/Remove Programs entry...");
    let _ = run_hidden(
        "reg.exe",
        &[
            "delete",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Quasar",
            "/f",
        ],
    );

    on_step("Removing installed files...");
    let _ = std::fs::remove_file(&exe);

    // Schedule clean removal of C:\Program Files\Quasar after uninstall.exe exits
    let dir_s = dir.to_string_lossy().replace('"', "");
    let cleanup = format!("ping 127.0.0.1 -n 3 >NUL & rmdir /S /Q \"{dir_s}\"");
    let _ = Command::new(system32_exe("cmd.exe"))
        .args(["/C", &cleanup])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();

    Ok("Quasar has been uninstalled cleanly.".into())
}

struct SetupApp {
    opts: InstallOpts,
    already_installed: bool,
    busy: bool,
    done_ok: Option<String>,
    done_err: Option<String>,
    steps_log: Vec<String>,
    rx: Option<Receiver<SetupMsg>>,
}

impl SetupApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_clean_fonts(&cc.egui_ctx);
        let theme = QuasarTheme::build(true, SurfaceMaterial::LiquidGlass, "#38bdf8");
        theme.apply_to_egui(&cc.egui_ctx);
        Self {
            opts: InstallOpts::default(),
            already_installed: install_dir().join("quasar.exe").exists(),
            busy: false,
            done_ok: None,
            done_err: None,
            steps_log: Vec::new(),
            rx: None,
        }
    }

    fn start_install(&mut self, ctx: egui::Context) {
        self.busy = true;
        self.done_ok = None;
        self.done_err = None;
        self.steps_log.clear();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let opts = self.opts.clone();
        std::thread::spawn(move || {
            let res = perform_install(&opts, |s| {
                let _ = tx.send(SetupMsg::Step(s.to_string()));
                ctx.request_repaint();
            });
            let _ = tx.send(SetupMsg::Done(res));
            ctx.request_repaint();
        });
    }

    fn start_uninstall(&mut self, ctx: egui::Context) {
        self.busy = true;
        self.done_ok = None;
        self.done_err = None;
        self.steps_log.clear();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let res = perform_uninstall(|s| {
                let _ = tx.send(SetupMsg::Step(s.to_string()));
                ctx.request_repaint();
            });
            let _ = tx.send(SetupMsg::Done(res));
            ctx.request_repaint();
        });
    }
}

impl eframe::App for SetupApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(ref rx) = self.rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    SetupMsg::Step(s) => self.steps_log.push(s),
                    SetupMsg::Done(res) => {
                        self.busy = false;
                        match res {
                            Ok(m) => {
                                self.done_ok = Some(m);
                                self.already_installed = install_dir().join("quasar.exe").exists();
                            }
                            Err(e) => self.done_err = Some(e),
                        }
                    }
                }
            }
        }

        let theme = QuasarTheme::build(true, SurfaceMaterial::LiquidGlass, "#38bdf8");
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_rgb(7, 10, 16)).inner_margin(18))
            .show(ui, |ui| {
                // Header
                ui.horizontal(|ui| {
                    quasar_logo(ui, 38.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        eyebrow(ui, &theme, "100% Pure Rust Windows 11 Governor");
                        ui.label(
                            RichText::new(format!("Quasar v{APP_VERSION} Setup"))
                                .size(19.0)
                                .strong()
                                .color(theme.fg),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        badge(
                            ui,
                            &theme,
                            if self.already_installed { "Installed" } else { "New Setup" },
                            if self.already_installed { Tone::Ok } else { Tone::Accent },
                            true,
                        );
                    });
                });

                ui.add_space(12.0);

                glass_card(ui, &theme, 14, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Install Location").size(12.0).color(theme.fg_muted));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(install_dir().to_string_lossy().as_ref())
                                    .size(11.5)
                                    .monospace()
                                    .color(theme.accent_text),
                            );
                        });
                    });
                    ui.add_space(10.0);

                    let en = !self.busy && self.done_ok.is_none();
                    option_row(
                        ui,
                        &theme,
                        "Start automatically with Windows (Recommended)",
                        "Silent elevated logon task — zero UAC prompts, works on AC & battery.",
                        &mut self.opts.autostart,
                        en,
                    );
                    option_row(
                        ui,
                        &theme,
                        "Create Start Menu shortcut",
                        "Adds Quasar to Windows Start Menu & search.",
                        &mut self.opts.start_menu,
                        en,
                    );
                    option_row(
                        ui,
                        &theme,
                        "Create Desktop shortcut",
                        "Places a quick-launch icon on the desktop.",
                        &mut self.opts.desktop,
                        en,
                    );
                    option_row(
                        ui,
                        &theme,
                        "Launch Quasar after installation",
                        "Opens the Orbital Singularity cockpit immediately.",
                        &mut self.opts.launch_after,
                        en,
                    );
                });

                if !self.steps_log.is_empty() {
                    ui.add_space(10.0);
                    glass_well(ui, &theme, 10, |ui| {
                        for line in self.steps_log.iter().rev().take(4).rev() {
                            ui.label(RichText::new(format!("• {line}")).size(11.0).color(theme.fg_muted));
                        }
                    });
                }

                if let Some(ref msg) = self.done_ok {
                    ui.add_space(10.0);
                    notice(ui, &theme, Tone::Ok, "Complete", msg, |_| {});
                }
                if let Some(ref err) = self.done_err {
                    ui.add_space(10.0);
                    notice(ui, &theme, Tone::Danger, "Setup Error", err, |_| {});
                }

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        if self.done_ok.is_some() {
                            if btn_primary(ui, &theme, "Finish").clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        } else {
                            let label = if self.busy {
                                "Working..."
                            } else if self.already_installed {
                                "Install / Update Quasar"
                            } else {
                                "Install Quasar"
                            };
                            if ui
                                .add_enabled_ui(!self.busy, |ui| btn_primary(ui, &theme, label))
                                .inner
                                .clicked()
                            {
                                self.start_install(ctx.clone());
                            }
                            if self.already_installed
                                && ui
                                    .add_enabled_ui(!self.busy, |ui| btn_danger(ui, &theme, "Uninstall"))
                                    .inner
                                    .clicked()
                            {
                                self.start_uninstall(ctx.clone());
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add_enabled_ui(!self.busy, |ui| btn(ui, &theme, "Cancel"))
                                    .inner
                                    .clicked()
                                {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        }
                    });
                });
            });
    }
}

fn option_row(
    ui: &mut egui::Ui,
    theme: &QuasarTheme,
    title: &str,
    desc: &str,
    checked: &mut bool,
    enabled: bool,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 56.0).max(160.0));
            ui.label(RichText::new(title).size(12.2).strong().color(theme.fg));
            ui.label(RichText::new(desc).size(10.8).color(theme.fg_muted));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            toggle_switch(ui, theme, checked, enabled);
        });
    });
    ui.add_space(6.0);
}

fn install_clean_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.clear();
    fonts.families.entry(egui::FontFamily::Proportional).or_default().clear();
    fonts.families.entry(egui::FontFamily::Monospace).or_default().clear();
    for (name, path, fam) in [
        ("segoe_ui", r"C:\Windows\Fonts\segoeui.ttf", egui::FontFamily::Proportional),
        ("cascadia_mono", r"C:\Windows\Fonts\CascadiaMono.ttf", egui::FontFamily::Monospace),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts.families.entry(fam).or_default().push(name.into());
        }
    }
    if !fonts.font_data.is_empty() {
        ctx.set_fonts(fonts);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a.eq_ignore_ascii_case("--uninstall")) {
        let code = match perform_uninstall(|_| {}) {
            Ok(_) => 0,
            Err(_) => 1,
        };
        std::process::exit(code);
    }
    if args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--silent") || a.eq_ignore_ascii_case("/S"))
    {
        let code = match perform_install(&InstallOpts::default(), |_| {}) {
            Ok(_) => 0,
            Err(_) => 1,
        };
        std::process::exit(code);
    }

    let mut wgpu_cfg = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(ref mut setup) = wgpu_cfg.wgpu_setup {
        setup.instance_descriptor.backends = eframe::wgpu::Backends::DX12;
        setup.instance_descriptor.backend_options.dx12.shader_compiler =
            eframe::wgpu::Dx12Compiler::Fxc;
        setup.device_descriptor = Arc::new(|_adapter| eframe::wgpu::DeviceDescriptor {
            label: Some("quasar_setup_device"),
            memory_hints: eframe::wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        });
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("Quasar v{APP_VERSION} Setup"))
        .with_inner_size(Vec2::new(520.0, 460.0))
        .with_resizable(false);
    if let Ok(img) = image::load_from_memory(include_bytes!("../../assets/icons/icon.png")) {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        viewport = viewport.with_icon(Arc::new(egui::IconData {
            rgba: rgba.into_raw(),
            width: w,
            height: h,
        }));
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: wgpu_cfg,
        centered: true,
        persist_window: false,
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Quasar Setup",
        options,
        Box::new(|cc| Ok(Box::new(SetupApp::new(cc)))),
    );
}
