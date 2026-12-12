use super::*;

impl App {
    pub(crate) fn printer_card(&mut self, ui: &mut egui::Ui) {
        let a = self.opt.state.area;
        let note = quantity::sizes(&[a.w as f64, a.d as f64, a.h as f64]);
        ui::card(ui, |ui| {
            let info = "The print area for this model.";
            if !self.card_head_info(ui, "Printer", &note, info) {
                return;
            }
            crate::printer::area_editor(ui, &mut self.opt.state.area, &mut self.opt.area_preset);
        });
        ui.add_space(4.0);
    }

    pub(crate) fn print_settings_card(&mut self, ui: &mut egui::Ui) {
        let s = self.settings;
        let note = format!("{:.2} mm, {:.0} %", s.layer_height, s.infill * 100.0);
        ui::card(ui, |ui| {
            // The exported file does not have these values: the user must
            // not think that the slicer gets them.
            let info = "The values that your slicer uses. CgeoCAD uses them for the layer \
                        preview and the estimate. Layer height, First layer and Line width \
                        also set the size of the print fixes and the thin wall check.\n\n\
                        The exported file does not have these values. Set the same values in \
                        your slicer.";
            if !self.card_head_info(ui, "Print settings", &note, info) {
                return;
            }
            let line = "The exported file does not have these values. Set the same values in \
                        your slicer.";
            ui.add(egui::Label::new(ui::dim(line)).wrap());
            ui.add_space(2.0);
            let s = &mut self.settings;
            setting(
                ui,
                "Layer height",
                &mut s.layer_height,
                0.05..=0.6,
                0.01,
                " mm",
            );
            setting(
                ui,
                "First layer",
                &mut s.first_layer,
                0.05..=0.6,
                0.01,
                " mm",
            );
            setting(ui, "Line width", &mut s.line_width, 0.2..=1.2, 0.01, " mm");
            setting(ui, "Walls", &mut s.walls, 0..=6, 1.0, "");
            let mut pct = s.infill * 100.0;
            if setting(ui, "Infill", &mut pct, 0.0..=100.0, 1.0, " %") {
                s.infill = pct / 100.0;
            }
            setting(
                ui,
                "Top and bottom layers",
                &mut s.solid_layers,
                0..=10,
                1.0,
                "",
            );
            setting(ui, "Speed", &mut s.speed, 10.0..=300.0, 5.0, " mm/s");
            let l = &mut self.opt.limits;
            setting(
                ui,
                "Overhang limit",
                &mut l.overhang_deg,
                20.0..=80.0,
                1.0,
                "°",
            );
            setting(
                ui,
                "Bridge limit",
                &mut l.bridge_mm,
                1.0..=100.0,
                0.5,
                " mm",
            );
            setting(ui, "Gap", &mut self.opt.state.gap, 0.0..=50.0, 0.5, " mm");
            ui.horizontal(|ui| {
                ui.label("Show model ghost");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui::toggle(ui, &mut self.ghost)
                        .on_hover_text("Show the plate in the Layers view");
                });
            });
        });
    }

    // ---------------------------------------------------------- MCP ----

    /// The Optimize state and a summary of the outcome, for the
    /// `get_optimize` tool.
    pub(crate) fn optimize_json(&self) -> Result<Json, String> {
        self.need_model_mesh()?;
        if let Some(e) = &self.opt.error {
            return Err(format!("The print preparation failed: {e}"));
        }
        let o = (self.opt.outcome.as_ref())
            .filter(|_| self.outcome_current())
            .ok_or("The plate is not ready. Call get_optimize again.")?;
        let parts: Vec<Json> = o
            .parts
            .iter()
            .map(|p| {
                let issues: Vec<Json> = (p.issues.iter())
                    .map(|i| json!({ "kind": kind_label(i.kind).1, "text": i.text }))
                    .collect();
                let r = &p.report;
                let mut v = json!({
                    "name": p.name,
                    "count": p.count,
                    "copies": p.copies,
                    "fits": p.fits,
                    "size_mm": opt::bounds_or_zero(&p.mesh).size().to_array(),
                    "orientation": p.state.to_json().get("orient").cloned().unwrap_or(json!("model")),
                    "issues": issues,
                    "fixes": {
                        "teardrops": r.teardrops,
                        "bridges": r.bridges,
                        "brims": r.brims,
                        "ears": r.ears,
                        "holes": r.holes,
                        "chamfer": r.chamfer,
                        "skipped": r.skipped,
                    },
                });
                if let Some((parent, label)) = &p.piece {
                    v["piece"] = json!({ "of": parent, "label": label });
                }
                if let Some(sp) = &p.proposal {
                    let ps = pipeline::PartState {
                        split: Some(sp.clone()),
                        ..pipeline::PartState::default()
                    };
                    v["split_proposal"] = ps.to_json()["split"].clone();
                }
                v
            })
            .collect();
        Ok(json!({
            "state": self.opt.state.to_json(),
            "plate": {
                "copies": o.instances.len(),
                "overflow": o.overflow,
            },
            "summary": summary(o),
            "parts": parts,
            "errors": o.errors,
            "seconds": self.opt.time.map(|t| t.as_secs_f32()),
        }))
    }

    pub(crate) fn need_model_mesh(&self) -> Result<(), String> {
        if self.file.is_none() {
            return Err("No model is open. Call open_model first.".into());
        }
        if self.mesh.is_none() {
            return Err("The model has no mesh yet. Call build first.".into());
        }
        Ok(())
    }

    /// Merges a partial state into the Optimize state (`set_optimize`).
    pub(crate) fn apply_optimize(&mut self, patch: &Json) -> Result<(), String> {
        let st = merged_state(&self.opt.state, patch, self.default_area())?;
        self.opt.state = st;
        Ok(())
    }
}
