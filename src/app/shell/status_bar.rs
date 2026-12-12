//! The status bar at the bottom of the window: the name and the version of
//! the app, the state of the build and the problems of the mesh.

use crate::app::*;

impl App {
    /// Thin bar at the bottom. At the left: the app name and version, and
    /// the parameter set. At the right: open edges and the build state. The
    /// popup of the build state shows the OpenSCAD version.
    pub(crate) fn status_bar(&mut self, ui: &mut egui::Ui) {
        let small = |t: String| RichText::new(t).size(12.5);
        let dim = |t: String| RichText::new(t).size(12.5).color(ui::c().dim);
        let sep = |ui: &mut egui::Ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 14.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 0.0, ui::c().line);
        };
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;

            // App name and version.
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(small("CgeoCAD".into()));
                ui.label(dim(format!("v{}", env!("CARGO_PKG_VERSION"))));
            });
            if let Some(n) = &self.active_set {
                sep(ui);
                ui.label(dim(format!(
                    "Set: {n}{}",
                    if self.set_edited { " (edited)" } else { "" }
                )));
            }

            // From the right edge to the left: build state, open edges.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // The OpenSCAD binary. It shows in a popup on the build state.
                let binary = self.cfg.binary();
                let probe = openscad::probe(&binary);
                let engine = |ui: &mut egui::Ui| {
                    let version = probe.version.trim_start_matches("OpenSCAD version ");
                    ui.label(small(format!("OpenSCAD {version}")).strong());
                    ui.label(dim(binary.clone()));
                    if probe.manifold {
                        ui.label(dim("Manifold backend".into()));
                    } else {
                        ui.label(small("No Manifold backend".into()).color(ui::c().danger));
                    }
                };

                // Render state. The layout goes to the left, so the text
                // comes before its spinner or dot. An error has its own
                // popup: a click on it opens the OpenSCAD output.
                let state = if let Some(job) = &self.job {
                    let text = ui.label(
                        small(format!(
                            "Building {:.1} s",
                            job.started.elapsed().as_secs_f32()
                        ))
                        .color(ui::ACCENT),
                    );
                    Some(text.union(ui.add(egui::Spinner::new().size(12.0).color(ui::ACCENT))))
                } else if let Some(e) = &self.error {
                    // A model that needs a plugin says so: the text of
                    // OpenSCAD does not name the plugin.
                    let text = match self.needed_plugin() {
                        Some((_, name)) => format!("Not built: the model needs the plugin {name}"),
                        None => e.clone(),
                    };
                    let r = ui.add(
                        egui::Label::new(small(text).color(ui::c().danger))
                            .truncate()
                            .sense(egui::Sense::click()),
                    );
                    if r.on_hover_text("Show the OpenSCAD output").clicked() {
                        self.show_log = true;
                        self.side_dock.set_open(true);
                    }
                    None
                } else if let Some((binary, probe)) = &self.no_manifold {
                    // The reason: the binary is not there, it does not run,
                    // or it is an old release.
                    let is_file = Path::new(binary).is_file();
                    let why = openscad::short_problem(probe, is_file).unwrap_or_default();
                    Some(ui.label(small(format!("Not built: {why}")).color(ui::c().danger)))
                } else if self.dirty_since.is_some() && !self.auto_render {
                    Some(ui.label(small("Parameters changed. Press F5.".into()).color(ui::ACCENT)))
                } else if self.file.is_some() || self.mesh.is_some() {
                    let t = self
                        .last_time
                        .map(|t| format!("Ready  ·  {:.2} s", t.as_secs_f32()))
                        .unwrap_or("Ready".into());
                    let text = ui.label(small(t));
                    let (r, dot) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.0, ui::GOOD);
                    Some(text.union(dot))
                } else {
                    Some(ui.label(dim("No file".into())))
                };
                if let Some(r) = state {
                    r.on_hover_ui(engine);
                }

                // A mesh that is not closed. The Model tab shows the figures.
                if let Some(i) = self.info.as_ref().filter(|i| i.open_edges > 0) {
                    sep(ui);
                    ui.label(small(format!("{} open edges", i.open_edges)).color(ui::c().warning))
                        .on_hover_text(
                            "The mesh is not closed. Slicing and STEP export may be wrong.",
                        );
                }
            });
        });
    }
}
