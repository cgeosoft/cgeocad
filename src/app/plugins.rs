//! The plugins in the window (PLAN.md, section 7 and 13): the include
//! notice, the facts after each build, the tabs and cards of the included
//! plugins, and the requests of their panels.
//!
//! A model without plugins and without marks looks as in CoCAD 0.8.0: no
//! new tab, no new menu, no notice.

use super::App;
use super::plugin_tabs::{PluginPanels, plugin_tabs};
use crate::ui;
use cocad_plugin_host::{IncludeState, PluginHost};
use cocad_session::plugin_report::{has_plugins, merged_checks, merged_list};
use cocad_session::plugins::{self as sp, ShapeMeshes};
use cocad_session::prices::ModelStore;
use eframe::egui::{self, RichText};
use serde_json::json;
use std::path::PathBuf;
use std::time::Instant;

/// The plugin state of the window.
pub(super) struct Plugins {
    pub host: PluginHost,
    pub panels: PluginPanels,
    shapes: ShapeMeshes,
    /// The store of the open model, with the price books.
    pub store: Option<ModelStore>,
    /// The model of `store`.
    store_for: Option<PathBuf>,
    /// The book revision that the analysis of the price list saw.
    book_rev: u64,
    /// The selected plugin tab: plugin id and tab id. `None`: a tab of `Mode`.
    pub tab: Option<(String, String)>,
    /// The notices of the open model.
    notices: Vec<IncludeState>,
    /// The offers that the user closed with "Not now", by plugin id.
    dismissed: Vec<String>,
    /// The fact of the part that the last `pick` sent.
    picked: Option<u32>,
}

impl Default for Plugins {
    fn default() -> Self {
        let shapes = ShapeMeshes::default();
        Plugins {
            host: sp::new_host(&shapes),
            panels: PluginPanels::default(),
            shapes,
            store: None,
            store_for: None,
            book_rev: 0,
            tab: None,
            notices: Vec::new(),
            dismissed: Vec::new(),
            picked: None,
        }
    }
}


/// One tab of the tab strip: a tab of `Mode` or a plugin tab.
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Mode(super::Mode),
    Plugin(usize),
}

impl App {
    /// The model file of the open definition.
    fn plugin_model(&self) -> PathBuf {
        self.file
            .clone()
            .unwrap_or_else(|| self.def_file.with_extension("scad"))
    }

    /// Gives the host the plugins, the settings and the store of the open
    /// model. Called after each read of the definition.
    pub(super) fn plugins_open(&mut self) {
        let model = self.plugin_model();
        let p = &mut self.plugins;
        if p.store_for.as_deref() != Some(model.as_path()) {
            p.store = Some(sp::open(&mut p.host, &model, &self.def));
            p.store_for = Some(model.clone());
            p.dismissed.clear();
            p.tab = None;
            p.picked = None;
        } else {
            sp::configure(&mut p.host, &self.def);
        }
        let source = std::fs::read_to_string(&model).unwrap_or_default();
        p.notices = sp::notices(&source, &p.host);
        // A tab of a plugin that the model no longer includes goes away.
        if let Some((id, _)) = &p.tab
            && !p.host.active().contains(id)
        {
            p.tab = None;
        }
        p.panels.refresh();
    }

    /// The definition for a build: with the settings of the plugins.
    pub(super) fn plugins_def(&mut self) -> cocad_params::definition::Definition {
        sp::with_settings(&mut self.plugins.host, &self.def)
    }

    /// Gives the facts of the new build to the plugins.
    pub(super) fn plugins_after_build(&mut self) {
        let p = &mut self.plugins;
        match &self.marks {
            Some(m) => {
                let r = &m.marks.report;
                *p.shapes.lock().unwrap_or_else(|e| e.into_inner()) = m.marks.sheets.clone();
                p.host.update(sp::input(&r.model, &r.sizes, &r.checks));
            }
            None => {
                p.host.update(Default::default());
            }
        }
        p.panels.refresh();
    }

    /// True when the Parts list and the Checks come from the plugins.
    fn plugins_merge(&self) -> bool {
        has_plugins(&self.plugins.host) && self.marks.is_some()
    }

    /// The parts list that the window shows: the merged rows of the
    /// plugins, else the rows of the core.
    pub(super) fn shown_list(&self) -> Option<cocad_session::marked::PartsList> {
        let m = self.marks.as_ref()?;
        Some(if self.plugins_merge() {
            merged_list(&self.plugins.host)
        } else {
            m.marks.report.list.clone()
        })
    }

    /// The checks that the window shows.
    pub(super) fn shown_checks(&self) -> Vec<cocad_model_tree::Finding> {
        match &self.marks {
            Some(_) if self.plugins_merge() => merged_checks(&self.plugins.host),
            Some(m) => m.marks.report.checks.clone(),
            None => Vec::new(),
        }
    }

    /// Each frame: a click on a part goes to the panels, and a change of a
    /// price book gives a new analysis of the price list.
    pub(super) fn plugins_frame(&mut self, ctx: &egui::Context) {
        if !has_plugins(&self.plugins.host) {
            return;
        }
        let fact = self.selected_fact();
        if fact != self.plugins.picked {
            self.plugins.picked = fact;
            if let Some(f) = fact {
                let p = &mut self.plugins;
                p.panels.pick(&mut p.host, f);
            }
        }
        let rev = self.plugins.store.as_ref().map_or(0, |s| s.revision());
        if rev != self.plugins.book_rev {
            self.plugins.book_rev = rev;
            self.plugins.host.restart("price-list");
            self.plugins.panels.refresh();
        }
        let p = &mut self.plugins;
        p.panels.show_windows(ctx, &mut p.host);
        for r in p.panels.take_requests() {
            self.plugin_request(r);
        }
    }

    /// The tab strip: the tabs of `Mode`, then the tabs of the included
    /// plugins.
    pub(super) fn side_tabs(&mut self, ui: &mut egui::Ui) {
        let extra = plugin_tabs(&self.plugins.host);
        let mut tabs: Vec<(Tab, &str, Option<usize>)> = super::Mode::ALL
            .iter()
            .map(|m| (Tab::Mode(*m), m.label(), m.key().map(|(_, at)| at)))
            .collect();
        tabs.extend(
            extra
                .iter()
                .enumerate()
                .map(|(i, t)| (Tab::Plugin(i), t.2.as_str(), None)),
        );
        let mut tab = match &self.plugins.tab {
            Some(t) => extra
                .iter()
                .position(|e| e.0 == t.0 && e.1 == t.1)
                .map_or(Tab::Mode(self.mode), Tab::Plugin),
            None => Tab::Mode(self.mode),
        };
        // More than four tabs do not fit in one row: the plugin tabs get a
        // second row.
        let changed = if tabs.len() > 4 {
            let rest = tabs.split_off(super::Mode::ALL.len());
            let a = ui::tabs(ui, &mut tab, &tabs);
            ui.add_space(4.0);
            let b = ui.push_id("plugin-tabs", |ui| ui::tabs(ui, &mut tab, &rest)).inner;
            a || b
        } else {
            ui::tabs(ui, &mut tab, &tabs)
        };
        if changed {
            match tab {
                Tab::Mode(m) => {
                    self.plugins.tab = None;
                    self.set_mode(m);
                }
                Tab::Plugin(i) => {
                    if self.mode != super::Mode::Model {
                        self.set_mode(super::Mode::Model);
                    }
                    self.plugins.tab = extra.get(i).map(|t| (t.0.clone(), t.1.clone()));
                }
            }
        }
    }

    /// Draws the selected plugin tab.
    pub(super) fn plugin_tab_panel(&mut self, ui: &mut egui::Ui) {
        let Some((plugin, tab)) = self.plugins.tab.clone() else {
            return;
        };
        ui::scroll(ui, ui::PANEL_PAD, |ui| {
            if plugin == "price-list" {
                self.price_undo_row(ui);
            }
            let p = &mut self.plugins;
            p.panels.show(ui, &mut p.host, &plugin, &tab);
        });
    }

    /// The Undo button of the Prices tab: it writes back the text of the
    /// price book before the last accepted change. CoCAD has no undo for
    /// other changes yet.
    fn price_undo_row(&mut self, ui: &mut egui::Ui) {
        let Some(store) = self.plugins.store.clone() else {
            return;
        };
        let Some(u) = store.undo() else { return };
        let name = u.path.display().to_string();
        let mut undo = false;
        ui.horizontal(|ui| {
            ui.label(ui::dim("Last change of the price book"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                undo = ui
                    .add(ui::ghost("Undo", false))
                    .on_hover_text(format!("Write back the old text of {name}"))
                    .clicked();
            });
        });
        ui.add_space(6.0);
        if undo {
            let text = match store.apply_undo() {
                Ok(p) => format!("The old text of {} is back", p.display()),
                Err(e) => format!("Cannot undo: {e}"),
            };
            self.toast = Some((text, Instant::now()));
        }
    }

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
                    format!(
                        "The model wants {id} {wanted}. CoCAD has {have}. Include {have}?"
                    ),
                    true,
                )),
                IncludeState::Unknown { name } => cards.push((
                    name.clone(),
                    format!("The model uses the library {name}. CoCAD has no plugin for it."),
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
                                .on_hover_text("Write the plugin to the .yml file of the model")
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
            let v = cocad_plugin_host::short_version(&p.manifest.version);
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
            .any(|r| r.make == cocad_parts_list::Make::Buy);
        if !included("price-list") && buy && has_plugins(host) {
            out.extend(offer(
                "price-list",
                "This model has parts to buy. The price list gives their prices and totals.",
            ));
        }
        out
    }

    /// Includes a plugin on a click: writes `plugins:` of the `.yml`, then
    /// builds again with its library.
    pub(super) fn include_plugin(&mut self, id: &str) {
        match sp::include(&self.plugins.host, &self.def_file, &self.def, id) {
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

    /// The cards of the included plugins (the Cabinet card), below the
    /// Unit card. The card gets the unit of the selected part.
    pub(super) fn plugin_cards(&mut self, ui: &mut egui::Ui) {
        let Some(m) = &self.marks else { return };
        let unit = self.shown_unit();
        let mut cards = Vec::new();
        for id in self.plugins.host.active() {
            let Some(p) = self.plugins.host.registry().get(&id) else {
                continue;
            };
            let prefix = format!("{id}/");
            if !m.marks.report.model.facts.iter().any(|f| f.kind.starts_with(&prefix)) {
                continue;
            }
            for c in &p.manifest.cards {
                cards.push((id.clone(), c.id.clone(), c.title.clone()));
            }
        }
        for (plugin, card, title) in cards {
            if let Some(u) = &unit {
                self.plugins.panels.set_state(&plugin, &card, "unit", json!(u));
            }
            ui::card(ui, |ui| {
                if !self.card_head(ui, &title, "") {
                    return;
                }
                let p = &mut self.plugins;
                p.panels.show(ui, &mut p.host, &plugin, &card);
            });
            ui.add_space(4.0);
        }
    }

}
