//! The plugins in the window: the include
//! notice, the facts after each build, the tabs and cards of the included
//! plugins, and the requests of their panels.
//!
//! A model without plugins and without marks looks as in version 0.8.0: no
//! new tab, no new menu, no notice.

use super::App;
use super::plugin_tabs::{PluginPanels, plugin_tabs};
use crate::ui;
use cgeocad_plugin_host::{IncludeState, PluginHost};
use cgeocad_session::plugin_report::{has_plugins, merged_checks, merged_list};
use cgeocad_session::plugins::{self as sp, ShapeMeshes};
use cgeocad_session::prices::ModelStore;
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
    /// The selected plugin tab: plugin id and tab id. `None`: a tab of `Mode`.
    pub tab: Option<(String, String)>,
    /// The notices of the open model.
    pub notices: Vec<IncludeState>,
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
            tab: None,
            notices: Vec::new(),
            dismissed: Vec::new(),
            picked: None,
            feeds: Vec::new(),
        }
    }
}

/// One tab of the tab strip: a tab of `Mode`, a plugin tab or the console.
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Mode(super::Mode),
    Plugin(usize),
    Console,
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
        p.feeds = plugin_feeds(&source, &p.host);
        // A tab of a plugin that the model no longer includes goes away.
        if let Some((id, _)) = &p.tab
            && !p.host.active().contains(id)
        {
            p.tab = None;
        }
        p.panels.refresh();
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

    /// The tab strip at the right edge of the window: the tabs of `Mode`,
    /// the tabs of the included plugins, and the console at the bottom.
    /// The tabs show only an icon. The tooltip gives the name.
    pub(super) fn side_tabs(&mut self, ui: &mut egui::Ui) {
        let extra = plugin_tabs(&self.plugins.host);
        let current = if self.show_log {
            Tab::Console
        } else {
            match &self.plugins.tab {
                Some(t) => extra
                    .iter()
                    .position(|e| e.plugin == t.0 && e.id == t.1)
                    .map_or(Tab::Mode(self.mode), Tab::Plugin),
                None => Tab::Mode(self.mode),
            }
        };
        let mut picked = None;
        ui.spacing_mut().item_spacing.y = 6.0;
        for m in super::Mode::ALL {
            let name = match m.key() {
                Some(k) => format!("{} ({})", m.label(), k.name()),
                None => m.label().to_string(),
            };
            if ui::strip_tab(ui, m.icon(), &name, current == Tab::Mode(m)).clicked() {
                picked = Some(Tab::Mode(m));
            }
        }
        if !extra.is_empty() {
            // A short line between the tabs of the app and the plugin tabs.
            let (r, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
            ui.painter().hline(
                r.x_range().shrink(6.0),
                r.center().y,
                egui::Stroke::new(1.0_f32, ui::c().line),
            );
        }
        for (i, t) in extra.iter().enumerate() {
            let icon = ui::Icon::named(&t.icon).unwrap_or_else(|| {
                ui::Icon::Letter(
                    t.title
                        .chars()
                        .next()
                        .map_or('?', |c| c.to_ascii_uppercase()),
                )
            });
            if ui::strip_tab(ui, icon, &t.title, current == Tab::Plugin(i)).clicked() {
                picked = Some(Tab::Plugin(i));
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            let console = ui::strip_tab(ui, ui::Icon::Console, "OpenSCAD console", self.show_log);
            if console.clicked() {
                picked = Some(Tab::Console);
            }
        });
        match picked {
            Some(Tab::Mode(m)) => self.set_mode(m),
            Some(Tab::Plugin(i)) => {
                if self.mode != super::Mode::Model {
                    self.set_mode(super::Mode::Model);
                }
                self.show_log = false;
                self.plugins.tab = extra.get(i).map(|t| (t.plugin.clone(), t.id.clone()));
            }
            Some(Tab::Console) => self.show_log = true,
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
                            "No OpenSCAD output yet."
                        } else {
                            &self.log
                        };
                        ui.label(egui::RichText::new(text).monospace().color(ui::c().dim));
                    });
            });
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
    /// price book before the last accepted change. CgeoCAD has no undo for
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
