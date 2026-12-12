use super::*;

impl App {
    /// The problems of the parts on the plate.
    pub(crate) fn issues(&self) -> Vec<(usize, usize)> {
        let Some(o) = &self.opt.outcome else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (k, p) in o.parts.iter().enumerate() {
            if p.copies > 0 {
                out.extend((0..p.issues.len()).map(|j| (k, j)));
            }
        }
        out
    }

    pub(crate) fn check_card(&mut self, ui: &mut egui::Ui) {
        let list = self.issues();
        let note = if self.opt.outcome.is_none() {
            String::new()
        } else if list.is_empty() {
            "None".to_string()
        } else {
            plural(list.len(), "problem", "problems")
        };
        ui::card(ui, |ui| {
            let info = "The problems of the plate. Click a problem to show its faces in the 3D \
                        view.";
            if !self.card_head_info(ui, "Check", &note, info) {
                return;
            }
            let Some(o) = self.opt.outcome.clone() else {
                ui.label(ui::dim("The problems of the plate show here."));
                return;
            };
            if list.is_empty() {
                ui.label(
                    RichText::new("No problems found.")
                        .color(ui::GOOD)
                        .size(13.0),
                );
                return;
            }
            for &(k, j) in list.iter().take(MAX_ISSUES) {
                let p = &o.parts[k];
                let is = &p.issues[j];
                let marked = self.opt.issue == Some((k, j));
                let text =
                    RichText::new(format!("{}  ·  {}", kind_label(is.kind).0, p.name)).size(13.0);
                // The title and its text close together.
                let clicked = ui
                    .scope(|ui| {
                        let sp = ui.spacing_mut();
                        sp.item_spacing.y = 0.0;
                        sp.button_padding.y = 2.0;
                        let clicked = ui
                            .add(
                                egui::Button::new(text)
                                    .selected(marked)
                                    .frame(false)
                                    .truncate(),
                            )
                            .clicked();
                        ui.add(egui::Label::new(ui::dim(&is.text).size(12.5)).wrap());
                        clicked
                    })
                    .inner;
                if clicked {
                    self.opt.selected = Some(p.name.clone());
                    self.opt.issue = Some((k, j));
                    self.opt.view = PlateView::Plate;
                }
            }
            if list.len() > MAX_ISSUES {
                ui.label(ui::dim(format!("And {} more.", list.len() - MAX_ISSUES)));
            }
        });
        ui.add_space(4.0);
    }

    /// True when a new slice of the plate comes soon: a slice or a plate
    /// run is under way, or waits for its settle time.
    pub(crate) fn slice_pending(&self) -> bool {
        self.slice_job.is_some()
            || self.opt.running()
            || self.opt.want.is_some()
            || (self.slice_dirty_since.is_some() && self.opt.outcome.is_some())
    }

    pub(crate) fn layers_card(&mut self, ui: &mut egui::Ui) {
        let current = (self.sliced.clone()).filter(|_| self.sliced_for == self.plate_key());
        // While a new slice comes, the card shows the last slice dim, with a
        // spinner, so that the card keeps its height.
        let stale = current.is_none() && self.slice_pending();
        let sl = current.or_else(|| self.sliced.clone().filter(|_| stale));
        let note = sl.as_ref().filter(|_| !stale).map_or(String::new(), |sl| {
            format!(
                "{}, {:.1} g",
                fmt_duration(sl.stats.seconds),
                sl.stats.grams
            )
        });
        ui::card(ui, |ui| {
            let info = "A rough preview of the layers, for checks. It is not for printing. \
                        Up/Down or PgUp/PgDn change the layer.";
            if !self.card_head_info(ui, "Layers", &note, info) {
                return;
            }
            let mut v = self.opt.view;
            if ui::segmented(
                ui,
                &mut v,
                &[(PlateView::Plate, "Plate"), (PlateView::Layers, "Layers")],
            ) {
                self.opt.view = v;
            }
            ui.add_space(4.0);
            let Some(sl) = sl else {
                ui.horizontal(|ui| {
                    if self.slice_job.is_some() || self.opt.running() {
                        ui.spinner();
                        ui.label("Slicing the plate…");
                    } else {
                        ui.label(ui::dim("The slice of the plate shows here."));
                    }
                });
                return;
            };
            let st = &sl.stats;
            ui.horizontal(|ui| {
                ui.scope(|ui| {
                    if stale {
                        ui.multiply_opacity(STALE_OPACITY);
                    }
                    ui.label(
                        RichText::new(fmt_duration(st.seconds))
                            .size(30.0)
                            .color(ui::ACCENT),
                    );
                });
                if stale {
                    ui.spinner().on_hover_text("Slicing the plate…");
                }
            });
            if stale {
                ui.multiply_opacity(STALE_OPACITY);
            }
            ui.columns(3, |c| {
                stat(&mut c[0], &format!("{:.1} g", st.grams), "weight");
                stat(&mut c[1], &format!("{:.2} m", st.filament_m), "filament");
                stat(&mut c[2], &st.layers.to_string(), "layers");
            });
            ui.add_space(4.0);
            if let Some(l) = sl.layers.get(self.layer) {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}", self.layer + 1)).size(22.0));
                    ui.label(ui::dim(format!(
                        "of {}   ·   z = {:.2} mm",
                        sl.layers.len(),
                        l.z
                    )));
                });
            }
            ui.add_space(2.0);
            egui::Grid::new("legend")
                .num_columns(2)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    for (i, k) in [Kind::OuterWall, Kind::InnerWall, Kind::Infill, Kind::Solid]
                        .into_iter()
                        .enumerate()
                    {
                        ui.horizontal(|ui| {
                            let (r, _) =
                                ui.allocate_exact_size(Vec2::new(10.0, 10.0), egui::Sense::hover());
                            ui.painter()
                                .circle_filled(r.center(), 5.0, rgb(kind_color(k)));
                            ui.label(
                                RichText::new(match k {
                                    Kind::OuterWall => "Outer wall",
                                    Kind::InnerWall => "Inner wall",
                                    Kind::Infill => "Sparse infill",
                                    Kind::Solid => "Solid infill",
                                })
                                .size(13.0),
                            );
                        });
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
        });
        ui.add_space(4.0);
    }
}
