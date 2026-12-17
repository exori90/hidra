//! The icon in the panel of a Linux desktop: a StatusNotifierItem, as KDE, Ubuntu's
//! GNOME, Cinnamon, XFCE and others show. Plain GNOME needs an extension for it.

use std::sync::Arc;

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, MenuItem, StandardItem, SubMenu};

use super::{Click, View, AUTOSTART};
use crate::icon::SIZE;

struct Item {
    view: View,
    clicked: Arc<dyn Fn(Click) + Send + Sync>,
}

/// A line the user can choose, or only read. An underscore would mark a key.
fn line(text: &str, click: Option<Click>) -> MenuItem<Item> {
    let activate = Box::new(move |i: &mut Item| click.into_iter().for_each(|c| (i.clicked)(c)));
    StandardItem { label: text.replace('_', "__"), enabled: click.is_some(), activate, ..Default::default() }.into()
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        "hidra".into()
    }

    fn title(&self) -> String {
        "Hidra".into()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::Hardware
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let argb = self.view.icon.chunks(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
        vec![ksni::Icon { width: SIZE as i32, height: SIZE as i32, data: argb }]
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: "Hidra".into(), description: self.view.tooltip.clone(), ..Default::default() }
    }

    fn activate(&mut self, x: i32, y: i32) {
        (self.clicked)(Click::Panel(x, y));
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let v = &self.view;
        let mut menu: Vec<_> = v.update.iter().map(|t| line(t, Some(Click::Update))).collect();
        menu.extend(v.lines.iter().map(|l| line(l, None)));
        menu.push(MenuItem::Separator);
        menu.push(line("Settings", Some(Click::Settings)));
        let autostart = Box::new(|i: &mut Self| (i.clicked)(Click::Autostart));
        menu.push(CheckmarkItem { label: AUTOSTART.into(), checked: v.autostart, activate: autostart, ..Default::default() }.into());
        let more = [("Look for devices again", Click::Refresh), ("Open settings file", Click::OpenConfig), ("Open log folder", Click::OpenLog)];
        menu.push(SubMenu { label: "More".into(), submenu: more.into_iter().map(|(t, c)| line(t, Some(c))).collect(), ..Default::default() }.into());
        menu.push(MenuItem::Separator);
        menu.push(line("Quit", Some(Click::Quit)));
        menu
    }
}

pub struct Tray(Option<Handle<Item>>);

impl Tray {
    /// Without a place for the icon the app works all the same, and the icon comes
    /// when there is one. The panel can start after us.
    pub fn new(view: View, clicked: impl Fn(Click) + Send + Sync + 'static) -> Result<Self, String> {
        let item = Item { view, clicked: Arc::new(clicked) };
        let handle = item.assume_sni_available(true).spawn().inspect_err(|e| tracing::warn!("no icon in the panel: {e}")).ok();
        Ok(Self(handle))
    }

    pub fn show(&mut self, view: View) {
        if let Some(h) = &self.0 {
            h.update(|i| i.view = view);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if let Some(h) = &self.0 {
            h.shutdown().wait();
        }
    }
}
