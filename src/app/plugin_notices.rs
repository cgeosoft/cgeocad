//! The include notice of the plugins that a model uses, and
//! the offers of the plugins without a SCAD library. Opening a file never
//! includes a plugin: only a click of the user does.

use super::App;
use crate::ui;
use cgeocad_plugin_host::IncludeState;
use cgeocad_session::plugin_report::has_plugins;
use cgeocad_session::plugins as sp;
use eframe::egui::{self, RichText};
use std::time::Instant;

impl App {
    /// The include notices and the offers of plugins that the model can use.
    pub(super) fn plugin_notices(&mut self, ui: &mut egui::Ui) {
        let mut cards: Vec<(String, String, bool)> = Vec::new();
        for n in &self.plugins.notices {
            match n {
                IncludeState::NotIncluded { id, notice, .. } => {
                    cards.push((id.clone(), notice.clone(), true));
                }
                IncludeState::OtherVersion { id, wanted, have } => cards.push((
                    id.clone(),
                    format!("The model wants {id} {wanted}. CgeoCAD has {have}. Include {have}?"),
                    true,
                )),
                IncludeState::Unknown { name } => cards.push((
                    name.clone(),
                    format!("The model uses the library {name}. CgeoCAD has no plugin for it."),
                    false,
                )),
                IncludeState::Included { .. } => {}
            }
        }
        cards.extend(self.plugin_offers());
        let mut include = None;
        let mut dismiss = None;
        for (id, text, can) in cards {
            if self.plugins.dismissed.contains(&id) {
                continue;
            }
            ui::card(ui, |ui| {
                ui.label(RichText::new("Plugin").strong());
                ui.label(&text);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if can
                            && ui
                                .add(ui::primary("Include"))
                                .on_hover_text("Write the plugin to the data of the model")
                                .clicked()
                        {
                            include = Some(id.clone());
                        }
                        if ui.add(ui::ghost("Not now", false)).clicked() {
                            dismiss = Some(id.clone());
                        }
                    });
                });
            });
            ui.add_space(4.0);
        }
        if let Some(id) = dismiss {
            self.plugins.dismissed.push(id);
        }
        if let Some(id) = include {
            self.include_plugin(&id);
        }
    }

    /// Offers of plugins without a SCAD library: sheet cutting for a model
    /// with sheet parts, the price list for a model with parts to buy.
    fn plugin_offers(&self) -> Vec<(String, String, bool)> {
        let mut out = Vec::new();
        let Some(m) = &self.marks else { return out };
        let host = &self.plugins.host;
        let included = |id: &str| host.included().contains_key(id);
        let offer = |id: &str, why: &str| {
            let p = host.registry().get(id)?;
            let v = cgeocad_plugin_host::short_version(&p.manifest.version);
            Some((
                id.to_string(),
                format!("{why} Include {} {v}?", p.manifest.name),
                true,
            ))
        };
        let facts = &m.marks.report.model.facts;
        if !included("sheet-cut") && facts.iter().any(|f| f.kind == "sheet") {
            out.extend(offer(
                "sheet-cut",
                "This model has sheet parts. Sheet cutting makes a sheet plan and panel drawings.",
            ));
        }
        let list = self.shown_list().unwrap_or_default();
        let buy = list
            .rows
            .iter()
            .any(|r| r.make == cgeocad_parts_list::Make::Buy);
        if !included("price-list") && buy && has_plugins(host) {
            out.extend(offer(
                "price-list",
                "This model has parts to buy. The price list gives their prices and totals.",
            ));
        }
        out
    }

    /// Includes a plugin on a click: writes `plugins` of the data of the model, then
    /// builds again with its library.
    pub(super) fn include_plugin(&mut self, id: &str) {
        let included = (self.work_place().map_err(anyhow::Error::msg))
            .and_then(|place| sp::include(&self.plugins.host, &place, &self.def, id));
        match included {
            Ok(_) => {
                self.load_def();
                self.start_render();
                let name = self.plugin_name(id);
                self.toast = Some((format!("Included {name}"), Instant::now()));
            }
            Err(e) => {
                self.toast = Some((format!("Cannot include {id}: {e:#}"), Instant::now()));
            }
        }
    }

    fn plugin_name(&self, id: &str) -> String {
        self.plugins
            .host
            .registry()
            .get(id)
            .map_or_else(|| id.to_string(), |p| p.manifest.name.clone())
    }
}
