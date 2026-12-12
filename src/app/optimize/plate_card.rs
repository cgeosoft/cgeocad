use super::*;

impl App {
    // ------------------------------------------------------------- cards ----

    /// The Optimize tab.
    pub(crate) fn optimize_panel(&mut self, ui: &mut egui::Ui) {
        let before = (self.settings, self.opt.limits);
        ui::scroll(ui, ui::PANEL_PAD, |ui| {
            self.plate_card(ui);
            self.orientation_card(ui);
            self.fixes_card(ui);
            self.check_card(ui);
            self.layers_card(ui);
            self.printer_card(ui);
            self.print_settings_card(ui);
        });
        if self.settings != before.0 {
            self.slice_dirty_since = Some(Instant::now());
            self.slice_for_rev = u64::MAX;
        }
    }

    pub(crate) fn plate_card(&mut self, ui: &mut egui::Ui) {
        let o = self.opt.outcome.clone();
        let note = match &o {
            Some(o) => plural(o.instances.len(), "copy", "copies"),
            None => String::new(),
        };
        ui::card(ui, |ui| {
            let info = "All print parts go on one plate. The print area sets the bed, the fit \
                        of each part and the splits. When the parts need more room than the \
                        bed, some are outside it: the slicer arranges them on its plates. The \
                        slicer also sets the number of copies.\n\n\
                        The switch of a part puts it on the plate. The split button opens the \
                        split of a part that is too large, or of a split part.";
            if !self.card_head_info(ui, "Plate", &note, info) {
                return;
            }
            // The progress row shows only while the card has no plate. With
            // a plate, the rows stay and the 3D view shows the progress, so
            // that the cards below do not move at each change.
            if o.is_none() {
                if self.parts_job.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Finding the parts…");
                    });
                } else if let Some(t) = self.opt.run_seconds() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("Preparing the plate…  {t:.1} s"));
                    });
                } else if self.mesh.is_none() {
                    ui.label(ui::dim("Build the model first."));
                }
            }
            if let Some(e) = &self.opt.error {
                ui.add(egui::Label::new(RichText::new(e).color(ui::c().danger).size(12.5)).wrap());
            }
            let Some(o) = o else {
                return;
            };
            // All parts or one part.
            let mut names: Vec<String> = Vec::new();
            for p in &o.parts {
                let n = p.piece.as_ref().map_or(&p.name, |(parent, _)| parent);
                if !names.contains(n) {
                    names.push(n.clone());
                }
            }
            let mut only = self.opt.state.only.clone();
            egui::ComboBox::from_id_salt("plate-only")
                .selected_text(only.clone().unwrap_or_else(|| "All parts".into()))
                .width(ui.available_width())
                .truncate()
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut only, None, "All parts");
                    for n in &names {
                        ui.selectable_value(&mut only, Some(n.clone()), n);
                    }
                });
            if only != self.opt.state.only {
                self.opt.state.only = only;
            }
            ui.add_space(4.0);
            for (k, p) in o.parts.iter().enumerate() {
                self.part_row(ui, &o, k);
                // After the pieces of a split part: its split, when it is open.
                let parent = p.piece.as_ref().map(|(parent, _)| parent);
                let next =
                    (o.parts.get(k + 1)).and_then(|q| q.piece.as_ref().map(|(parent, _)| parent));
                if let Some(parent) = parent
                    && Some(parent) != next
                    && self.opt.split_open.as_ref() == Some(parent)
                    && let Some(whole) = p.whole.clone()
                {
                    let current = self.opt.state.part(parent).split;
                    self.split_editor(ui, &parent.clone(), &whole, current, None);
                }
            }
            // Errors that are not of one part.
            for e in &o.errors {
                if !o
                    .parts
                    .iter()
                    .any(|p| e.starts_with(&format!("{}: ", p.name)))
                {
                    ui.add(
                        egui::Label::new(RichText::new(e).color(ui::c().danger).size(12.5)).wrap(),
                    );
                }
            }
        });
        ui.add_space(4.0);
    }

    /// One print part in the Plate card, on one row: the color, the name,
    /// the split button of a part that is too large or split, and the
    /// switch that puts the part on the plate. The size and the state are
    /// in the hover text of the name.
    pub(crate) fn part_row(&mut self, ui: &mut egui::Ui, o: &pipeline::Outcome, k: usize) {
        let p = &o.parts[k];
        let name = p.name.clone();
        let ps = self.opt.state.part(&name);
        let selected = self.opt.selected.as_deref() == Some(name.as_str());
        // The split belongs to the whole part.
        let split_of = p.piece.as_ref().map_or(&name, |(parent, _)| parent).clone();
        let too_large = !p.fits && ps.include && p.piece.is_none();
        let can_split = too_large || p.piece.is_some();
        let open = can_split && self.opt.split_open.as_ref() == Some(&split_of);
        let (status, color) = if !ps.include {
            ("Not printed".to_string(), ui::c().dim)
        } else if p.copies == 0 {
            ("Not on the plate".to_string(), ui::c().dim)
        } else if !p.fits {
            ("Too large for the print area".to_string(), ui::c().danger)
        } else if p.issues.is_empty() {
            ("Fits".to_string(), ui::c().text)
        } else {
            let n = plural(p.issues.len(), "problem", "problems");
            (format!("Fits. {n}: see the Check card."), ui::c().text)
        };
        let mut hover = size_text(opt::bounds_or_zero(&p.mesh).size());
        if let Some((parent, label)) = &p.piece {
            hover = format!("Piece {label} of {parent}. {hover}");
        }
        if p.count > 1 {
            hover = format!("{} in the model. {hover}", p.count);
        }
        hover = format!("{hover}\n{status}");
        if !p.report.skipped.is_empty() {
            hover = format!("{hover}\nSkipped:\n{}", p.report.skipped.join("\n"));
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
            ui.painter()
                .circle_filled(r.center(), 5.0, rgb(part_color(k)));
            let rtl = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(rtl, |ui| {
                let mut include = ps.include;
                if ui::toggle(ui, &mut include)
                    .on_hover_text("Print this part")
                    .changed()
                {
                    self.opt.part_mut(&name).include = include;
                }
                if can_split {
                    let tip = if p.piece.is_some() {
                        format!("Change the split of {split_of}")
                    } else {
                        "Too large for the print area. Split the part.".to_string()
                    };
                    let b = ui::icon_button(ui, ui::Icon::Split, 22.0, open || too_large);
                    if b.on_hover_text(tip).clicked() {
                        self.opt.split_open = (!open).then(|| split_of.clone());
                    }
                }
                let ltr = egui::Layout::left_to_right(egui::Align::Center);
                ui.with_layout(ltr, |ui| {
                    let label = if p.count > 1 {
                        format!("{name} ×{}", p.count)
                    } else {
                        name.clone()
                    };
                    let resp = ui.add(
                        egui::Button::new(RichText::new(label).color(color))
                            .selected(selected)
                            .frame(false)
                            .truncate(),
                    );
                    if resp.on_hover_text(hover).clicked() {
                        self.opt.selected = if selected { None } else { Some(name.clone()) };
                        self.opt.issue = None;
                    }
                });
            });
        });
        for e in o
            .errors
            .iter()
            .filter(|e| e.starts_with(&format!("{name}: ")))
        {
            ui.add(egui::Label::new(RichText::new(e).color(ui::c().danger).size(12.5)).wrap());
        }
        if open && p.piece.is_none() {
            let (model, proposal) = (p.model.clone(), p.proposal.clone());
            self.split_editor(ui, &name, &model, None, proposal);
        }
    }

    /// The split of the part `name`: the joint, the clearance, the cuts and
    /// the sizes of the pieces. `model` is the whole part in the model
    /// frame. A part that is not split yet starts from the `proposal`, and
    /// Split cuts it. A split part starts from its `current` split: Apply
    /// cuts it again with the changed values, and Remove split puts the
    /// whole part back.
    pub(crate) fn split_editor(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        model: &Mesh,
        current: Option<split::Split>,
        proposal: Option<split::Split>,
    ) {
        let base = current.clone().or(proposal);
        let Some(mut draft) = self.opt.drafts.get(name).cloned().or(base) else {
            ui.add(
                egui::Label::new(ui::dim(
                    "No parallel cuts make it fit. Turn it with a custom orientation, or use a \
                     larger print area.",
                ))
                .wrap(),
            );
            return;
        };
        let before = draft.clone();
        let area = self.opt.state.area;
        egui::Frame::NONE
            .fill(ui::c().input)
            .corner_radius(8)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let title = match &current {
                        Some(_) => format!("Split of {name}"),
                        None => "Split".to_string(),
                    };
                    ui.add(egui::Label::new(RichText::new(title).strong()).truncate());
                    if current.is_some() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(ui::secondary("Remove split"))
                                .on_hover_text("Put the whole part back on the plate")
                                .clicked()
                            {
                                self.opt.part_mut(name).split = None;
                                self.opt.drafts.remove(name);
                            }
                        });
                    }
                });
                split_values(ui, &mut draft, model, name);
                let sizes = split::piece_sizes(model, &draft);
                for (i, s) in sizes.iter().enumerate() {
                    let fits = box_fits(*s, &area);
                    let text = format!("{}/{}: {}", i + 1, sizes.len(), size_text(*s));
                    let color = if fits { ui::c().dim } else { ui::c().danger };
                    ui.label(RichText::new(text).color(color).size(12.5));
                }
                ui.horizontal(|ui| {
                    let changed = current.as_ref() != Some(&draft);
                    let (label, tip) = if current.is_some() {
                        ("Apply", "Cut the part again with these values")
                    } else {
                        ("Split", "Cut the part into pieces with these values")
                    };
                    if ui
                        .add_enabled(changed, ui::primary(label))
                        .on_hover_text(tip)
                        .clicked()
                    {
                        self.opt.part_mut(name).split = Some(draft.clone());
                        self.opt.drafts.remove(name);
                        self.opt.selected = None;
                    }
                    if self.opt.drafts.contains_key(name)
                        && ui.add(ui::secondary("Reset")).clicked()
                    {
                        self.opt.drafts.remove(name);
                    }
                });
            });
        if draft != before {
            // A new joint gets new cut positions.
            if draft.joint != before.joint
                && let Some(again) = split::propose_with(model, &area, draft.joint, draft.values)
            {
                draft = again;
            }
            if current.as_ref() == Some(&draft) {
                self.opt.drafts.remove(name);
            } else {
                self.opt.drafts.insert(name.to_string(), draft);
            }
        }
    }
}

pub(crate) fn joint_label(j: split::Joint) -> &'static str {
    match j {
        split::Joint::Flat => "Flat",
        split::Joint::Pins => "Pins",
        split::Joint::Dovetail => "Dovetail",
    }
}

/// The joint, the clearance and the cut positions of a split.
pub(crate) fn split_values(ui: &mut egui::Ui, sp: &mut split::Split, model: &Mesh, id: &str) {
    let options = split::Joint::ALL.map(|j| (j, joint_label(j)));
    ui::segmented(ui, &mut sp.joint, &options);
    ui.horizontal(|ui| {
        ui.label(ui::dim("Clearance"));
        ui.add(
            egui::DragValue::new(&mut sp.values.clearance)
                .range(0.0..=2.0)
                .speed(0.01)
                .max_decimals(2)
                .suffix(" mm"),
        )
        .on_hover_text("The total gap of the joint. Each side gets one half.");
    });
    let b = opt::bounds_or_zero(model);
    for (i, c) in sp.cuts.iter_mut().enumerate() {
        let axis = ["x", "y", "z"][c.axis.min(2)];
        ui.push_id((id, i), |ui| {
            ui.horizontal(|ui| {
                ui.label(ui::dim(format!("Cut {} at {axis}", i + 1)));
                ui.add(
                    egui::DragValue::new(&mut c.at)
                        .range(b.min[c.axis.min(2)]..=b.max[c.axis.min(2)])
                        .speed(0.5)
                        .max_decimals(1)
                        .suffix(" mm"),
                );
            });
        });
    }
}
