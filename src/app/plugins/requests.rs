//! The requests of the plugin panels: open a window, save a document, run
//! an action, select parts, write settings and unit values.

use crate::app::App;
use crate::app::plugin_tabs::Request;
use cgeocad_plugin_host::{Format, PluginHost, unit_changes, write_pages};
use cgeocad_session::plugins as sp;
use eframe::egui;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Instant;

/// The bytes of the TrueType font of the PDF documents: the default
/// proportional font of egui, which the window has too.
pub(crate) fn pdf_font() -> Option<Vec<u8>> {
    let defs = egui::FontDefinitions::default();
    let name = defs
        .families
        .get(&egui::FontFamily::Proportional)?
        .first()?
        .clone();
    Some(defs.font_data.get(&name)?.font.as_ref().as_ref().to_vec())
}

impl App {
    /// Does what a panel asks.
    pub(crate) fn plugin_request(&mut self, r: Request) {
        match r {
            Request::OpenWindow { .. } => {}
            Request::Document { plugin, id } => self.save_document(&plugin, &id),
            Request::Action { plugin, id } => {
                let p = &mut self.plugins;
                match p.host.run_action(&plugin, &id, &json!({})) {
                    Ok(v) => {
                        let units = unit_changes(&v);
                        if !units.is_empty() {
                            self.plugin_request(Request::Units(units));
                        }
                        self.plugins.panels.refresh();
                    }
                    Err(e) => self.fail(format!("{e}")),
                }
            }
            Request::Select { facts } => self.select_facts(&facts),
            Request::Settings(list) => {
                let mut rebuild = false;
                for c in list {
                    let set = self
                        .work_place()
                        .map_err(anyhow::Error::msg)
                        .and_then(|place| {
                            sp::set_setting(&place, &self.def, &c.plugin, &c.key, c.value)
                        });
                    match set {
                        Ok(d) => {
                            self.def = d;
                            rebuild |= sp::library_setting(&self.plugins.host, &c.plugin);
                        }
                        Err(e) => {
                            self.toast = Some((format!("Cannot save: {e:#}"), Instant::now()));
                        }
                    }
                }
                self.load_def();
                if rebuild {
                    self.start_render();
                }
            }
            Request::Units(list) => {
                for u in list {
                    self.save_unit(&u.id, &u.key, Some(u.value));
                }
            }
            Request::Steps(change) => self.steps_from_panel(change),
        }
    }

    /// Saves a document of a plugin with a save dialog. The formats come
    /// from the manifest. PDF gets the font of the window.
    pub(crate) fn save_document(&mut self, plugin: &str, id: &str) {
        let Some(doc) = self
            .plugins
            .host
            .registry()
            .get(plugin)
            .and_then(|p| p.manifest.documents.iter().find(|d| d.id == id).cloned())
        else {
            return;
        };
        let stem = format!("{}-{}", self.stem(), id);
        let mut d = rfd::FileDialog::new()
            .set_title(format!("Save {}", doc.title))
            .set_file_name(format!(
                "{stem}.{}",
                doc.formats.first().map_or("pdf", |f| f.as_str())
            ));
        for f in &doc.formats {
            d = d.add_filter(f.to_uppercase(), &[f.as_str()]);
        }
        if let Some(dir) = self.export_dir() {
            d = d.set_directory(dir);
        }
        let Some(path) = d.save_file() else { return };
        let text = match write_document(&mut self.plugins.host, plugin, id, &path) {
            Ok(files) => format!("Saved {}", files.join(", ")),
            Err(e) => format!("Cannot save {}: {e}", doc.title),
        };
        self.toast = Some((text, Instant::now()));
    }
}

/// Writes a document of a plugin to `path`. The extension selects the
/// format: `pdf`, `dxf` or `svg` (one file for each page after the first:
/// `name-2.dxf`), or `md` (the Markdown export of the price list). Gives
/// the names of the files.
pub(crate) fn write_document(
    host: &mut PluginHost,
    plugin: &str,
    id: &str,
    path: &Path,
) -> Result<Vec<String>, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_else(|| "pdf".into());
    let name = |p: &Path| p.display().to_string();
    if ext == "md" {
        let v = host
            .run_action(plugin, "export_markdown", &json!({}))
            .map_err(|e| e.to_string())?;
        let text = v.get("text").and_then(Value::as_str).unwrap_or("");
        std::fs::write(path, text).map_err(|e| e.to_string())?;
        return Ok(vec![name(path)]);
    }
    let format = Format::parse(&ext).ok_or_else(|| format!("CgeoCAD cannot write .{ext}"))?;
    let pages = host
        .document(plugin, id, &json!({}))
        .map_err(|e| e.to_string())?;
    let font = pdf_font();
    let files = write_pages(&pages, format, font.as_deref())?;
    let mut out = Vec::new();
    for (i, bytes) in files.iter().enumerate() {
        let p = if i == 0 {
            path.to_path_buf()
        } else {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            path.with_file_name(format!("{stem}-{}.{ext}", i + 1))
        };
        std::fs::write(&p, bytes).map_err(|e| format!("{}: {e}", p.display()))?;
        out.push(name(&p));
    }
    Ok(out)
}

use cgeocad_session::plugins as sp_inc;
use cgeocad_session::project_needs::include_needs;

impl crate::app::App {
    /// Includes a plugin on a click: writes `plugins` of the data of the model, then
    /// builds again with its library.
    pub(crate) fn include_plugin(&mut self, id: &str) {
        let included = (self.work_place().map_err(anyhow::Error::msg))
            .and_then(|place| sp_inc::include(&self.plugins.host, &place, &self.def, id));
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
    pub(crate) fn include_needed(&mut self) {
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
                self.toast = Some((
                    format!("Included {}", super::notices::names(&ids)),
                    Instant::now(),
                ));
            }
            Err(e) => {
                let text = format!("Cannot include the plugins: {e:#}");
                self.toast = Some((text, Instant::now()));
            }
        }
    }

    pub(crate) fn plugin_name(&self, id: &str) -> String {
        self.plugins
            .host
            .registry()
            .get(id)
            .map_or_else(|| id.to_string(), |p| p.manifest.name.clone())
    }
}
