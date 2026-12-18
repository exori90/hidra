//! Starts the widget, a window of the settings program, when its rules say so. It closes by
//! itself when they don't any more.

use hidra_config::status::{self, Status};
use hidra_config::widget::WidgetConfig;
use hidra_config::{battery, window};

#[derive(Default)]
pub struct Widget {
    /// What it was started for, so that one that can't show isn't started again and again.
    seen: Option<(WidgetConfig, Status)>,
}

impl Widget {
    /// Whether to start it now. Asks the same file as the widget does.
    pub fn wanted(&mut self, cfg: &WidgetConfig) -> bool {
        if !cfg.on {
            self.seen = None;
            return false;
        }
        let status = status::load(&status::path());
        if !cfg.shows(&status, battery::now()) || window::widget_running() {
            return false;
        }
        let now = Some((cfg.clone(), status));
        let new = self.seen != now;
        self.seen = now;
        new
    }
}
