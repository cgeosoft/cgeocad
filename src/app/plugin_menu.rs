//! The places of the plugins outside their tabs: the Furniture menu, the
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
use std::time::Instant;

/// One entry of the Furniture menu.
enum Entry {
    Window(String, String, String),
    Document(String, String, String),
    Action(String, String, String),
}

impl App {
    fn furniture_entries(&self) -> Vec<Entry> {
        let host = &self.plugins.host;
        let mut out = Vec::new();
        for id in host.active() {
            let Some(p) = host.registry().get(&id) else {
                continue;
            };
            let m = &p.manifest;
            for w in &m.windows {
                out.push(Entry::Window(id.clone(), w.id.clone(), w.title.clone()));
            }
            for d in &m.documents {
                out.push(Entry::Document(
                    id.clone(),
                    d.id.clone(),
                    format!("Save {}…", lower_first(&d.title)),
                ));
            }
            for a in m.actions.iter().filter(|a| !a.read_only) {
                // The price actions need input that a menu cannot give.
                if id == "price-list" && a.id != "accept_all" {
                    continue;
                }
                out.push(Entry::Action(id.clone(), a.id.clone(), a.title.clone()));
            }
        }
        out
    }

    /// True when an included plugin gives entries for the Furniture menu.
    pub(super) fn has_furniture_menu(&self) -> bool {
        self.file.is_some() && !self.furniture_entries().is_empty()
    }

    /// The Furniture menu: the windows, the documents and the actions of the
    /// included plugins.
    pub(super) fn furniture_menu(&mut self, ui: &mut egui::Ui) {
        let mut last = String::new();
        for e in self.furniture_entries() {
            let (id, title) = match &e {
                Entry::Window(p, _, t) | Entry::Document(p, _, t) | Entry::Action(p, _, t) => {
                    (p, t)
                }
            };
            if !last.is_empty() && *id != last {
                ui::menu_separator(ui);
            }
            last = id.clone();
            if !ui::menu_item(ui, title, "", true, false).clicked() {
                continue;
            }
            match e {
                Entry::Window(p, w, _) => self.plugins.panels.open_window(&p, &w),
                Entry::Document(p, d, _) => self.save_document(&p, &d),
                Entry::Action(p, a, _) => {
                    self.plugin_request(super::plugin_tabs::Request::Action { plugin: p, id: a })
                }
            }
        }
    }

    /// The card of the start page with the templates and the examples of the
    /// plugins. A template is copied to a file that the user picks, with its
    /// plugin included. An example opens without an include: the model then
    /// shows the include notice.
    pub(super) fn plugin_start_card(&mut self, ui: &mut egui::Ui) {
        let list = self.plugins.host.templates(false);
        if list.is_empty() {
            return;
        }
        let mut pick = None;
        ui::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui::section(ui, "New from a template");
            ui.add_space(2.0);
            for t in &list {
                let kind = if t.example { "Example" } else { "New" };
                let text = format!("{kind}: {}", t.title);
                ui.horizontal(|ui| {
                    let r = ui
                        .add(egui::Button::new(RichText::new(&text).size(14.0)).frame(false))
                        .on_hover_text(format!("{} plugin", t.plugin_name));
                    if r.clicked() {
                        pick = Some(t.clone());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(ui::dim(&t.plugin_name).size(12.0));
                    });
                });
            }
        });
        ui.add_space(12.0);
        if let Some(t) = pick {
            self.new_from_template(&t);
        }
    }

    fn new_from_template(&mut self, t: &TemplateFile) {
        let name = Path::new(&t.file)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "model.scad".into());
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
    /// for all models (the user layer). A change is saved at once.
    pub(super) fn plugin_settings_pages(&mut self, ui: &mut egui::Ui) {
        let ids: Vec<(String, String)> = (self.plugins.host.registry().packages().iter())
            .map(|p| (p.id().to_string(), p.manifest.name.clone()))
            .collect();
        let user = sp::user_settings();
        ui.label(ui::dim(
            "The values for all models. A model can have its own values in its data. \
             A change here is saved at once.",
        ));
        ui.add_space(6.0);
        for (id, name) in ids {
            let host = &mut self.plugins.host;
            let mut l = host.layers(&id);
            if let Some(u) = user.get(&id).and_then(|v| v.as_object())
                && l.user != *u
            {
                l.user = u.clone();
                host.set_layers(&id, l);
            }
            let mut changes = Vec::new();
            ui::card(ui, |ui| {
                ui.label(RichText::new(&name).strong());
                changes = super::plugin_tabs::settings_page(ui, host, &id);
            });
            ui.add_space(4.0);
            for c in changes {
                if let Err(e) = sp::save_user_setting(&id, &c.key, c.value.clone()) {
                    self.toast = Some((format!("Cannot save: {e:#}"), Instant::now()));
                }
                let mut l = self.plugins.host.layers(&id);
                l.user.insert(c.key, c.value);
                self.plugins.host.set_layers(&id, l);
                self.plugins.panels.refresh();
                if self.plugins.host.active().contains(&id)
                    && sp::library_setting(&self.plugins.host, &id)
                {
                    self.start_render();
                }
            }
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
