//! The Render tab at the right: the Material card with the part colors, the
//! other cards of the photo, and the bar with Render and Save PNG.

use crate::app::*;

impl App {
    /// The bar at the bottom of the Render tab: the progress, Render and
    /// Save PNG. The tab starts no render by itself.
    pub(crate) fn render_bar(&mut self, ui: &mut egui::Ui) {
        let samples = self.photo_samples();
        let target = self.photo.samples;
        let built = self.mesh.is_some();
        let running = self.photo_on;
        // The samples and the state of the render on one row. The image
        // size is in the header of the Quality card.
        let status = if !built {
            String::new()
        } else if running && self.photo_job.is_none() {
            "Waiting for the view to rest".to_string()
        } else if running {
            format!("{:.0} s", self.photo_started.elapsed().as_secs_f32())
        } else if let Some(t) = self.photo_done.filter(|_| self.photo_job.is_some()) {
            format!("Done in {:.0} s", t.as_secs_f32())
        } else if self.photo_job.is_some() {
            "Stopped".to_string()
        } else {
            String::new()
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{samples}")).size(22.0));
            ui.label(ui::dim(format!("of {target} samples")));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(ui::dim(status));
            });
        });
        ui.add(
            egui::ProgressBar::new(samples as f32 / target.max(1) as f32)
                .desired_height(6.0)
                .fill(ui::ACCENT),
        );
        let on = match self.photo_job.as_ref().map(|j| j.backend()) {
            Some(pathtrace::Backend::Gpu) => "GPU  ·  ",
            Some(pathtrace::Backend::Cpu) => "CPU  ·  ",
            None => "",
        };
        ui.label(ui::dim(format!(
            "{on}{} × {} px",
            self.photo.width, self.photo.height
        )));
        ui.add_space(4.0);
        let w = ui.available_width();
        let size = Vec2::new(w, 34.0);
        let (label, hover) = if running {
            (
                "Stop",
                "Stop the render. You can save the samples that are done.",
            )
        } else {
            (
                "Render",
                "Path-trace the view in the frame on all CPU cores",
            )
        };
        let go = ui
            .add_enabled_ui(built, |ui| ui.add_sized(size, ui::primary(label)))
            .inner;
        if go
            .on_hover_text(hover)
            .on_disabled_hover_text("Build the model first")
            .clicked()
        {
            if running {
                self.stop_photo();
            } else {
                self.start_photo();
            }
        }
        let save = ui
            .add_enabled_ui(samples > 0, |ui| {
                ui.add_sized(size, egui::Button::new("Save PNG").corner_radius(8))
            })
            .inner;
        if save
            .on_hover_text("Save the image at its full size")
            .clicked()
        {
            self.save_photo();
        }
    }

    /// The "Material" card of the Render tab: the color and the finish. A
    /// model with two or more parts has one color for all parts, or a color
    /// for each part. The second choice is the "Part colors" switch of the
    /// Parts card in the Model tab.
    pub(crate) fn material_card(&mut self, ui: &mut egui::Ui) {
        let parts =
            (self.assembly.clone()).filter(|a| a.parts.iter().filter(|p| !p.reference).count() > 1);
        let each = parts.is_some() && self.view3d.part_colors;
        let finish = match self.photo.finish {
            "matte" => "Matte",
            "gloss" => "Gloss",
            _ => "Satin",
        };
        let note = if each {
            format!("{finish}, part colors")
        } else {
            let name =
                (SWATCHES.iter().find(|s| s.1 == self.photo.color)).map_or("custom color", |s| s.0);
            format!("{finish}, {}", name.to_lowercase())
        };
        ui::card(ui, |ui| {
            let info = if parts.is_some() {
                "One color: all parts have the same color.\n\nEach part: each part has its own \
                 color. Click a row or a part in the view to select it, then click a swatch. With \
                 no part selected, a swatch sets all parts.\n\nThe finish is the same for all \
                 parts. The colors are for the view and the photo. The export does not change."
            } else {
                "The color and the finish of the plastic in the photo. The export does not change."
            };
            if !self.card_head_info(ui, "Material", &note, info) {
                return;
            }
            if let Some(a) = &parts {
                ui.label("Color");
                let mut on = self.view3d.part_colors;
                ui::segmented(ui, &mut on, &[(false, "One color"), (true, "Each part")]);
                self.view3d.part_colors = on;
                ui.add_space(6.0);
                if on {
                    self.part_color_list(ui, a);
                } else if let Some(c) = swatch_row(ui, Some(self.photo.color)) {
                    self.photo.color = c;
                }
            } else if let Some(c) = swatch_row(ui, Some(self.photo.color)) {
                self.photo.color = c;
            }
            ui.add_space(6.0);
            let p = &mut self.photo;
            ui.label("Finish");
            let mut finish = p.finish;
            ui::segmented(
                ui,
                &mut finish,
                &[("matte", "Matte"), ("satin", "Satin"), ("gloss", "Gloss")],
            );
            p.finish = finish;
            ui.horizontal(|ui| {
                ui.label("Print layer lines");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui::toggle(ui, &mut p.layer_lines);
                });
            });
        });
        ui.add_space(4.0);
    }

    /// The colors of the parts in the Material card: the swatches for the
    /// row of the selected part, or for all parts when no part is selected,
    /// and a list with one row for each kind of equal parts and for each
    /// part without a kind. A click on a row selects its parts.
    pub(crate) fn part_color_list(&mut self, ui: &mut egui::Ui, a: &crate::assembly::Assembly) {
        let v = &mut self.view3d;
        let rows = part_kinds::color_rows(&v.kinds, &a.parts);
        let sel = v.sel.part().map(str::to_string);
        let target = sel
            .as_deref()
            .and_then(|n| a.parts.iter().position(|p| p.name == n))
            .and_then(|i| rows.iter().position(|r| r.parts.contains(&i)));
        let current = target.map(|t| v.row_color(&rows[t], &a.parts));
        let hint = match target {
            Some(t) => format!("Swatches set: {}", rows[t].label),
            None => "Swatches set: all parts".to_string(),
        };
        ui.add(egui::Label::new(ui::dim(hint)).truncate());
        if let Some(c) = swatch_row(ui, current) {
            for (k, r) in rows.iter().enumerate() {
                if target.is_none_or(|t| t == k) {
                    v.set_row_color(r, &a.parts, c);
                }
            }
        }
        ui.add_space(6.0);
        const ROW: f32 = 28.0;
        egui::Frame::NONE
            .fill(ui::c().input.gamma_multiply(0.5))
            .corner_radius(8)
            // No margin at the right: the rows leave room for the scroll bar.
            .inner_margin(egui::Margin {
                right: 0,
                ..egui::Margin::same(8)
            })
            .show(ui, |ui| {
                // show_rows counts the item spacing in the row height.
                ui.spacing_mut().item_spacing.y = 0.0;
                egui::ScrollArea::vertical()
                    .id_salt("part_color_list")
                    .max_height(ROW * 8.0)
                    .auto_shrink([false, true])
                    .show_rows(ui, ROW, rows.len(), |ui, range| {
                        ui::bar_room(ui, |ui| {
                            for k in range {
                                let r = &rows[k];
                                let size = Vec2::new(ui.available_width(), ROW);
                                let (rect, resp) =
                                    ui.allocate_exact_size(size, egui::Sense::click());
                                let picked = target == Some(k);
                                if picked {
                                    ui.painter().rect_filled(rect, 6.0, ui::c().selection);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(rect, 6.0, ui::c().input);
                                }
                                let mut row = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(rect.shrink2(Vec2::new(8.0, 0.0)))
                                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                );
                                row.spacing_mut().interact_size = Vec2::new(28.0, 18.0);
                                let mut color = v.row_color(r, &a.parts);
                                if row.color_edit_button_srgb(&mut color).changed() {
                                    v.set_row_color(r, &a.parts, color);
                                }
                                row.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if v.row_has_custom(r, &a.parts)
                                            && ui
                                                .add(ui::secondary("Reset"))
                                                .on_hover_text("Use the default color")
                                                .clicked()
                                        {
                                            v.reset_row(r, &a.parts);
                                        }
                                        // The name gets the room that is left.
                                        let ltr = egui::Layout::left_to_right(egui::Align::Center);
                                        ui.with_layout(ltr, |ui| {
                                            let name = egui::Label::new(&r.label);
                                            ui.add(name.truncate().selectable(false));
                                        });
                                    },
                                );
                                if resp.clicked() {
                                    // A second click on the row clears the selection.
                                    let names: Vec<String> = (r.parts.iter())
                                        .filter(|_| !picked)
                                        .map(|&i| a.parts[i].name.clone())
                                        .collect();
                                    v.sel.select_group(names);
                                }
                            }
                        });
                    });
            });
        if v.any_custom() && ui.add(ui::secondary("Reset all")).clicked() {
            v.reset_colors();
        }
    }

    pub(crate) fn render_panel(&mut self, ui: &mut egui::Ui) {
        ui::scroll(ui, ui::PANEL_PAD, |ui| {
            self.material_card(ui);
            ui::card(ui, |ui| {
                let note = match self.photo.studio {
                    pathtrace::Studio::Light => "Light studio",
                    pathtrace::Studio::Dark => "Dark studio",
                };
                if !self.card_head(ui, "Scene", note) {
                    return;
                }
                let p = &mut self.photo;
                ui.label("Studio");
                let mut studio = p.studio;
                ui::segmented(
                    ui,
                    &mut studio,
                    &[
                        (pathtrace::Studio::Dark, "Dark"),
                        (pathtrace::Studio::Light, "Light"),
                    ],
                );
                p.studio = studio;
                ui.add_space(4.0);
                setting(ui, "Exposure", &mut p.exposure, 0.3..=3.0, 0.05, "");
            });
            ui.add_space(4.0);
            ui::card(ui, |ui| {
                let note = format!("{} × {}", self.photo.width, self.photo.height);
                let info = "More samples give a cleaner image and take more time. The render \
                            uses all CPU cores. A change of the view or of a setting stops it.";
                if !self.card_head_info(ui, "Quality", &note, info) {
                    return;
                }
                let p = &mut self.photo;
                setting(ui, "Samples", &mut p.samples, 16..=2048, 16.0, "");
                ui.add_space(4.0);
                ui.label("Resolution");
                let current = RESOLUTIONS
                    .iter()
                    .find(|r| r.1 == p.width && r.2 == p.height)
                    .map_or("Custom".to_string(), |r| r.0.to_string());
                egui::ComboBox::from_id_salt("resolution")
                    .selected_text(current)
                    .width(ui.available_width())
                    .truncate()
                    .show_ui(ui, |ui| {
                        for (name, w, h) in RESOLUTIONS {
                            let sel = p.width == w && p.height == h;
                            if ui
                                .selectable_label(sel, format!("{name}   {w} × {h}"))
                                .clicked()
                            {
                                p.width = w;
                                p.height = h;
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    // Less space, so that the row fits the default panel width.
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add(
                        egui::DragValue::new(&mut p.width)
                            .range(64..=8192)
                            .speed(8)
                            .suffix(" px"),
                    );
                    ui.label(ui::dim("×"));
                    ui.add(
                        egui::DragValue::new(&mut p.height)
                            .range(64..=8192)
                            .speed(8)
                            .suffix(" px"),
                    );
                    if ui
                        .add(ui::secondary("Swap"))
                        .on_hover_text("Landscape or portrait")
                        .clicked()
                    {
                        std::mem::swap(&mut p.width, &mut p.height);
                    }
                });
                let mp = (p.width * p.height) as f32 / 1e6;
                ui.label(ui::dim(format!("{mp:.1} megapixels")));
            });
        });
    }
}
