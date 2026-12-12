use super::*;

impl App {
    pub(crate) fn offsets(styles: &[PartStyle]) -> Vec<Vec3> {
        styles.iter().map(|s| s.offset).collect()
    }

    /// The style of each part in the 3D view. The Optimize tab shows each part
    /// at its real position, so that the mesh agrees with the tool paths.
    /// It does not show the selection and the focus. Only the Model tab
    /// shows the reference parts and the opacity of the parts: the slice
    /// and the render leave them out.
    pub(crate) fn part_styles(&self) -> Vec<PartStyle> {
        let Some(a) = &self.assembly else {
            return Vec::new();
        };
        let view = self.tab_view() != TabView::Plate;
        let mut styles = self.view3d.styles(&a.parts, view);
        if self.tab_view() == TabView::Model {
            for (s, p) in styles.iter_mut().zip(&a.parts) {
                if !p.reference {
                    s.alpha = s.alpha.min(self.view3d.opacity(p));
                }
            }
        }
        if view {
            self.view3d.sel.mark(&a.parts, &mut styles);
        }
        if self.tab_view() != TabView::Model {
            for (s, p) in styles.iter_mut().zip(&a.parts) {
                if p.reference {
                    s.alpha = 0.0;
                }
            }
        }
        styles
    }

    /// True when the model itself does not print the part: a reference
    /// (`%`) part, or a part that the marks of the model do not print.
    pub(crate) fn model_skips(&self, p: &PartInfo) -> bool {
        p.reference
            || (self.marks.as_ref().and_then(|m| m.print.as_ref()))
                .is_some_and(|pa| pa.parts.iter().any(|q| q.name == p.name && q.reference))
    }

    /// The bounds of the model as the view shows it: each part that shows,
    /// with its offset. Fit and the grid use them.
    pub(crate) fn view_bounds(&self) -> Option<Bounds> {
        // The Optimize tab shows the bed.
        if self.tab_view() == TabView::Plate {
            return Some(self.bed_bounds());
        }
        let fallback = || self.info.as_ref().map(|i| i.bounds);
        let Some(a) = self.assembly.as_ref().filter(|a| !a.parts.is_empty()) else {
            return fallback();
        };
        let styles = self.part_styles();
        let shown = (a.parts.iter().zip(&styles))
            .filter(|(_, s)| s.alpha > 0.0)
            .map(|(p, s)| Bounds {
                min: p.bounds.min + s.offset,
                max: p.bounds.max + s.offset,
            });
        shown
            .reduce(|a, b| Bounds {
                min: a.min.min(b.min),
                max: a.max.max(b.max),
            })
            .or_else(fallback)
    }

    /// Turns the explode on or off. A model with fewer than 2 parts has
    /// nothing to explode.
    pub(crate) fn toggle_explode(&mut self) {
        if self.assembly.as_ref().is_some_and(|a| a.parts.len() >= 2) {
            self.view3d.explode = !self.view3d.explode;
        }
    }

    /// A key that changes when the photo model changes. It is 0 for the
    /// plain mesh in the photo color: no part colors, no part moves and no
    /// section cut.
    pub(crate) fn photo_model_key(&self) -> u64 {
        let Some(a) = &self.assembly else {
            return 0;
        };
        let styles = self.view3d.styles(&a.parts, true);
        let offsets = App::offsets(&styles);
        let moved = offsets.iter().any(|o| *o != Vec3::ZERO);
        let planes = self.view3d.clip_planes();
        if !self.view3d.part_colors && !moved && planes.is_empty() {
            return 0;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.assembly_rev.hash(&mut h);
        hash_offsets(&mut h, &offsets);
        for p in &planes {
            p.to_array().map(f32::to_bits).hash(&mut h);
        }
        if self.view3d.part_colors {
            for s in &styles {
                s.color.map(f32::to_bits).hash(&mut h);
            }
        }
        h.finish() | 1
    }

    /// What the photo renders: the mesh, or with part colors on, moved parts
    /// or a section cut, the assembly with each part moved, in its color and
    /// cut. The moved
    /// mesh stays in a cache, so the path tracer keeps its geometry.
    pub(crate) fn photo_model(&mut self) -> Option<pathtrace::Model> {
        let mesh = self.mesh.clone()?;
        if self.photo_model_key() == 0 {
            return Some(mesh.into());
        }
        let a = self.assembly.clone()?;
        let offsets = App::offsets(&self.view3d.styles(&a.parts, true));
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.assembly_rev.hash(&mut h);
        hash_offsets(&mut h, &offsets);
        let key = h.finish();
        let mesh = match &self.view3d.photo_mesh {
            Some((k, m)) if *k == key => m.clone(),
            _ => {
                let m = a.moved(&offsets);
                self.view3d.photo_mesh = Some((key, m.clone()));
                m
            }
        };
        let paint = self.view3d.part_colors.then(|| {
            let colors: Vec<[u8; 3]> = (a.parts.iter().enumerate())
                .map(|(i, p)| self.view3d.color(i, p))
                .collect();
            Arc::new(a.paint(&colors))
        });
        let clip = self.photo_clip(&offsets);
        Some(pathtrace::Model { mesh, paint, clip })
    }

    /// The "Parts" card of the Parts tab at the left: the part count of the
    /// object and the part colors. The card of the selected part is in the
    /// Model tab (`part_card.rs`).
    pub(crate) fn parts_card(&mut self, ui: &mut egui::Ui) {
        let Some(a) = self.assembly.clone().filter(|a| !a.parts.is_empty()) else {
            return;
        };
        let refs = a.references();
        let n = a.parts.len() - refs;
        // The parts with Printable off.
        let off = (a.parts.iter())
            .filter(|p| !p.reference && !self.opt.state.printed(&p.name))
            .count();
        let mut count = if n - off == 1 {
            "1 part".to_string()
        } else {
            format!("{} parts", n - off)
        };
        if refs + off > 0 {
            count.push_str(&format!(", {} not printed", refs + off));
        }
        let how = if n == 1 {
            "The model is one solid."
        } else if a.kind == crate::assembly::Kind::Colors {
            "The parts of the multicolor part list."
        } else if a.kind == crate::assembly::Kind::Labeled {
            "The parts of the part list. Each solid is one part."
        } else if a.kind == crate::assembly::Kind::Marked {
            "Each part that the model names with the CgeoCAD library is one part."
        } else if a.parts.iter().any(|p| p.source > 0 && !p.reference) {
            // The module split gives one source for each module.
            "Each solid of each module is one part."
        } else {
            "Each separate solid is one part."
        };
        let groups = name_groups(&a);
        let mut info = format!("{count}. {how}");
        if groups.iter().any(|(_, n)| *n > 1) {
            info.push('\n');
            for (name, n) in &groups {
                info.push_str(&format!("\n{n} × {name}"));
            }
        }
        if refs > 0 {
            info.push_str(
                " The parts with a % mark in the model show in gray. They are not printed or \
                 exported.",
            );
        }
        info.push_str(
            "\n\nPart colors gives each part its own color. Colors… sets the color of each part.\
             \n\nThe Model tab at the right shows the selected part.",
        );
        ui::card(ui, |ui| {
            if !self.card_head_info(ui, "Parts", &count, &info) {
                return;
            }
            if let Some(job) = &self.parts_job {
                ui.label(ui::dim(job.note));
            }
            ui.add_space(2.0);
            // The switch and the color window on one row.
            ui.horizontal(|ui| {
                ui.label("Part colors");
                ui::toggle(ui, &mut self.view3d.part_colors)
                    .on_hover_text("Show each part in its own color");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let colors = egui::Button::new("Colors…").min_size(Vec2::new(110.0, 30.0));
                    if ui
                        .add(colors)
                        .on_hover_text("Select a color for each part")
                        .clicked()
                    {
                        self.view3d.colors_open = true;
                    }
                });
            });
        });
        ui.add_space(4.0);
    }

    /// The "Explode" card of the Parts tab at the left: moves the parts
    /// away from each other. The Model and the Render tabs show the
    /// explode. A change of the distance or the direction turns it on.
    pub(crate) fn explode_card(&mut self, ui: &mut egui::Ui) {
        // One part has nothing to move: no card.
        let Some(a) = self.assembly.clone().filter(|a| a.parts.len() > 1) else {
            return;
        };
        let note = if !self.view3d.explode || a.parts.len() < 2 {
            "Off".to_string()
        } else {
            let (d, _) = self.view3d.explode_distance(&a.parts);
            format!("{d:.0} mm, {}", self.view3d.explode_axis.label())
        };
        ui::card(ui, |ui| {
            let info = "Moves the parts away from the center. A change of the distance or the \
                        direction turns the explode on. Press E to turn it on or off.";
            if !self.card_head_info(ui, "Explode", &note, info) {
                return;
            }
            let v = &mut self.view3d;
            ui.horizontal(|ui| {
                ui.label("Explode");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui::toggle(ui, &mut v.explode).on_hover_text("Move the parts apart (E)");
                });
            });
            let (mut d, range) = v.explode_distance(&a.parts);
            if crate::app::setting(ui, "Distance", &mut d, 0.0..=range.max, range.step, " mm") {
                v.explode_mm = Some(d);
                v.explode = true;
            }
            ui.label("Direction");
            let mut axis = v.explode_axis;
            if ui::segmented(ui, &mut axis, &Axis::LIST.map(|a| (a, a.label()))) {
                v.explode_axis = axis;
                v.explode = true;
            }
        });
        ui.add_space(4.0);
    }

    /// The window with the color of each part.
    pub(crate) fn part_colors_window(&mut self, ctx: &egui::Context) {
        if !self.view3d.colors_open {
            return;
        }
        let Some(a) = self.assembly.clone() else {
            self.view3d.colors_open = false;
            return;
        };
        let mut close = false;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line));
        let row_height = 30.0;
        let height = (ctx.content_rect().height() - 220.0).clamp(row_height * 3.0, 420.0);
        let v = &mut self.view3d;
        // One row for each kind of equal parts, then one row for each part
        // without a kind. The reference parts are always gray.
        let rows = crate::app::part_kinds::color_rows(&v.kinds, &a.parts);
        let by_kind = rows.iter().any(|r| r.kind.is_some());
        let modal = egui::Modal::new(egui::Id::unique("part_colors"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.heading("Part colors");
                ui.add_space(4.0);
                let mut text = "The colors show in the 3D view and in the photo. The export does \
                                not change."
                    .to_string();
                if by_kind {
                    text.push_str(
                        " Equal parts have one color. The Part card of a selected part sets \
                         a color for that part only.",
                    );
                }
                ui.add(egui::Label::new(ui::dim(text)).wrap());
                ui.add_space(10.0);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show_rows(ui, row_height, rows.len(), |ui, range| {
                        ui::bar_room(ui, |ui| {
                            for r in &rows[range] {
                                let row = Vec2::new(ui.available_width(), row_height);
                                let ltr = egui::Layout::left_to_right(egui::Align::Center);
                                ui.allocate_ui_with_layout(row, ltr, |ui| {
                                    ui.spacing_mut().interact_size = Vec2::new(36.0, 22.0);
                                    let mut color = v.row_color(r, &a.parts);
                                    if ui.color_edit_button_srgb(&mut color).changed() {
                                        v.set_row_color(r, &a.parts, color);
                                    }
                                    ui.add_space(4.0);
                                    let rtl = egui::Layout::right_to_left(egui::Align::Center);
                                    ui.with_layout(rtl, |ui| {
                                        let reset = ui::secondary("Reset");
                                        if ui
                                            .add_enabled(v.row_has_custom(r, &a.parts), reset)
                                            .on_hover_text("Use the default color")
                                            .clicked()
                                        {
                                            v.reset_row(r, &a.parts);
                                        }
                                        // A kind tells the parts with their own
                                        // color. A single part shows its volume.
                                        let own = v.row_exceptions(r, &a.parts);
                                        let note = match r.kind {
                                            Some(_) if own > 0 => crate::app::plural_of(
                                                own,
                                                "own color",
                                                "own colors",
                                            ),
                                            Some(_) => String::new(),
                                            None => volume(a.parts[r.parts[0]].volume),
                                        };
                                        ui.label(ui::dim(note));
                                        // The name gets the room that is left.
                                        let ltr = egui::Layout::left_to_right(egui::Align::Center);
                                        ui.with_layout(ltr, |ui| {
                                            ui.add(egui::Label::new(&r.label).truncate())
                                                .on_hover_text(&r.label);
                                        });
                                    });
                                });
                            }
                        });
                    });
                ui.add_space(12.0);
                let row = Vec2::new(ui.available_width(), 34.0);
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, rtl, |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    close = ui.add(ui::primary("Close")).clicked();
                    if ui
                        .add_enabled(v.any_custom(), ui::secondary("Reset all"))
                        .clicked()
                    {
                        v.reset_colors();
                    }
                });
            });
        if close || modal.should_close() {
            self.view3d.colors_open = false;
        }
    }
}
