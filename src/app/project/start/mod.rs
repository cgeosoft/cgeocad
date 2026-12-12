//! Start page: shows when no project is open. It replaces the side panels
//! and the 3D view, which have nothing to show without a project.

use crate::app::{App, SettingsPage, thumb, tour};
use crate::{examples, ui};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Vec2, vec2};
use std::path::{Path, PathBuf};

mod lists;
pub(crate) use lists::StartTab;
use lists::action_row;

/// The source of a new model: a valid model with Customizer parameters, so
/// that the first build shows a shape and the left panel shows controls.
pub const TEMPLATE: &str = r#"// New CgeoCAD model.
// Change the values in the left panel, or edit this file in a text editor.
// CgeoCAD builds the model again when the file changes on disk.

/* [Size] */
// Width (mm)
width = 40; // [5:1:200]
// Depth (mm)
depth = 30; // [5:1:200]
// Height (mm)
height = 12; // [1:1:100]
// Corner radius (mm)
radius = 3; // [0:0.5:10]

/* [Hidden] */
$fn = 48;

r = min(radius, width / 2 - 0.01, depth / 2 - 0.01);
if (r > 0) {
    hull()
        for (x = [r, width - r], y = [r, depth - r])
            translate([x, y, 0]) cylinder(r = r, h = height);
} else {
    cube([width, depth, height]);
}
"#;

/// Writes a new model with the template source. With `source`, writes that
/// text. Adds `.scad` when the name has no extension.
pub fn write_new(path: &Path, source: Option<&str>) -> std::io::Result<PathBuf> {
    let path = if path.extension().is_none() {
        path.with_extension("scad")
    } else {
        path.to_path_buf()
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, source.unwrap_or(TEMPLATE))?;
    Ok(path)
}

/// Most recent projects and models on the start page.
pub(crate) const RECENT_MAX: usize = 8;
/// Width of the two columns and the gap between them.
pub(crate) const LEFT_W: f32 = 320.0;
pub(crate) const GAP: f32 = 20.0;
pub(crate) const RIGHT_W: f32 = 400.0;

impl App {
    /// File > New model. While a project with more than a model alone is
    /// open, a window asks first: the new model goes into the project or
    /// opens alone (`new_model_window`).
    pub(crate) fn new_model(&mut self) {
        if self.project.is_some() && !self.single_model() {
            self.new_model_ask = true;
        } else {
            self.new_model_alone();
        }
    }

    /// The window that asks where a new model goes while a project is
    /// open.
    pub(crate) fn new_model_window(&mut self, ctx: &egui::Context) {
        if !self.new_model_ask {
            return;
        }
        if let Some(choice) =
            self.ask_add_or_alone(ctx, "new_model_ask", "New model", "the new model")
        {
            self.new_model_ask = false;
            match choice {
                Some(true) => self.new_model_in_project(None),
                Some(false) => self.new_model_alone(),
                None => {}
            }
        }
    }

    /// Asks for a file name, writes the template and opens the new model
    /// alone.
    pub(crate) fn new_model_alone(&mut self) {
        let mut d = rfd::FileDialog::new()
            .add_filter("OpenSCAD", &["scad"])
            .set_file_name("model.scad")
            .set_title("New model");
        if let Some(dir) = self
            .file
            .as_ref()
            .and_then(|f| f.parent())
            .or_else(|| self.recent.first().and_then(|f| f.parent()))
        {
            d = d.set_directory(dir);
        }
        let Some(path) = d.save_file() else {
            return;
        };
        match write_new(&path, None) {
            Ok(path) => self.open(path),
            Err(e) => self.error = Some(format!("cannot write {}: {e}", path.display())),
        }
    }

    /// The start page in the full window area below the menu bar.
    pub(crate) fn start_page(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let [top, bottom] = ui::c().view;
        let mut bg = egui::Mesh::default();
        bg.colored_vertex(rect.left_top(), top);
        bg.colored_vertex(rect.right_top(), top);
        bg.colored_vertex(rect.right_bottom(), bottom);
        bg.colored_vertex(rect.left_bottom(), bottom);
        bg.add_triangle(0, 1, 2);
        bg.add_triangle(0, 2, 3);
        ui.painter().add(egui::Shape::mesh(bg));

        // Two columns on a wide window, one column on a narrow window.
        let wide = rect.width() >= LEFT_W + GAP + RIGHT_W + 64.0;
        let width = if wide {
            LEFT_W + GAP + RIGHT_W
        } else {
            (rect.width() - 48.0).clamp(280.0, RIGHT_W)
        };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let side = ((ui.available_width() - width) / 2.0).max(0.0);
                // Center the content when it is lower than the window.
                let pad = ((rect.height() - self.start_height) / 2.0).max(32.0);
                ui.add_space(pad);
                let start = ui.cursor().top();
                ui.horizontal(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        self.start_header(ui);
                        ui.add_space(22.0);
                        if wide {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = GAP;
                                ui.vertical(|ui| {
                                    ui.set_width(LEFT_W);
                                    self.start_actions(ui);
                                });
                                ui.vertical(|ui| {
                                    ui.set_width(RIGHT_W);
                                    self.start_lists(ui);
                                });
                            });
                        } else {
                            self.start_actions(ui);
                            ui.add_space(12.0);
                            self.start_lists(ui);
                        }
                        ui.add_space(18.0);
                        ui.label(
                            ui::dim(
                                "You can also drop a .scad file on the window. \
                                 Help > Welcome tour shows the main features.",
                            )
                            .size(12.5),
                        );
                    });
                });
                self.start_height = ui.cursor().top() - start;
                ui.add_space(pad);
            });
    }

    pub(crate) fn start_header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            ui::paint_app_mark(ui.painter(), r);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Max), |ui| {
                    ui.label(RichText::new("CgeoCAD").size(24.0).strong());
                    ui.add_space(2.0);
                    ui.label(ui::dim("by cgeosoft"));
                });
                ui.label(ui::dim("Make, change and print OpenSCAD models."));
            });
        });
        if let Some(e) = &self.error {
            ui.add_space(10.0);
            ui.label(RichText::new(e).color(ui::c().danger));
        }
    }

    /// Left column: new, open and the agent card.
    pub(crate) fn start_actions(&mut self, ui: &mut egui::Ui) {
        ui::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui::section(ui, "Start");
            ui.add_space(4.0);
            if action_row(
                ui,
                "New project…",
                "An empty project file",
                "Ctrl+Shift+N",
                true,
            )
            .clicked()
            {
                self.new_project();
            }
            if action_row(
                ui,
                "New model…",
                "A small model with parameters",
                "Ctrl+N",
                false,
            )
            .clicked()
            {
                self.new_model();
            }
            if action_row(
                ui,
                "Open…",
                "A .cgeocad project or a .scad file",
                "Ctrl+O",
                false,
            )
            .clicked()
            {
                self.pick_file();
            }
        });
        ui.add_space(12.0);
        self.plugin_start_card(ui);
        let running = self.server.is_some();
        ui::card(ui, |ui| {
            let (color, state) = if running {
                (ui::GOOD, "MCP on")
            } else {
                (ui::c().dim, "MCP off")
            };
            crate::app::card_header(ui, "Work with an agent", color, state);
            ui.add_space(6.0);
            ui.label(
                "An AI agent can write a new model and change it in this window. \
                 You see each change live.",
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let button = |text: &str| {
                    egui::Button::new(text.to_string())
                        .fill(ui::c().input)
                        .corner_radius(8)
                        .min_size(vec2(0.0, 30.0))
                };
                if ui.add(button("Connect an agent")).clicked() {
                    self.tour = Some(tour::Tour::connect());
                }
                if !running && ui.add(button("Turn on MCP")).clicked() {
                    self.open_settings();
                    self.settings_page = SettingsPage::Mcp;
                }
            });
        });
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/app/start.rs"]
mod tests;
