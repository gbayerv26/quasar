//! Native Windows 11 System Tray icon & context menu (pure Rust via `tray-icon`, zero WebView).

#[cfg(windows)]
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    SetIntent(&'static str),
    Quit,
}

pub struct SystemTray {
    #[cfg(windows)]
    _tray: Option<TrayIcon>,
}

impl SystemTray {
    pub fn new(on_action: impl Fn(TrayAction) + Send + Sync + 'static) -> Self {
        #[cfg(windows)]
        {
            let tray = Self::build_windows_tray(on_action);
            Self { _tray: tray }
        }
        #[cfg(not(windows))]
        {
            let _ = on_action;
            Self {}
        }
    }

    #[cfg(windows)]
    fn build_windows_tray(
        on_action: impl Fn(TrayAction) + Send + Sync + 'static,
    ) -> Option<TrayIcon> {
        let png_bytes = include_bytes!("../assets/icons/32x32.png");
        let img = image::load_from_memory(png_bytes).ok()?.into_rgba8();
        let (w, h) = img.dimensions();
        let icon = tray_icon::Icon::from_rgba(img.into_raw(), w, h).ok()?;

        let menu = Menu::new();
        let item_open = MenuItem::with_id("open", "Open Quasar", true, None);
        let sep1 = PredefinedMenuItem::separator();
        let item_adaptive = MenuItem::with_id("mode_adaptive", "Adaptive Auto", true, None);
        let item_focus = MenuItem::with_id("mode_focus", "Focus", true, None);
        let item_throughput = MenuItem::with_id("mode_throughput", "Throughput", true, None);
        let item_quiet = MenuItem::with_id("mode_quiet", "Quiet", true, None);
        let sep2 = PredefinedMenuItem::separator();
        let item_quit = MenuItem::with_id("quit", "Quit", true, None);

        let _ = menu.append_items(&[
            &item_open,
            &sep1,
            &item_adaptive,
            &item_focus,
            &item_throughput,
            &item_quiet,
            &sep2,
            &item_quit,
        ]);

        let cb = std::sync::Arc::new(on_action);
        let cb_menu = std::sync::Arc::clone(&cb);
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |ev: MenuEvent| {
            let act = match ev.id.0.as_str() {
                "open" => Some(TrayAction::Open),
                "mode_adaptive" => Some(TrayAction::SetIntent("adaptive")),
                "mode_focus" => Some(TrayAction::SetIntent("focus")),
                "mode_throughput" => Some(TrayAction::SetIntent("throughput")),
                "mode_quiet" => Some(TrayAction::SetIntent("quiet")),
                "quit" => Some(TrayAction::Quit),
                _ => None,
            };
            if let Some(a) = act {
                cb_menu(a);
            }
        })));

        TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                cb(TrayAction::Open);
            }
        }));

        TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Quasar — Running in Background (Right-click to Quit)")
            .with_icon(icon)
            .with_menu_on_left_click(false)
            .build()
            .ok()
    }
}
