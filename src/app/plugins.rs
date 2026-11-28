//! The plugins in the window: the include
//! notice, the facts after each build, the tabs and cards of the included
//! plugins, and the requests of their panels.
//!
//! A model without plugins and without marks looks as in version 0.8.0: no
//! new tab, no new menu, no notice.

use super::App;
use super::plugin_tabs::PluginPanels;
use super::tabs;
use crate::ui;
use cgeocad_plugin_host::{IncludeState, PluginHost};
use cgeocad_session::plugin_report::{has_plugins, merged_checks, merged_list};
use cgeocad_session::plugins::{self as sp, ShapeMeshes};
use cgeocad_session::prices::ModelStore;
use cgeocad_session::project_needs::Need;
use eframe::egui;
use serde_json::json;
use std::collections::BTreeSet;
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
    /// The notices of the open model.
    pub notices: Vec<IncludeState>,
    /// The plugins that the models of the project use and do not include.
    pub needs: Vec<Need>,
    /// The plugins in the data of the models of the project. Their tabs
    /// stay in the strip when the selected object does not use them.
    pub project_ids: Vec<String>,
    /// The project of the open plugin tab.
    tabs_for: Option<PathBuf>,
    /// The offers that the user closed with "Not now", by plugin id.
    pub dismissed: Vec<String>,
    /// The fact of the part that the last `pick` sent.
    picked: Option<u32>,
    /// For each plugin that the model uses: its name and the names of the
    /// values that go into its modules. The parameter groups show the name.
    pub feeds: Vec<(String, BTreeSet<String>)>,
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
            notices: Vec::new(),
            needs: Vec::new(),
            project_ids: Vec::new(),
            tabs_for: None,
            dismissed: Vec::new(),
            picked: None,
            feeds: Vec::new(),
        }
    }
}

/// A click in the tab strip: a tab of the registry, by id, or the console.
enum Pick {
    Tab(String),
    Console,
}

impl App {
    /// The model file of the open definition.
    fn plugin_model(&self) -> PathBuf {
        self.file
            .clone()
            .unwrap_or_else(|| PathBuf::from(&self.def_place.model))
    }

    /// Gives the host the plugins, the settings and the store of the open
    /// model. Called after each read of the definition.
    pub(super) fn plugins_open(&mut self) {
        let model = self.plugin_model();
        let p = &mut self.plugins;
        let new_model = p.store_for.as_deref() != Some(model.as_path());
        if new_model {
            p.store = Some(sp::open(&mut p.host, &model, &self.def));
            p.store_for = Some(model.clone());
            p.dismissed.clear();
            p.picked = None;
        } else {
            sp::configure(&mut p.host, &self.def);
        }
        let source = std::fs::read_to_string(&model).unwrap_or_default();
        p.notices = sp::notices(&source, &p.host);
        p.feeds = plugin_feeds(&source, &p.host);
        p.panels.refresh();
        // The plugins of all models of the project: the window asks for
        // them one time, and their tabs stay in the strip.
        let project = self.project.as_ref();
        p.needs = project.map_or_else(Vec::new, |s| s.plugin_needs(p.host.registry()));
        p.project_ids = project.map_or_else(Vec::new, |s| s.model_plugins());
        let file = project.and_then(|s| s.file().map(|f| f.to_path_buf()));
        let new_project = p.tabs_for != file;
        p.tabs_for = file;
        // A plugin tab closes when another project opens, or when no model
        // of the project includes its plugin. It stays open for another
        // object of the same project. The saved tab of the model comes
        // after this (`restore_panels`).
        let gone = !self.tabs().iter().any(|e| e.id == self.tab);
        if gone || (new_project && !tabs::is_standard(&self.tab)) {
            self.tab = tabs::MODEL.to_string();
        }
    }

    /// The definition for a build: with the settings of the plugins.
    pub(super) fn plugins_def(&mut self) -> cgeocad_params::definition::Definition {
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
    pub(super) fn shown_list(&self) -> Option<cgeocad_session::marked::PartsList> {
        let m = self.marks.as_ref()?;
        Some(if self.plugins_merge() {
            merged_list(&self.plugins.host)
        } else {
            m.marks.report.list.clone()
        })
    }

    /// The checks that the window shows.
    pub(super) fn shown_checks(&self) -> Vec<cgeocad_model_tree::Finding> {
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

    /// The tab strip at the right edge of the window: the tabs of the
    /// registry (`tabs.rs`), and the console at the bottom. The tabs show
    /// only an icon. The tooltip gives the name.
    pub(super) fn side_tabs(&mut self, ui: &mut egui::Ui) {
        let all = self.tabs();
        // The tab of a plugin that the model does not include closes. Both
        // tabs show the model: no event and no fit.
        if !all.iter().any(|e| e.id == self.tab) {
            self.tab = tabs::MODEL.to_string();
        }
        let shown = self.shown_tab().map(str::to_string);
        let mut picked = None;
        ui.spacing_mut().item_spacing.y = 6.0;
        let mut line = false;
        for e in &all {
            if !e.standard && !line {
                // A short line between the standard tabs and the plugin tabs.
                line = true;
                let size = egui::vec2(ui.available_width(), 1.0);
                let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                ui.painter().hline(
                    r.x_range().shrink(6.0),
                    r.center().y,
                    egui::Stroke::new(1.0_f32, ui::c().line),
                );
            }
            let selected = shown.as_deref() == Some(e.id.as_str());
            // A tab of a plugin that only another object of the project
            // uses says so.
            let tip = match &e.owner {
                tabs::Owner::Plugin(p) if !self.plugin_active(p) => {
                    format!("{}: not used by {}", e.tooltip(), self.object_label())
                }
                _ => e.tooltip(),
            };
            let label = self.strip_names.then_some(e.label.as_str());
            if ui::strip_tab(ui, e.icon, &tip, label, selected).clicked() {
                picked = Some(Pick::Tab(e.id.clone()));
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            let label = self.strip_names.then_some("Console");
            let console =
                ui::strip_tab(ui, ui::Icon::Console, "OpenSCAD console", label, self.show_log);
            if console.clicked() {
                picked = Some(Pick::Console);
            }
        });
        match picked {
            Some(Pick::Tab(id)) => self.open_tab(&id),
            Some(Pick::Console) => {
                self.show_log = true;
                self.side_dock.set_open(true);
            }
            None => {}
        }
    }

    /// The console tab: the problems of the definition and the output of
    /// OpenSCAD.
    pub(super) fn console_panel(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(ui::PANEL_PAD, 0))
            .show(ui, |ui| ui::section(ui, "OpenSCAD output"));
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin {
                        left: ui::PANEL_PAD,
                        right: ui::PANEL_PAD,
                        top: 0,
                        bottom: ui::PANEL_PAD,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        // Problems of the definition come first.
                        for n in &self.def_notes {
                            ui.label(egui::RichText::new(format!("WARNING: {n}")).monospace());
                        }
                        let text = if self.log.is_empty() {
                            "No OpenSCAD output yet. The output of a build shows here."
                        } else {
                            &self.log
                        };
                        ui.label(egui::RichText::new(text).monospace().color(ui::c().dim));
                    });
            });
    }

    /// Draws tab `tab` of plugin `plugin`.
    pub(super) fn plugin_tab_panel(&mut self, ui: &mut egui::Ui, plugin: &str, tab: &str) {
        if !self.plugin_active(plugin) {
            // The tab of a plugin of another object of the project.
            let name = self.plugin_name(plugin);
            let text = format!(
                "{} does not use the plugin {name}. Select an object that uses it.",
                self.object_label()
            );
            ui::scroll(ui, ui::PANEL_PAD, |ui| {
                ui::card(ui, |ui| ui.add(egui::Label::new(ui::dim(text)).wrap()));
            });
            return;
        }
        ui::scroll(ui, ui::PANEL_PAD, |ui| {
            if plugin == "price-list" {
                self.price_undo_row(ui);
            }
            let p = &mut self.plugins;
            p.panels.show(ui, &mut p.host, plugin, tab);
        });
    }

    /// True when the selected object includes the plugin `id`.
    fn plugin_active(&self, id: &str) -> bool {
        self.plugins.host.active().iter().any(|a| a == id)
    }

    /// The Undo button of the Prices tab: it writes back the text of the
    /// price book before the last accepted change. The price books are not
    /// in the project, so Edit > Undo does not change them.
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
                    .add(ui::secondary("Undo"))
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
            if !m
                .marks
                .report
                .model
                .facts
                .iter()
                .any(|f| f.kind.starts_with(&prefix))
            {
                continue;
            }
            for c in &p.manifest.cards {
                cards.push((id.clone(), c.id.clone()));
            }
        }
        // The plugin draws its own card with its title.
        for (plugin, card) in cards {
            if let Some(u) = &unit {
                self.plugins
                    .panels
                    .set_state(&plugin, &card, "unit", json!(u));
            }
            let p = &mut self.plugins;
            p.panels.show(ui, &mut p.host, &plugin, &card);
            ui.add_space(4.0);
        }
    }
}

/// For each plugin of the registry with SCAD modules that the source calls:
/// the plugin name and the names of the values that go into its modules.
pub(super) fn plugin_feeds(source: &str, host: &PluginHost) -> Vec<(String, BTreeSet<String>)> {
    let mut plugins: Vec<(&str, &str, &str)> = Vec::new();
    for p in host.registry().packages() {
        let m = &p.manifest;
        if let Some(scad) = m.scad.as_ref().filter(|s| !s.prefix.is_empty())
            && source.contains(scad.prefix.as_str())
            && !plugins.iter().any(|(id, _, _)| *id == m.id)
        {
            plugins.push((&m.id, &m.name, &scad.prefix));
        }
    }
    let prefixes: Vec<&str> = plugins.iter().map(|p| p.2).collect();
    let feeds = cgeocad_params::flow::feeds(source, &prefixes);
    plugins
        .into_iter()
        .zip(feeds)
        .filter(|(_, names)| !names.is_empty())
        .map(|((_, name, _), names)| (name.to_string(), names))
        .collect()
}
