use super::*;

impl App {
    pub(crate) fn orientation_card(&mut self, ui: &mut egui::Ui) {
        let name = self.opt.selected.clone();
        let note = match &name {
            Some(n) => match self.opt.state.part(n).orientation.choice {
                orient::Choice::Model => "Model".to_string(),
                orient::Choice::Auto => "Auto".to_string(),
                orient::Choice::Face(_) => "Face".to_string(),
            },
            None => String::new(),
        };
        ui::card(ui, |ui| {
            let info = "Custom orientation off: the part keeps the rotation of the model.\n\n\
                        Auto: CgeoCAD puts the part on its best face.\n\n\
                        Select face: click a face of the part in the 3D view. That face goes on \
                        the bed.";
            if !self.card_head_info(ui, "Orientation", &note, info) {
                return;
            }
            let Some(name) = name else {
                ui.label(ui::dim(
                    "Select a part in the Plate card or in the 3D view.",
                ));
                return;
            };
            let pp = (self.opt.outcome.as_ref())
                .and_then(|o| o.parts.iter().find(|p| p.name == name).cloned());
            ui.label(RichText::new(&name).strong());
            let mut o = self.opt.state.part(&name).orientation;
            let before = o;
            let mut custom = o.choice != orient::Choice::Model;
            ui.horizontal(|ui| {
                ui.label("Custom orientation");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui::toggle(ui, &mut custom).changed() {
                        if custom {
                            o.choice = orient::Choice::Auto;
                        } else {
                            o.choice = orient::Choice::Model;
                            o.quarter_turns = 0;
                        }
                    }
                });
            });
            if custom {
                let mut face = matches!(o.choice, orient::Choice::Face(_));
                if ui::segmented(ui, &mut face, &[(false, "Auto"), (true, "Select face")]) {
                    o.choice = if face {
                        // The face that is on the bed now, until a click.
                        let down = pp.as_ref().map_or(Vec3::NEG_Z, |p| {
                            model_normal(Vec3::NEG_Z, Mat4::IDENTITY, p.matrix)
                        });
                        orient::Choice::Face(down)
                    } else {
                        orient::Choice::Auto
                    };
                    self.opt.view = PlateView::Plate;
                }
                if face {
                    ui.add(
                        egui::Label::new(ui::dim(
                            "Click a face of the part in the 3D view. That face goes on the bed.",
                        ))
                        .wrap(),
                    );
                }
                ui.horizontal(|ui| {
                    if ui
                        .add(ui::secondary("Turn 90°"))
                        .on_hover_text("Turn the part by 90 degrees about z")
                        .clicked()
                    {
                        o.quarter_turns = (o.quarter_turns + 1) % 4;
                    }
                    if !o.quarter_turns.is_multiple_of(4) {
                        ui.label(ui::dim(format!("{}°", 90 * (o.quarter_turns % 4) as u32)));
                    }
                });
            }
            if o != before {
                self.opt.part_mut(&name).orientation = o;
            }
        });
        ui.add_space(4.0);
    }

    pub(crate) fn fixes_card(&mut self, ui: &mut egui::Ui) {
        let counts = (self.opt.outcome.as_ref()).map(|o| fix_counts(o));
        let f = self.opt.state.fixes;
        let on = [
            f.teardrops,
            f.bridges,
            f.chamfer,
            f.brim,
            f.ears,
            f.hole_size,
        ]
        .iter()
        .filter(|b| **b)
        .count();
        let note = if on == 0 {
            "Off".to_string()
        } else {
            format!("{on} on")
        };
        let mut info = None;
        ui::card(ui, |ui| {
            if !self.card_head(ui, "Print fixes", &note) {
                return;
            }
            let c = counts.clone().unwrap_or_default();
            let done = |n: usize, one: &str, many: &str| {
                if counts.is_some() {
                    plural(n, one, many)
                } else {
                    String::new()
                }
            };
            let f = &mut self.opt.state.fixes;
            fix_row(
                ui,
                &mut info,
                "Teardrop holes",
                &mut f.teardrops,
                &done(c.teardrops, "hole", "holes"),
                "Round holes with a horizontal axis get a 45 degree point at the top.",
            );
            fix_row(
                ui,
                &mut info,
                "Hole size",
                &mut f.hole_size,
                &done(c.holes, "hole", "holes"),
                "Round holes with a vertical axis print too small. They get the diameter of the model, plus a value.",
            );
            if f.hole_size {
                ui.horizontal(|ui| {
                    ui.label(ui::dim("Add to diameter"));
                    ui.add(
                        egui::DragValue::new(&mut f.hole_add)
                            .range(0.0..=1.0)
                            .speed(0.01)
                            .max_decimals(2)
                            .suffix(" mm"),
                    );
                });
                ui.add(
                    egui::Label::new(ui::dim("Set the X-Y hole compensation of the slicer to 0."))
                        .wrap(),
                );
            }
            fix_row(
                ui,
                &mut info,
                "Bridges",
                &mut f.bridges,
                &done(c.bridges, "fixed", "fixed"),
                "Bridged ceilings start on straight edges.",
            );
            if f.bridges {
                ui.horizontal(|ui| {
                    ui.label(ui::dim("Hole above"));
                    ui::segmented(
                        ui,
                        &mut f.hole_above,
                        &[
                            (fixes::HoleAbove::Sacrificial, "Sacrificial"),
                            (fixes::HoleAbove::Stepped, "Stepped"),
                        ],
                    );
                });
                if f.hole_above == fixes::HoleAbove::Sacrificial {
                    ui.horizontal(|ui| {
                        ui.label(ui::dim("Sacrificial layers"));
                        ui.add(egui::DragValue::new(&mut f.sacrificial_layers).range(1..=10));
                    });
                }
            }
            fix_row(
                ui,
                &mut info,
                "Bed chamfer",
                &mut f.chamfer,
                &done(c.chamfers, "part", "parts"),
                "A 45 degree chamfer of the bed edges, in whole layers.",
            );
            if f.chamfer {
                ui.horizontal(|ui| {
                    ui.label(ui::dim("Size"));
                    ui.add(
                        egui::DragValue::new(&mut f.chamfer_mm)
                            .range(0.1..=2.0)
                            .speed(0.05)
                            .max_decimals(2)
                            .suffix(" mm"),
                    );
                });
                ui.add(
                    egui::Label::new(ui::dim(
                        "Set the elephant foot compensation of the slicer to 0.",
                    ))
                    .wrap(),
                );
            }
            fix_row(
                ui,
                &mut info,
                "Brim on small islands",
                &mut f.brim,
                &done(c.brims, "brim", "brims"),
                "A one-layer brim on small first-layer islands.",
            );
            if f.brim {
                ui.horizontal(|ui| {
                    ui.label(ui::dim("Width"));
                    ui.add(
                        egui::DragValue::new(&mut f.brim_w)
                            .range(1.0..=20.0)
                            .speed(0.5)
                            .suffix(" mm"),
                    );
                    ui.label(ui::dim("Gap"));
                    ui.add(
                        egui::DragValue::new(&mut f.brim_gap)
                            .range(0.2..=5.0)
                            .speed(0.1)
                            .max_decimals(1)
                            .suffix(" mm"),
                    );
                });
            }
            fix_row(
                ui,
                &mut info,
                "Mouse ears",
                &mut f.ears,
                &done(c.ears, "ear", "ears"),
                "A one-layer disk on each sharp bed corner of a large part. It holds the corner on the bed.",
            );
            if f.ears {
                ui.horizontal(|ui| {
                    ui.label(ui::dim("Diameter"));
                    ui.add(
                        egui::DragValue::new(&mut f.ear_d)
                            .range(5.0..=30.0)
                            .speed(0.5)
                            .suffix(" mm"),
                    );
                });
                // On its own line: the two values do not fit one line.
                ui.horizontal(|ui| {
                    ui.label(ui::dim("Min size"));
                    ui.add(
                        egui::DragValue::new(&mut f.ear_min)
                            .range(20.0..=300.0)
                            .speed(1.0)
                            .suffix(" mm"),
                    );
                });
            }
            if !c.skipped.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(plural(c.skipped.len(), "place skipped", "places skipped"))
                        .color(ui::c().warning)
                        .size(12.5),
                )
                .on_hover_text(c.skipped.join("\n"));
            }
        });
        if let Some(k) = info {
            self.fix_info = Some(fix_info::FixInfo::new(k));
        }
        ui.add_space(4.0);
    }
}

pub(crate) fn fix_row(
    ui: &mut egui::Ui,
    info: &mut Option<usize>,
    title: &str,
    on: &mut bool,
    count: &str,
    hint: &str,
) {
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(title).on_hover_text(hint);
        if ui::info_button(ui)
            .on_hover_text("What the fix does and why, with pictures")
            .clicked()
        {
            *info = fix_info::index(title);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui::toggle(ui, on).on_hover_text(hint);
            if *on && !count.is_empty() {
                ui.label(ui::dim(count));
            }
        });
    });
}
