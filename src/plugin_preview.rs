//! `cgeocad plugin-preview PLUGIN PANEL [FILE.scad] [--light]`: a hidden developer entry. It shows one panel of
//! a builtin plugin in a small window, with the renderer of the app (`app/plugin_tabs.rs`).
//!
//! Without FILE the panel gets sample facts. With FILE it builds the tree with `openscad-nightly`, the core
//! library (`scad/` of the source tree) and the libraries of the plugins on `OPENSCADPATH`, and gives the
//! facts to all four builtin plugins. The PANEL `settings` shows the settings page of the plugin.

use crate::app::plugin_tabs::{PluginPanels, Request, plugin_tabs, settings_page};
use crate::ui;
use anyhow::{Context, Result, bail};
use cgeocad_plugin_api::Fact;
use cgeocad_plugin_host::{
    Format, ModelInput, PluginHost, Registry, core_rows, facts_from_model, join_objects,
    write_libraries, write_pages,
};
use eframe::egui::{self, RichText};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const OPENSCAD: &str = "/usr/bin/openscad-nightly";

/// The date of today as `YYYY-MM-DD` (UTC).
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    // Civil date from days (H. Hinnant).
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn fact(id: u32, kind: &str, data: Value) -> Fact {
    Fact {
        id,
        kind: kind.into(),
        data,
        ..Default::default()
    }
}

/// Sample facts: angles, a cabinet with drawers, and sheet parts.
fn sample_facts() -> Vec<Fact> {
    let angles = (0..24)
        .map(|i| fact(i, "slotted-angle/angle", json!({ "units": 3 + i % 6 })))
        .collect();
    let cabinet = vec![
        fact(
            0,
            "cabinet/carcass",
            json!({ "size": [600, 500, 700], "t": 18, "joint": "screws" }),
        ),
        fact(1, "unit", json!({ "id": "drawers" })),
        fact(
            2,
            "field",
            json!({ "id": "drawers", "key": "count", "type": "1:1:8", "value": 3 }),
        ),
        fact(
            3,
            "field",
            json!({ "id": "drawers", "key": "pull", "type": "text", "value": "1" }),
        ),
        fact(
            4,
            "field",
            json!({ "id": "drawers", "key": "front", "type": "bar,edge,recessed,none", "value": "bar" }),
        ),
        fact(
            5,
            "cabinet/drawers",
            json!({ "count": 3, "mount": "wood", "slide": "ball", "length": 450, "travel": 450, "inside": 564, "side": 12.7 }),
        ),
        fact(
            6,
            "cabinet/drawer",
            json!({ "index": 1, "width": 538.6, "depth": 450, "height": 200, "pull": "bar" }),
        ),
        fact(
            7,
            "cabinet/drawer",
            json!({ "index": 2, "width": 538.6, "depth": 450, "height": 200, "pull": "bar" }),
        ),
        fact(
            8,
            "cabinet/drawer",
            json!({ "index": 3, "width": 538.6, "depth": 450, "height": 200, "pull": "bar" }),
        ),
    ];
    let sheets = (0..8)
        .map(|i| {
            let len = 600 + 50 * (i % 4);
            fact(
                i,
                "sheet",
                json!({ "size": [18, 450, len], "material": "ply-18" }),
            )
        })
        .collect();
    join_objects(vec![angles, cabinet, sheets])
}

/// The facts of a model file: the tree of `openscad-nightly` with the core and plugin libraries.
fn file_facts(file: &Path) -> Result<Vec<Fact>> {
    if !Path::new(OPENSCAD).exists() {
        bail!("{OPENSCAD} is missing");
    }
    let base = std::env::temp_dir().join("cgeocad-plugin-preview");
    let registry = Registry::builtin();
    let pkgs: Vec<_> = registry.packages().iter().collect();
    let mut dirs = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scad")];
    dirs.extend(write_libraries(&base, &pkgs).context("plugin libraries")?);
    let out = base.join("tree.csg");
    let o = std::process::Command::new(OPENSCAD)
        .env("OPENSCADPATH", std::env::join_paths(&dirs)?)
        .arg("-o")
        .arg(&out)
        .arg(file)
        .output()
        .context("run openscad-nightly")?;
    if !o.status.success() {
        bail!(
            "openscad-nightly failed:\n{}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    let text = std::fs::read_to_string(&out)?;
    let base_dir = file
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let opts = cgeocad_model_tree::Options { base_dir };
    match cgeocad_model_tree::read(&text, &opts).map_err(|e| anyhow::anyhow!("{e:?}"))? {
        cgeocad_model_tree::Reading::Marked(m) => Ok(facts_from_model(&m, None, "")),
        cgeocad_model_tree::Reading::NoMarks { .. } => bail!("the model has no marks"),
    }
}

/// Runs the preview.
pub fn run(args: &[String]) -> Result<()> {
    let light = args.iter().any(|a| a == "--light");
    let rest: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let (Some(plugin), Some(panel)) = (rest.first(), rest.get(1)) else {
        bail!("usage: cgeocad plugin-preview PLUGIN PANEL [FILE.scad] [--light]");
    };
    let mut host = PluginHost::builtin();
    let Some(p) = host.registry().get(plugin) else {
        bail!("no builtin plugin {plugin}");
    };
    if panel.as_str() != "settings" && !p.manifest.panel_ids().contains(&panel.as_str()) {
        bail!(
            "{plugin} has no panel {panel}: {:?}",
            p.manifest.panel_ids()
        );
    }
    let window = p.manifest.windows.iter().any(|w| w.id == **panel);
    let facts = match rest.get(2) {
        Some(f) => file_facts(Path::new(f.as_str()))?,
        None => sample_facts(),
    };
    let included = host
        .registry()
        .packages()
        .iter()
        .map(|p| (p.id().to_string(), p.manifest.version.clone()))
        .collect();
    host.set_included(included);
    host.update(ModelInput {
        core_rows: core_rows(&facts).rows,
        facts,
        core_findings: Vec::new(),
        today: Some(today()),
    });
    let app = Preview {
        host,
        panels: PluginPanels::default(),
        plugin: plugin.to_string(),
        panel: panel.to_string(),
        window,
        light,
        notes: Vec::new(),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_title(format!("Plugin preview: {plugin} {panel}")),
        wgpu_options: crate::render::wgpu_options(),
        ..Default::default()
    };
    eframe::run_native(
        "cgeocad-plugin-preview",
        options,
        Box::new(move |cc| {
            ui::fonts(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

struct Preview {
    host: PluginHost,
    panels: PluginPanels,
    plugin: String,
    panel: String,
    window: bool,
    light: bool,
    notes: Vec<String>,
}

impl Preview {
    fn handle(&mut self, r: Request) {
        let note = match &r {
            Request::Document { plugin, id } => match self.host.document(plugin, id, &json!({})) {
                Ok(pages) => {
                    let path = std::env::temp_dir().join(format!("{plugin}-{id}.pdf"));
                    match write_pages(&pages, Format::Pdf, None)
                        .map(|b| std::fs::write(&path, &b[0]))
                    {
                        Ok(Ok(())) => format!("saved {} ({} pages)", path.display(), pages.len()),
                        Ok(Err(e)) => format!("save failed: {e}"),
                        Err(e) => format!("PDF failed: {e}"),
                    }
                }
                Err(e) => format!("document failed: {e}"),
            },
            Request::Action { plugin, id } => match self.host.run_action(plugin, id, &json!({})) {
                Ok(v) => format!(
                    "action {id}: {}",
                    v.to_string().chars().take(120).collect::<String>()
                ),
                Err(e) => format!("action failed: {e}"),
            },
            other => format!("{other:?}"),
        };
        self.notes.push(note);
        if self.notes.len() > 12 {
            self.notes.remove(0);
        }
    }

    fn side(&mut self, ui: &mut egui::Ui) {
        let merged = self.host.merged();
        ui.label(RichText::new("Plugin preview").size(18.0));
        ui.label(ui::dim(format!(
            "{} facts, {} rows, {} findings",
            self.host.input().facts.len(),
            merged.rows.len(),
            merged.findings.len()
        )));
        let tabs: Vec<String> = plugin_tabs(&self.host, &[])
            .into_iter()
            .map(|t| t.title)
            .collect();
        ui.label(ui::dim(format!("Plugin tabs: {}", tabs.join(", "))));
        if ui.button("Pick the first fact").clicked()
            && let Some(f) = self.host.input().facts.first().map(|f| f.id)
        {
            self.panels.pick(&mut self.host, f);
        }
        ui.add_space(8.0);
        ui::section(ui, "Events");
        for l in self.panels.log.iter().rev().take(12) {
            ui.label(RichText::new(l).monospace().size(11.5));
        }
        ui.add_space(8.0);
        ui::section(ui, "Requests");
        for n in self.notes.iter().rev() {
            ui.label(RichText::new(n).monospace().size(11.5));
        }
    }
}

impl eframe::App for Preview {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        ui::apply(ctx, !self.light);
        let (plugin, panel) = (self.plugin.clone(), self.panel.clone());
        if self.window {
            egui::Panel::left("preview-log")
                .default_size(360.0)
                .show(root, |ui| self.side(ui));
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(ui::c().panel).inner_margin(12))
                .show(root, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.panels.show(ui, &mut self.host, &plugin, &panel);
                        });
                });
        } else {
            egui::Panel::right("preview-panel")
                .exact_size(400.0)
                .frame(
                    egui::Frame::NONE
                        .fill(ui::c().panel)
                        .inner_margin(egui::Margin::symmetric(0, 12)),
                )
                .show(root, |ui| {
                    ui::scroll(ui, ui::PANEL_PAD, |ui| {
                        if panel == "settings" {
                            // The preview has no Save: a change goes to the
                            // host at once.
                            let mut changes = Vec::new();
                            settings_page(ui, &mut self.host, &plugin, &mut changes);
                            for c in changes {
                                self.notes.push(format!("setting {} = {}", c.key, c.value));
                                let mut l = self.host.layers(&plugin);
                                l.user.insert(c.key, c.value);
                                self.host.set_layers(&plugin, l);
                            }
                        } else {
                            self.panels.show(ui, &mut self.host, &plugin, &panel);
                        }
                    });
                });
            egui::CentralPanel::default().show(root, |ui| self.side(ui));
        }
        self.panels.show_windows(ctx, &mut self.host);
        for r in self.panels.take_requests() {
            self.handle(r);
        }
    }
}
