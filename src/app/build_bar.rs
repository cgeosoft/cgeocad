//! The bar at the bottom of the Parameters tab and of the Optimize tab: the
//! figures of the mesh or of the plate, Auto build, Build and the exports.

use super::*;

impl App {
    /// The bar at the bottom of the Parameters tab: the figures of the
    /// mesh, then Auto build, Build and Export for a model. With Auto
    /// build on, the model is always built: Export is the main button and
    /// Build is a small one. With Auto build off, Build is the wide button
    /// above Export.
    pub(super) fn model_bar(&mut self, ui: &mut egui::Ui) {
        self.mesh_stats(ui);
        if self.file.is_none() {
            return;
        }
        let note = if self.job.is_some() {
            "Building".to_string()
        } else if self.error.is_some() {
            "Error".to_string()
        } else {
            self.last_time
                .map(|t| format!("Built in {:.2} s", t.as_secs_f32()))
                .unwrap_or_default()
        };
        let auto = self.auto_render;
        let mut build = false;
        ui.horizontal(|ui| {
            ui.label("Auto build");
            ui::toggle(ui, &mut self.auto_render)
                .on_hover_text("Build when a parameter changes");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if auto {
                    build = ui
                        .add(ui::secondary("Build"))
                        .on_hover_text("Build the model now (F5)")
                        .clicked();
                }
                ui.label(ui::dim(note));
            });
        });
        ui.add_space(4.0);
        if !auto {
            let size = Vec2::new(ui.available_width(), 34.0);
            build = ui
                .add_sized(size, ui::primary("Build"))
                .on_hover_text("Build the model now (F5)")
                .clicked();
            ui.add_space(6.0);
        }
        if build {
            self.start_render();
        }
        self.export_buttons(ui);
    }

    /// The figures of the mesh: the size, the volume and the triangles.
    pub(super) fn mesh_stats(&mut self, ui: &mut egui::Ui) {
        let (Some(i), Some(mesh)) = (&self.info, &self.mesh) else {
            return;
        };
        let size = i.bounds.size();
        let main = quantity::size(&[size.x as f64, size.y as f64, size.z as f64]);
        let sub = format!(
            "{}  ·  {} triangles",
            quantity::volume(i.volume as f64),
            quantity::count(mesh.triangles.len() as u64)
        );
        stats(ui, &main, &sub);
        if i.open_edges > 0 {
            ui.label(
                RichText::new(format!("{} open edges", i.open_edges))
                    .size(12.5)
                    .color(ui::c().warning),
            )
            .on_hover_text("The mesh is not closed. Slicing and STEP export may be wrong.");
        }
        ui.add_space(8.0);
    }

    /// The figures of the plate at the top of the Optimize bar: the copies,
    /// and with a slice the layers, the print time and the filament. While
    /// a new plate or slice comes, the last figures stay, dim, so that the
    /// bar keeps its height.
    pub(super) fn plate_stats(&mut self, ui: &mut egui::Ui) {
        let Some(o) = self.opt.outcome.clone() else {
            return;
        };
        let slice_current = self.sliced_for == self.plate_key();
        let stale = !self.outcome_current() || (!slice_current && self.slice_pending());
        let mut sub = vec![plural_of(o.instances.len(), "copy", "copies")];
        let sliced = (self.sliced.as_ref())
            .filter(|s| (slice_current || stale) && !s.layers.is_empty());
        let main = match sliced {
            Some(sl) => {
                sub.push(format!("{} layers", sl.layers.len()));
                format!(
                    "{}  ·  {:.1} g",
                    fmt_duration(sl.stats.seconds),
                    sl.stats.grams
                )
            }
            None => sub.remove(0),
        };
        if let Some(t) = self.opt.time {
            sub.push(if t.as_secs_f32() < 1.0 {
                format!("prepared in {} ms", t.as_millis())
            } else {
                format!("prepared in {:.1} s", t.as_secs_f32())
            });
        }
        ui.scope(|ui| {
            if stale {
                ui.multiply_opacity(optimize_tab::STALE_OPACITY);
            }
            stats(ui, &main, &sub.join("  ·  "));
        });
        ui.add_space(6.0);
    }

    /// The bar at the bottom of the Optimize tab: the figures of the plate
    /// and the export buttons.
    pub(super) fn export_bar(&mut self, ui: &mut egui::Ui) {
        self.plate_stats(ui);
        self.export_buttons(ui);
    }

    /// The export buttons of the Optimize tab and of the Parameters tab.
    /// Export 3MF writes the plate; the arrow opens a menu above it with
    /// the other exports.
    pub(super) fn export_buttons(&mut self, ui: &mut egui::Ui) {
        let copies = self.plate_copies();
        let parts_ready = self.parts_job.is_none();
        let can_export = self.can_export();
        let plate_ok = can_export && parts_ready && copies != Some(0);
        let why = if !parts_ready {
            "CgeoCAD is still finding the parts"
        } else if copies == Some(0) {
            "No part is on the plate"
        } else {
            "Build the model first"
        };
        let multicolor = !crate::parts::names(&self.params).is_empty();
        let summary = self.export_summary();
        let mut pick: Option<(Format, bool)> = None;
        let mut slicer_pick = None;
        ui.scope(|ui| {
            let (main, arrow) = ui::split_button(ui, "Export 3MF", plate_ok, can_export);
            let main = if plate_ok {
                main.on_hover_text(format!(
                    "The plate as 3MF: one object for each part.\n{summary}"
                ))
            } else {
                main.on_disabled_hover_text(why)
            };
            if main.clicked() {
                pick = Some((Format::ThreeMf, false));
            }
            let arrow = arrow.on_hover_text("More exports");
            // The state of the menu is in the memory of this bar. The popup
            // memory of egui closes a popup that egui does not draw itself.
            let id = ui.make_persistent_id("export_menu");
            let toggled = arrow.clicked();
            let was_open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
            let open = was_open != toggled;
            ui.data_mut(|d| d.insert_temp(id, open));
            if !open {
                return;
            }
            // The menu opens above the button group. It is at least 300 px
            // wide and grows to the left, so that the labels fit.
            let group = main.rect.union(arrow.rect);
            let width = group.width().max(300.0);
            let area = egui::Area::new(id.with("area"))
                .kind(egui::UiKind::Popup)
                .order(egui::Order::Foreground)
                .fixed_pos(group.right_top() - Vec2::new(0.0, 4.0))
                .pivot(egui::Align2::RIGHT_BOTTOM)
                .constrain(true)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(width - 16.0);
                        // The main button writes the 3MF. The menu has the
                        // other entries of `EXPORTS`.
                        for (fmt, built) in EXPORTS {
                            if fmt == Format::ThreeMf {
                                continue;
                            }
                            let ok = if built { can_export } else { plate_ok };
                            if ui::menu_item(ui, export_label(fmt, built), "", ok, false)
                                .on_hover_text(export_tip(fmt, built))
                                .clicked()
                            {
                                pick = Some((fmt, built));
                            }
                        }
                        if multicolor {
                            for slicer in Slicer::ALL {
                                let label = format!("Multicolor 3MF: {}", slicer.label());
                                if ui::menu_item(ui, &label, "", can_export, false).clicked() {
                                    slicer_pick = Some(slicer);
                                }
                            }
                        }
                    });
                });
            // A choice, Escape or a click outside the menu closes it.
            let outside = !toggled
                && ui.input(|i| i.pointer.any_click())
                && !area.response.contains_pointer();
            let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if pick.is_some() || slicer_pick.is_some() || outside || escape {
                ui.data_mut(|d| d.insert_temp(id, false));
            }
        });
        if let Some((fmt, built)) = pick {
            self.export_as(fmt, built);
        }
        if let Some(slicer) = slicer_pick {
            self.export_parts(slicer);
        }
    }
}
