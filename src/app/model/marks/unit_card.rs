use super::*;

impl App {
    pub(crate) fn unit_card(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.shown_unit() else { return };
        let Some(m) = &self.marks else { return };
        let Some(unit) = m
            .marks
            .report
            .model
            .units
            .iter()
            .find(|u| u.id == id)
            .cloned()
        else {
            return;
        };
        let saved = self.def.unit(&id).cloned();
        let info = "The values of the unit of the selected part. A change goes to the data of the model \
                    of the model, and the model builds again. The .scad file does not change.";
        let mut edit: Option<(String, Option<Json>)> = None;
        ui::card(ui, |ui| {
            if !self.card_head_info(ui, &format!("Unit {id}"), "", info) {
                return;
            }
            for f in &unit.fields {
                let pending = (self.unit_edit.as_ref())
                    .filter(|e| e.unit == id && e.key == f.key)
                    .map(|e| e.value.clone());
                let shown = pending
                    .clone()
                    .or_else(|| saved.as_ref().and_then(|s| s.get(&f.key).cloned()))
                    .and_then(|v| cgeocad_params::definition::value_text(&v))
                    .or_else(|| f.value.clone())
                    .unwrap_or_else(|| f.default.clone());
                let kind = f.field_type();
                let label = crate::app::humanize(&f.key);
                match &kind {
                    FieldType::Range { min, step, max } => {
                        let mut v: f64 = shown.trim().parse().unwrap_or(*min);
                        if crate::app::setting(ui, &label, &mut v, *min..=*max, *step, "") {
                            edit = Some((f.key.clone(), Some(json_value(&kind, &v.to_string()))));
                        }
                    }
                    FieldType::Choice(list) => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&label).size(14.0));
                            let rtl = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(rtl, |ui| {
                                egui::ComboBox::from_id_salt(("unit", &id, &f.key))
                                    .selected_text(&shown)
                                    .show_ui(ui, |ui| {
                                        for c in list {
                                            if ui.selectable_label(*c == shown, c).clicked() {
                                                edit = Some((
                                                    f.key.clone(),
                                                    Some(json_value(&kind, c)),
                                                ));
                                            }
                                        }
                                    });
                            });
                        });
                    }
                    FieldType::Bool => {
                        let mut on = shown == "true";
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&label).size(14.0));
                            let rtl = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(rtl, |ui| {
                                if ui::toggle(ui, &mut on).changed() {
                                    edit = Some((f.key.clone(), Some(Json::Bool(on))));
                                }
                            });
                        });
                    }
                    FieldType::Text | FieldType::Other(_) => {
                        let mut t = shown.clone();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&label).size(14.0));
                            let resp = ui.text_edit_singleline(&mut t);
                            if resp.changed() {
                                edit = Some((f.key.clone(), Some(json_value(&kind, &t))));
                            }
                        });
                    }
                }
            }
            let any = saved.as_ref().is_some_and(|s| !s.values.is_empty());
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(any, ui::secondary("Defaults"))
                        .on_hover_text("Remove the values of this unit from the data of the model")
                        .clicked()
                    {
                        edit = Some((String::new(), None));
                    }
                });
            });
        });
        ui.add_space(4.0);
        match edit {
            Some((key, None)) if key.is_empty() => {
                let keys: Vec<String> = saved
                    .map(|s| s.values.into_iter().map(|v| v.0).collect())
                    .unwrap_or_default();
                for k in keys {
                    self.save_unit(&id, &k, None);
                }
            }
            Some((key, value)) => {
                ui.ctx().request_repaint_after(UNIT_SETTLE);
                self.unit_edit = Some(UnitEdit {
                    unit: id,
                    key,
                    value: value.unwrap_or(Json::Null),
                    at: Instant::now(),
                });
            }
            None => {}
        }
    }

    /// Saves a waiting unit change when it did not change for a moment.
    pub(crate) fn poll_unit_edit(&mut self, ctx: &egui::Context) {
        let Some(e) = &self.unit_edit else { return };
        let wait = UNIT_SETTLE.saturating_sub(e.at.elapsed());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        let Some(e) = self.unit_edit.take() else {
            return;
        };
        self.save_unit(&e.unit, &e.key, Some(e.value));
    }

    /// Writes a unit value to the data of the model and builds the model again.
    /// `None` removes the value.
    pub(crate) fn save_unit(&mut self, unit: &str, key: &str, value: Option<Json>) {
        if let Err(e) = self.set_unit_value(unit, key, value) {
            self.toast = Some((format!("Cannot set the value: {e}"), Instant::now()));
        }
    }

    /// Checks and writes a unit value, then builds again.
    pub(crate) fn set_unit_value(
        &mut self,
        unit: &str,
        key: &str,
        value: Option<Json>,
    ) -> Result<(), String> {
        let m = self.marks.as_ref().ok_or("The model has no marks")?;
        let units = m.marks.report.model.units.clone();
        let place = self.work_place()?;
        set_unit(&place, &units, unit, key, value).map_err(|e| format!("{e:#}"))?;
        self.load_def();
        self.start_render();
        Ok(())
    }
}
