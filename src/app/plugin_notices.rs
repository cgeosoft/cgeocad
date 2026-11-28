//! The include notice of the plugins that a model uses, and
//! the offers of the plugins without a SCAD library. Opening a file never
//! includes a plugin: only a click of the user does.
//!
//! The include notices show above each tab of the panel at the left, and
//! the 3D view shows the plugin that a model needs when the model does not
//! build. The offers show in the Parameters tab.

use super::App;
use crate::ui;
use cgeocad_plugin_host::IncludeState;
use cgeocad_session::plugin_report::has_plugins;
use cgeocad_session::plugins as sp;
use eframe::egui::{self, RichText};
use std::time::Instant;

/// A notice card: the plugin id, the text, and true when Include is
/// possible.
type Card = (String, String, bool);

/// The id of the first plugin that the model uses and that its data does
/// not include: a model with such a plugin does not build.
pub(super) fn missing_plugin(notices: &[IncludeState]) -> Option<&str> {
    notices.iter().find_map(|n| match n {
        IncludeState::NotIncluded { id, .. } | IncludeState::OtherVersion { id, .. } => {
            Some(id.as_str())
        }
        IncludeState::Included { .. } | IncludeState::Unknown { .. } => None,
    })
}

/// The cards of the plugins that the model uses and does not include.
fn needed_cards(notices: &[IncludeState]) -> Vec<Card> {
    let mut cards = Vec::new();
    for n in notices {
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
    cards
}

impl App {
    /// The include notices of the plugins that the model uses. They show
    /// above each tab of the panel at the left: without these plugins the
    /// model does not build.
    pub(super) fn needed_notices(&mut self, ui: &mut egui::Ui) {
        let cards = needed_cards(&self.plugins.notices);
        self.notice_cards(ui, cards);
    }

    /// True while an include notice shows above the tabs.
    pub(super) fn needed_notices_wait(&self) -> bool {
        (needed_cards(&self.plugins.notices).iter())
            .any(|(id, _, _)| !self.plugins.dismissed.contains(id))
    }

    /// The offers of plugins that the model can use. They show in the
    /// Parameters tab.
    pub(super) fn offer_notices(&mut self, ui: &mut egui::Ui) {
        let cards = self.plugin_offers();
        self.notice_cards(ui, cards);
    }

    /// True while an offer waits in the Parameters tab.
    pub(super) fn offers_wait(&self) -> bool {
        (self.plugin_offers().iter()).any(|(id, _, _)| !self.plugins.dismissed.contains(id))
    }

    /// The name of the plugin that the model needs to build, when its data
    /// does not include it.
    pub(super) fn needed_plugin(&self) -> Option<(String, String)> {
        self.file.as_ref()?;
        let id = missing_plugin(&self.plugins.notices)?;
        Some((id.to_string(), self.plugin_name(id)))
    }

    fn notice_cards(&mut self, ui: &mut egui::Ui, cards: Vec<Card>) {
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

    /// In the middle of the empty 3D view `rect`: the plugin `name` that
    /// the model needs, with Include. The text of OpenSCAD stays in the
    /// console.
    pub(super) fn view_plugin_notice(
        &mut self,
        ctx: &egui::Context,
        rect: egui::Rect,
        id: &str,
        name: &str,
    ) {
        let mut include = false;
        egui::Area::new(egui::Id::unique("view_plugin_notice"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::CENTER_CENTER)
            .fixed_pos(rect.center())
            .constrain_to(rect)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(ui::glass())
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 14.0;
                            let text = format!("This model needs the plugin {name}.");
                            ui.label(RichText::new(text).size(15.0));
                            include = ui
                                .add(ui::primary("Include"))
                                .on_hover_text("Write the plugin to the data of the model")
                                .clicked();
                        });
                    });
            });
        if include {
            self.include_plugin(id);
        }
    }

    /// Offers of plugins without a SCAD library: sheet cutting for a model
    /// with sheet parts, the price list for a model with parts to buy.
    fn plugin_offers(&self) -> Vec<Card> {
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

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/plugin_notices.rs"]
mod tests;
