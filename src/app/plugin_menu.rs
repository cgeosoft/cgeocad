//! The places of the plugins outside their tabs: the Plugins menu, the
//! templates and examples on the start page, the settings pages and the
//! overlays in the 3D view.

use super::App;
use crate::ui;
use cgeocad_plugin_api::Overlay;
use cgeocad_plugin_host::TemplateFile;
use cgeocad_session::plugins as sp;
use eframe::egui::{self, RichText};
use glam::Vec4;
use std::path::{Path, PathBuf};

/// One entry of the menu of a plugin.
enum Entry {
    Window(String, String, String),
    Document(String, String, String),
    Action(String, String, String),
}

impl App {
    /// The entries of the plugin `id`: its windows, its documents and its
    /// actions.
    fn plugin_entries(&self, id: &str) -> Vec<Entry> {
        let host = &self.plugins.host;
        let mut out = Vec::new();
        let Some(p) = host.registry().get(id) else {
            return out;
        };
        let m = &p.manifest;
        for w in &m.windows {
            out.push(Entry::Window(id.into(), w.id.clone(), w.title.clone()));
        }
        for d in &m.documents {
            let title = format!("Save {}…", lower_first(&d.title));
            out.push(Entry::Document(id.into(), d.id.clone(), title));
        }
        for a in m.actions.iter().filter(|a| !a.read_only) {
            // The price actions need input that a menu cannot give.
            if id == "price-list" && a.id != "accept_all" {
                continue;
            }
            out.push(Entry::Action(id.into(), a.id.clone(), a.title.clone()));
        }
        out
    }

    /// The Plugins menu: one row for each plugin that the selected model
    /// includes. Each row opens the menu of its plugin. Then Plugin
    /// settings.
    pub(super) fn plugins_menu(&mut self, ui: &mut egui::Ui) {
        let host = &self.plugins.host;
        let active: Vec<(String, String)> = (host.active().into_iter())
            .filter_map(|id| {
                let name = host.registry().get(&id)?.manifest.name.clone();
                Some((id, name))
            })
            .collect();
        // The menu is about the model of the selected object: in a project
        // its title names that object.
        let (title, none) = if self.project.is_none() || self.single_model() {
            ("Plugins of the model".to_string(), "No plugin in this model")
        } else if self.file.is_some() {
            (
                format!("Plugins of {}", self.object_label()),
                "No plugin in this model",
            )
        } else {
            (
                format!("Plugins of {}", self.object_label()),
                "Only a model has plugins",
            )
        };
        ui::menu_header(ui, &title);
        if active.is_empty() {
            ui::menu_item(ui, none, "", false, false);
        }
        for (id, name) in active {
            let row = ui::menu_item(ui, &name, "\u{25B6}", true, false);
            if row.hovered() {
                self.sub_row = Some((super::Menu::Plugins, row.rect));
                self.sub_plugin = Some(id);
            }
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Plugin settings…", "", true, false)
            .on_hover_text("The settings of the plugins for all models")
            .clicked()
        {
            self.open_settings();
            self.settings_page = super::SettingsPage::Plugins;
        }
    }

    /// The menu of the plugin of the open row in the Plugins menu, at
    /// `at`: its tabs, its windows, its documents and its actions. Returns
    /// its rectangle.
    pub(super) fn plugin_submenu(&mut self, ctx: &egui::Context, at: egui::Pos2) -> egui::Rect {
        let Some(id) = self.sub_plugin.clone() else {
            return egui::Rect::NOTHING;
        };
        let tabs: Vec<(String, String)> = (super::plugin_tabs::plugin_tabs(&self.plugins.host, &[]))
            .into_iter()
            .filter(|t| t.plugin == id)
            .map(|t| (format!("{}/{}", t.plugin, t.id), t.title))
            .collect();
        let entries = self.plugin_entries(&id);
        let mut tab_pick = None;
        let mut pick = None;
        let r = egui::Area::new(egui::Id::unique("plugin_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ctx, |ui| {
                ui::dark_scope(ui, |ui| {
                    ui::menu_frame(ui, |ui| {
                        for (tab, title) in &tabs {
                            let label = format!("{title} tab");
                            if ui::menu_item(ui, &label, "", true, false).clicked() {
                                tab_pick = Some(tab.clone());
                            }
                        }
                        if !tabs.is_empty() && !entries.is_empty() {
                            ui::menu_separator(ui);
                        }
                        for (k, e) in entries.iter().enumerate() {
                            let (Entry::Window(_, _, t) | Entry::Document(_, _, t) | Entry::Action(_, _, t)) = e;
                            if ui::menu_item(ui, t, "", true, false).clicked() {
                                pick = Some(k);
                            }
                        }
                        if tabs.is_empty() && entries.is_empty() {
                            ui::menu_item(ui, "No commands", "", false, false);
                        }
                    })
                })
            })
            .response
            .rect;
        if let Some(tab) = tab_pick {
            self.open_tab(&tab);
        }
        match pick.and_then(|k| entries.into_iter().nth(k)) {
            Some(Entry::Window(p, w, _)) => self.plugins.panels.open_window(&p, &w),
            Some(Entry::Document(p, d, _)) => self.save_document(&p, &d),
            Some(Entry::Action(p, a, _)) => {
                self.plugin_request(super::plugin_tabs::Request::Action { plugin: p, id: a })
            }
            None => {}
        }
        r
    }

    /// The card of the start page with the templates of the plugins. A
    /// template is copied to a file that the user picks, with its plugin
    /// included. The examples of the plugins are in the Examples tab
    /// (`plugin_examples`).
    pub(super) fn plugin_start_card(&mut self, ui: &mut egui::Ui) {
        let list: Vec<TemplateFile> = (self.plugins.host.templates(false).into_iter())
            .filter(|t| !t.example)
            .collect();
        if list.is_empty() {
            return;
        }
        let mut pick = None;
        ui::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui::section(ui, "New from a template");
            ui.add_space(2.0);
            for t in &list {
                // A row of a list: it shows a hover state and a hand, so
                // that it reads as a thing to click.
                let r = super::marks_ui::list_row(ui, false, true, &t.title, &t.plugin_name)
                    .on_hover_text(format!(
                        "Write a new model from this template of the {} plugin",
                        t.plugin_name
                    ));
                if r.clicked() {
                    pick = Some(t.clone());
                }
            }
        });
        ui.add_space(12.0);
        if let Some(t) = pick {
            self.new_from_template(&t);
        }
    }

    /// The examples of the plugins, for the Examples tab of the start page.
    /// An example opens without an include: the model then shows the
    /// include notice.
    pub(super) fn plugin_examples(&self) -> Vec<TemplateFile> {
        (self.plugins.host.templates(false).into_iter())
            .filter(|t| t.example)
            .collect()
    }

    pub(super) fn new_from_template(&mut self, t: &TemplateFile) {
        let name = new_file_name(Some(t));
        let r = if t.example {
            write_example(t, &name)
        } else {
            let mut d = rfd::FileDialog::new()
                .add_filter("OpenSCAD", &["scad"])
                .set_file_name(&name)
                .set_title(format!("New {}", t.title));
            if let Some(dir) = self.recent.first().and_then(|f| f.parent()) {
                d = d.set_directory(dir);
            }
            let Some(path) = d.save_file() else { return };
            write_template(&self.plugins.host, t, &path)
        };
        match r {
            Ok(path) => self.open(path),
            Err(e) => self.error = Some(e),
        }
    }

    /// The Plugins page of the Settings window: the settings of each plugin
    /// for all models (the user layer). A change waits for Save, as the
    /// changes of the other pages (`plugin_edit`).
    pub(super) fn plugin_settings_pages(&mut self, ui: &mut egui::Ui) {
        let ids: Vec<(String, String)> = (self.plugins.host.registry().packages().iter())
            .map(|p| (p.id().to_string(), p.manifest.name.clone()))
            .collect();
        let user = sp::user_settings();
        ui.label(ui::dim(
            "The values for all models. A model can have its own values in its data.",
        ));
        ui.add_space(6.0);
        let mut staged = std::mem::take(&mut self.plugin_edit);
        for (id, name) in ids {
            let host = &mut self.plugins.host;
            let mut l = host.layers(&id);
            if let Some(u) = user.get(&id).and_then(|v| v.as_object())
                && l.user != *u
            {
                l.user = u.clone();
                host.set_layers(&id, l);
            }
            ui::card(ui, |ui| {
                ui.label(RichText::new(&name).strong());
                super::plugin_tabs::settings_page(ui, host, &id, &mut staged);
            });
            ui.add_space(4.0);
        }
        self.plugin_edit = staged;
    }

    /// Save of the Settings view: writes the changes of the Plugins page
    /// into the user settings and gives them to the plugins. A model that
    /// uses a changed value of a library builds again.
    pub(super) fn save_plugin_settings(&mut self) {
        let mut build = false;
        for c in std::mem::take(&mut self.plugin_edit) {
            if let Err(e) = sp::save_user_setting(&c.plugin, &c.key, c.value.clone()) {
                self.fail(format!("Cannot save: {e:#}"));
            }
            let mut l = self.plugins.host.layers(&c.plugin);
            l.user.insert(c.key, c.value);
            self.plugins.host.set_layers(&c.plugin, l);
            self.plugins.panels.refresh();
            build |= self.plugins.host.active().contains(&c.plugin)
                && sp::library_setting(&self.plugins.host, &c.plugin);
        }
        if build {
            self.start_render();
        }
    }

    /// The overlays of the plugins in the 3D view: labels and lines. Other
    /// kinds (dimensions, tubes, faces) need the new renderer.
    pub(super) fn paint_overlays(&self, ui: &egui::Ui, rect: egui::Rect) {
        let overlays = &self.plugins.host.merged().overlays;
        if overlays.is_empty() || self.marks.is_none() {
            return;
        }
        let mvp = self.cam.matrix(rect.width() / rect.height().max(1.0));
        let to_screen = |p: &[f64; 3]| -> Option<egui::Pos2> {
            let c = mvp * Vec4::new(p[0] as f32, p[1] as f32, p[2] as f32, 1.0);
            if c.w <= 1e-6 {
                return None;
            }
            let (x, y) = (c.x / c.w, c.y / c.w);
            Some(egui::pos2(
                rect.left() + (x + 1.0) * 0.5 * rect.width(),
                rect.top() + (1.0 - y) * 0.5 * rect.height(),
            ))
        };
        let painter = ui.painter_at(rect);
        for (_, o) in overlays {
            match o {
                Overlay::Label { at, text } => {
                    let Some(p) = to_screen(at) else { continue };
                    let font = egui::FontId::proportional(12.5);
                    let g = painter.layout_no_wrap(text.clone(), font, ui::c().text);
                    let r = egui::Rect::from_center_size(p, g.size() + egui::vec2(10.0, 4.0));
                    painter.rect_filled(r, 4.0, ui::c().card);
                    painter.circle_filled(p, 3.0, ui::c().danger);
                    painter.galley(r.min + egui::vec2(5.0, 2.0), g, ui::c().text);
                }
                Overlay::Lines {
                    color,
                    width,
                    points,
                } => {
                    let c = color
                        .as_deref()
                        .and_then(|t| egui::Color32::from_hex(t).ok())
                        .unwrap_or(ui::c().text);
                    let pts: Vec<egui::Pos2> = points.iter().filter_map(to_screen).collect();
                    let w = width.unwrap_or(1.5) as f32;
                    painter.add(egui::Shape::line(pts, egui::Stroke::new(w, c)));
                }
                _ => {}
            }
        }
    }
}

/// The name that the file dialog proposes for a new model: the file name
/// of the template `t`, else `model.scad`.
pub(super) fn new_file_name(t: Option<&TemplateFile>) -> String {
    t.and_then(|t| Path::new(&t.file).file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model.scad".into())
}

/// Writes a template to `path`, and includes its plugin in the data of the
/// model in its temporary project.
fn write_template(
    host: &cgeocad_plugin_host::PluginHost,
    t: &TemplateFile,
    path: &Path,
) -> Result<PathBuf, String> {
    let path = super::start::write_new(path, Some(&t.text))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    let place = cgeocad_store::temp_projects::open(&path)
        .map_err(|e| format!("{e:#}"))?
        .place;
    let def = crate::definition::load(&place).unwrap_or_default();
    sp::include(host, &place, &def, &t.plugin).map_err(|e| format!("{e:#}"))?;
    Ok(path)
}

/// Writes an example of a plugin into the examples folder, when it is not
/// there, and gives its path.
fn write_example(t: &TemplateFile, name: &str) -> Result<PathBuf, String> {
    let dir = crate::openscad::config_dir()
        .ok_or("no settings folder")?
        .join("examples")
        .join("plugins");
    let path = dir.join(name);
    if !path.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(&path, &t.text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(path)
}

/// The text with a lower case first letter: "Sheet plan" gives "sheet plan".
fn lower_first(t: &str) -> String {
    let mut c = t.chars();
    match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/plugin_menu.rs"]
mod tests;
