//! The icon in the notification area of Windows and the menu bar of macOS.

use std::sync::Arc;

use tray_icon::menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{Click, View, AUTOSTART};
use crate::icon::SIZE;

pub struct Tray {
    icon: TrayIcon,
    menu: Menu,
    update: MenuItem,
    lines: Vec<MenuItem>,
    autostart: CheckMenuItem,
    shown: View,
}

fn picture(v: &View) -> Option<Icon> {
    Icon::from_rgba(v.icon.clone(), SIZE, SIZE).ok()
}

impl Tray {
    /// Needs the main loop of this thread. `clicked` is called from it.
    pub fn new(view: View, clicked: impl Fn(Click) + Send + Sync + 'static) -> Result<Self, String> {
        let clicked = Arc::new(clicked);
        let item = |text: &str| MenuItem::new(text, true, None);
        let (update, refresh, settings) = (item(""), item("Look for devices again"), item("Settings"));
        let (config, log, quit) = (item("Open settings file"), item("Open log folder"), item("Quit"));
        let autostart = CheckMenuItem::new(AUTOSTART, true, view.autostart, None);

        let ids = [
            (update.id(), Click::Update),
            (refresh.id(), Click::Refresh),
            (settings.id(), Click::Settings),
            (config.id(), Click::OpenConfig),
            (log.id(), Click::OpenLog),
            (quit.id(), Click::Quit),
            (autostart.id(), Click::Autostart),
        ]
        .map(|(id, c)| (id.clone(), c));
        let on_menu = Arc::clone(&clicked);
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
            if let Some((_, c)) = ids.iter().find(|(id, _)| *id == e.id) {
                on_menu(*c);
            }
        })));
        // A left click opens the quick panel; the right click is for the menu.
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, position, .. } = e {
                clicked(Click::Panel(position.x as i32, position.y as i32));
            }
        }));

        let menu = Menu::new();
        let more = Submenu::new("More", true);
        for item in [&refresh, &config, &log] {
            let _ = more.append(item);
        }
        let line = PredefinedMenuItem::separator;
        for item in [&line() as &dyn IsMenuItem, &settings, &autostart, &more, &line(), &quit] {
            let _ = menu.append(item);
        }
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_menu_on_left_click(false)
            .with_tooltip(&view.tooltip)
            .with_icon(picture(&view).ok_or("no icon")?)
            .build()
            .map_err(|e| e.to_string())?;
        let shown = View { lines: Vec::new(), update: None, ..view.clone() };
        let mut tray = Self { icon, menu, update, lines: Vec::new(), autostart, shown };
        tray.show(view);
        Ok(tray)
    }

    pub fn show(&mut self, v: View) {
        if v.icon != self.shown.icon {
            let _ = self.icon.set_icon(picture(&v));
        }
        if v.tooltip != self.shown.tooltip {
            let _ = self.icon.set_tooltip(Some(&v.tooltip));
        }
        // Windows changes the tick by itself on a click, so always set it.
        self.autostart.set_checked(v.autostart);
        if v.update != self.shown.update {
            if self.shown.update.is_some() {
                let _ = self.menu.remove(&self.update);
            }
            if let Some(text) = &v.update {
                self.update.set_text(text);
                let _ = self.menu.prepend(&self.update);
            }
        }
        if v.lines != self.shown.lines {
            for l in self.lines.drain(..) {
                let _ = self.menu.remove(&l);
            }
            for (i, l) in v.lines.iter().enumerate() {
                let l = MenuItem::new(l, false, None);
                let _ = self.menu.insert(&l, i + usize::from(v.update.is_some()));
                self.lines.push(l);
            }
        }
        self.shown = v;
    }
}
