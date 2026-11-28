//! The include notice of the plugins that the models of a project use, and
//! the offers of the plugins without a SCAD library. Opening a file never
//! includes a plugin: only a click of the user does.
//!
//! The window asks one time for a project: one notice names the plugins of
//! all its models, and one click includes them. The notice shows above
//! each tab of the panel at the left, and the 3D view shows it when the
//! selected model does not build. The offers show in the Parameters tab,
//! as rows of one card.

use super::App;
use crate::ui;
use cgeocad_plugin_host::IncludeState;
use cgeocad_session::plugin_report::has_plugins;
use cgeocad_session::plugins as sp;
use cgeocad_session::project_needs::{Need, include_needs};
use eframe::egui::{self, RichText};
use std::time::Instant;

/// The key of the notice of a project in the list of closed notices.
const PROJECT_KEY: &str = "project";

/// A notice card: the key in the list of closed notices and the text.
type Card = (String, String);

/// The question of the include notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ask {
    /// The key in the list of closed notices.
    key: String,
    /// The text of the notice in the panel.
    text: String,
    /// The text in the 3D view.
    view: String,
    /// The label of the button.
    button: &'static str,
    /// One line for each model and plugin, for the tooltip of the button.
    detail: String,
}

/// An offer of a plugin that the model can use.
struct Offer {
    id: String,
    name: String,
    why: &'static str,
}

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

/// The cards of the libraries that the model uses and that have no plugin.
fn unknown_cards(notices: &[IncludeState]) -> Vec<Card> {
    (notices.iter())
        .filter_map(|n| match n {
            IncludeState::Unknown { name } => Some((
                name.clone(),
                format!("The model uses the library {name}. CgeoCAD has no plugin for it."),
            )),
            _ => None,
        })
        .collect()
}

/// `list` as text: "A", "A and B", "A, B and C". Each name shows one time.
fn names(list: &[String]) -> String {
    let mut unique: Vec<&str> = Vec::new();
    for n in list {
        if !unique.contains(&n.as_str()) {
            unique.push(n);
        }
    }
    match unique.as_slice() {
        [] => String::new(),
        [one] => one.to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The question for the plugins `needs` of the project. `model` is the
/// key of the selected model and `notices` are its notices. `name_of`
/// gives the name of a plugin. One plugin of the selected model keeps the
/// notice of the host. More plugins, or a plugin of another model, give
/// one question for the project.
fn ask(
    needs: &[Need],
    model: &str,
    notices: &[IncludeState],
    name_of: impl Fn(&str) -> String,
) -> Option<Ask> {
    let first = needs.first()?;
    let plugins: Vec<String> = needs.iter().map(|n| name_of(&n.plugin)).collect();
    let detail: Vec<String> = (needs.iter().zip(&plugins))
        .map(|(n, name)| format!("{}: {name}", n.label))
        .collect();
    let detail = detail.join("\n");
    if needs.len() == 1 && first.model == model {
        let id = &first.plugin;
        let name = &plugins[0];
        let text = notices.iter().find_map(|n| match n {
            IncludeState::NotIncluded { id: i, notice, .. } if i == id => Some(notice.clone()),
            IncludeState::OtherVersion {
                id: i,
                wanted,
                have,
            } if i == id => Some(format!(
                "The model wants {name} {wanted}. CgeoCAD has {have}. Include {have}?"
            )),
            _ => None,
        });
        return Some(Ask {
            key: id.clone(),
            text: text.unwrap_or_else(|| format!("This model uses {name}. Include it?")),
            view: format!("This model needs the plugin {name}."),
            button: "Include",
            detail,
        });
    }
    let list = names(&plugins);
    let many = list != plugins[0];
    let (word, it) = if many {
        ("plugins", "them")
    } else {
        ("plugin", "it")
    };
    Some(Ask {
        key: PROJECT_KEY.to_string(),
        text: format!("This project uses the {word} {list}. Include {it}?"),
        view: format!("This project needs the {word} {list}."),
        button: if needs.len() > 1 {
            "Include all"
        } else {
            "Include"
        },
        detail,
    })
}

impl App {
    /// The question for the plugins that the models of the project use and
    /// do not include.
    fn plugin_ask(&self) -> Option<Ask> {
        let p = &self.plugins;
        ask(&p.needs, &self.def_place.model, &p.notices, |id| {
            self.plugin_name(id)
        })
    }

    /// The include notice of the project and the notes of libraries
    /// without a plugin. They show above each tab of the panel at the
    /// left: without these plugins a model does not build.
    pub(super) fn needed_notices(&mut self, ui: &mut egui::Ui) {
        let closed = |key: &str| self.plugins.dismissed.iter().any(|d| d == key);
        let ask = self.plugin_ask().filter(|a| !closed(&a.key));
        let notes: Vec<Card> = (unknown_cards(&self.plugins.notices).into_iter())
            .filter(|(key, _)| !closed(key))
            .collect();
        let mut include = false;
        let mut dismiss = None;
        if let Some(a) = &ask {
            ui::card(ui, |ui| {
                ui.label(RichText::new("Plugins").strong());
                ui.label(&a.text);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        include = ui
                            .add(ui::primary(a.button))
                            .on_hover_text(include_tip(a))
                            .clicked();
                        if ui.add(ui::ghost("Not now", false)).clicked() {
                            dismiss = Some(a.key.clone());
                        }
                    });
                });
            });
            ui.add_space(4.0);
        }
        for (key, text) in notes {
            ui::card(ui, |ui| {
                ui.label(RichText::new("Plugin").strong());
                ui.label(&text);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(ui::ghost("Not now", false)).clicked() {
                            dismiss = Some(key.clone());
                        }
                    });
                });
            });
            ui.add_space(4.0);
        }
        if let Some(key) = dismiss {
            self.plugins.dismissed.push(key);
        }
        if include {
            self.include_needed();
        }
    }

    /// True while a notice shows above the tabs.
    pub(super) fn needed_notices_wait(&self) -> bool {
        let closed = |key: &str| self.plugins.dismissed.iter().any(|d| d == key);
        self.plugin_ask().is_some_and(|a| !closed(&a.key))
            || (unknown_cards(&self.plugins.notices).iter()).any(|(key, _)| !closed(key))
    }

    /// The name of the plugin that the selected model needs to build, when
    /// its data does not include it.
    pub(super) fn needed_plugin(&self) -> Option<(String, String)> {
        self.file.as_ref()?;
        let id = missing_plugin(&self.plugins.notices)?;
        Some((id.to_string(), self.plugin_name(id)))
    }

    /// In the middle of the empty 3D view `rect`: the plugins that the
    /// project needs, with the include button. The text of OpenSCAD stays
    /// in the console.
    pub(super) fn view_plugin_notice(&mut self, ctx: &egui::Context, rect: egui::Rect) {
        let Some(a) = self.plugin_ask() else { return };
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
                            ui.label(RichText::new(&a.view).size(15.0));
                            include = ui
                                .add(ui::primary(a.button))
                                .on_hover_text(include_tip(&a))
                                .clicked();
                        });
                    });
            });
        if include {
            self.include_needed();
        }
    }

    /// The offers of plugins that the model can use: one card with a row
    /// for each plugin. They show in the Parameters tab.
    pub(super) fn offer_notices(&mut self, ui: &mut egui::Ui) {
        let offers: Vec<Offer> = (self.plugin_offers().into_iter())
            .filter(|o| !self.plugins.dismissed.contains(&o.id))
            .collect();
        if offers.is_empty() {
            return;
        }
        let mut include = None;
        let mut dismiss = false;
        let rtl = egui::Layout::right_to_left(egui::Align::Center);
        ui::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Plugins for this model").strong());
                ui.with_layout(rtl, |ui| {
                    dismiss = ui
                        .add(ui::ghost("Not now", false))
                        .on_hover_text("Hide these offers until you open the model again")
                        .clicked();
                });
            });
            for o in &offers {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.with_layout(rtl, |ui| {
                        if ui
                            .add(ui::ghost("Include", false))
                            .on_hover_text("Write the plugin to the data of the model")
                            .clicked()
                        {
                            include = Some(o.id.clone());
                        }
                        let ltr = egui::Layout::left_to_right(egui::Align::Center);
                        ui.with_layout(ltr, |ui| ui.label(&o.name));
                    });
                });
                ui.add(egui::Label::new(ui::dim(o.why).size(12.5)).wrap());
            }
        });
        ui.add_space(4.0);
        if dismiss {
            let ids = offers.into_iter().map(|o| o.id);
            self.plugins.dismissed.extend(ids);
        }
        if let Some(id) = include {
            self.include_plugin(&id);
        }
    }

    /// True while an offer waits in the Parameters tab.
    pub(super) fn offers_wait(&self) -> bool {
        (self.plugin_offers().iter()).any(|o| !self.plugins.dismissed.contains(&o.id))
    }

    /// Offers of plugins without a SCAD library: sheet cutting for a model
    /// with sheet parts, the price list for a model with parts to buy.
    fn plugin_offers(&self) -> Vec<Offer> {
        let mut out = Vec::new();
        let Some(m) = &self.marks else { return out };
        let host = &self.plugins.host;
        let included = |id: &str| host.included().contains_key(id);
        let offer = |id: &str, why: &'static str| {
            let p = host.registry().get(id)?;
            Some(Offer {
                id: id.to_string(),
                name: p.manifest.name.clone(),
                why,
            })
        };
        let facts = &m.marks.report.model.facts;
        if !included("sheet-cut") && facts.iter().any(|f| f.kind == "sheet") {
            out.extend(offer(
                "sheet-cut",
                "A sheet plan and panel drawings for the sheet parts.",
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
                "The prices and the totals of the parts to buy.",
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

    /// Includes on a click all plugins that the models of the project use:
    /// writes `plugins` of the data of each model, then builds again.
    pub(super) fn include_needed(&mut self) {
        let needs = self.plugins.needs.clone();
        if needs.is_empty() {
            return;
        }
        let ids: Vec<String> = needs.iter().map(|n| self.plugin_name(&n.plugin)).collect();
        let done = (self.work_place().map_err(anyhow::Error::msg))
            .and_then(|place| include_needs(&self.plugins.host, &place.project, &needs));
        match done {
            Ok(()) => {
                self.load_def();
                if self.file.is_some() {
                    self.start_render();
                }
                self.toast = Some((format!("Included {}", names(&ids)), Instant::now()));
            }
            Err(e) => {
                let text = format!("Cannot include the plugins: {e:#}");
                self.toast = Some((text, Instant::now()));
            }
        }
    }

    pub(super) fn plugin_name(&self, id: &str) -> String {
        self.plugins
            .host
            .registry()
            .get(id)
            .map_or_else(|| id.to_string(), |p| p.manifest.name.clone())
    }
}

/// The tooltip of the include button: what the click writes.
fn include_tip(a: &Ask) -> String {
    format!(
        "Write the plugins to the data of the models:\n{}",
        a.detail
    )
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/plugin_notices.rs"]
mod tests;
