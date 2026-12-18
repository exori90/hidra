//! The DPI page: the steps the DPI button goes through, and sniper.

use hidra_config::DpiConfig;
use hidra_core::ModelInfo;
use eframe::egui::{self, RichText};

use egui_phosphor::regular as icon;

use crate::theme;

const MAX_STEPS: usize = 8;

/// `has_sniper`: a button does it.
pub fn show(dpi: &mut DpiConfig, has_sniper: bool, ui: &mut egui::Ui, model: &ModelInfo) {
    let Some((min, max)) = model.dpi_range else { return };
    if let Some(most) = model.dpi_steps {
        let kept = if *dpi == DpiConfig::default() { " It keeps its own steps until you change these." } else { "" };
        ui.label(RichText::new(format!("This mouse takes the first {most} steps.{kept}")).weak());
        ui.add_space(8.0);
    }
    theme::section(ui, icon::GAUGE, "Steps", "The DPI button goes through these in turn.", |ui| steps(dpi, ui, min, max));
    if model.buttons.is_empty() {
        return; // none can be bound to it
    }
    theme::section(ui, icon::CROSSHAIR, "Sniper", "A slower speed for precise aiming, while you hold a button.", |ui| {
        ui.horizontal(|ui| {
            let l = ui.label("Speed");
            ui.add(egui::Slider::new(&mut dpi.sniper, min..=max).logarithmic(true).step_by(50.0)).labelled_by(l.id);
        });
        if !has_sniper {
            ui.label(RichText::new("No button does this yet. On the Buttons page, pick a button, then Change DPI and Sniper while held.").small().weak());
        }
    });
}

fn steps(dpi: &mut DpiConfig, ui: &mut egui::Ui, min: u16, max: u16) {
    let slider = |ui: &mut egui::Ui, v: &mut u16, label: egui::Id| {
        ui.add(egui::Slider::new(v, min..=max).logarithmic(true).step_by(50.0)).labelled_by(label);
    };
    let mut remove = None;
    let only = dpi.stages.len() == 1;
    egui::Grid::new("steps").num_columns(3).spacing([14.0, 10.0]).show(ui, |ui| {
        for (i, v) in dpi.stages.iter_mut().enumerate() {
            let l = ui.label(format!("Step {}", i + 1));
            slider(ui, v, l.id);
            if theme::icon_button(ui, icon::TRASH, "Remove", !only).clicked() {
                remove = Some(i);
            }
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        dpi.stages.remove(i);
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(dpi.stages.len() < MAX_STEPS, egui::Button::new("+ Add a step")).clicked() {
            let last = dpi.stages.last().copied().unwrap_or(min);
            dpi.stages.push((last.saturating_add(last / 2) / 50 * 50).clamp(min, max));
        }
        let standard = DpiConfig { sniper: dpi.sniper, ..DpiConfig::default() };
        if ui.add_enabled(*dpi != standard, egui::Button::new("Standard steps")).clicked() {
            *dpi = standard;
        }
    });
}
