//! The Parameters tab: the groups of parameters with their controls, and
//! the header of a group with its reset button.

use crate::app::*;

impl App {
    pub(crate) fn param_panel(&mut self, ui: &mut egui::Ui) {
        // The scroll area goes to the edges of the panel, so that its scroll
        // bar is in the side margin and not on the cards. The rows above it
        // get the side margin here.
        let has_model = egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(ui::PANEL_PAD, 0))
            .show(ui, |ui| self.param_head(ui))
            .inner;
        if !has_model {
            return;
        }
        let mut changed = false;
        ui::scroll(ui, ui::PANEL_PAD, |ui| {
            let mut groups: Vec<String> = Vec::new();
            for p in &self.params {
                if !groups.contains(&p.group) {
                    groups.push(p.group.clone());
                }
            }
            for g in groups {
                // Open all or Close all in the header of the panel.
                if let Some(closed) = fold::command(ui.ctx()) {
                    if closed {
                        self.collapsed.insert(g.clone());
                    } else {
                        self.collapsed.remove(&g);
                    }
                }
                let open = !self.collapsed.contains(&g);
                let edited = self
                    .params
                    .iter()
                    .filter(|p| p.group == g && p.changed())
                    .count();
                // The plugins whose modules get a value of the group.
                let users: Vec<String> = (self.plugins.feeds.iter())
                    .filter(|(_, names)| {
                        (self.params.iter()).any(|p| p.group == g && names.contains(&p.name))
                    })
                    .map(|(name, _)| name.clone())
                    .collect();
                ui::card(ui, |ui| {
                    if ui::group_header(ui, &g, open, edited, &users).clicked() {
                        if open {
                            self.collapsed.insert(g.clone());
                        } else {
                            self.collapsed.remove(&g);
                        }
                    }
                    fold::seen(ui.ctx(), !self.collapsed.contains(&g));
                    if open {
                        ui.add_space(6.0);
                        for p in self.params.iter_mut().filter(|p| p.group == g) {
                            changed |= param_row(ui, p);
                        }
                    }
                });
                ui.add_space(4.0);
            }

            let defs = params::defines(&self.params);
            if !defs.is_empty() && ui.add(ui::secondary("Copy as -D arguments")).clicked() {
                let s: Vec<String> = defs.iter().map(|d| format!("-D '{d}'")).collect();
                ui.ctx().copy_text(s.join(" "));
                self.toast = Some(("Copied -D arguments".into(), Instant::now()));
            }
            ui.add_space(12.0);
        });
        if changed {
            self.dirty_since = Some(Instant::now());
            self.mark_set_edited();
        }
    }

    /// The rows above the parameter groups: the object of a project with
    /// two or more objects, and the parameter sets. False when no model
    /// shows.
    pub(crate) fn param_head(&mut self, ui: &mut egui::Ui) -> bool {
        if self.project.is_none() {
            ui::card(ui, |ui| {
                ui.label("Open a .scad file, or drop one on the window.");
                if ui.add(ui::primary("Open file")).clicked() {
                    self.pick_file();
                }
            });
            return false;
        }
        self.object_picker(ui);
        if self.file.is_none() {
            self.no_params_card(ui);
            return false;
        }
        self.listed_notice(ui);
        // The notices of the model: a plugin that the model can use, the
        // line of the core library. A plugin that the model needs shows
        // above each tab (`left_panel`).
        self.offer_notices(ui);
        self.core_use_card(ui);
        if !self.params.is_empty() {
            self.sets_bar(ui);
            ui.add_space(4.0);
        }
        if self.params.is_empty() {
            // The text tells how the file gets a parameter.
            ui::card(ui, |ui| {
                let text = "This file has no parameters. A value at the top of the file is a \
                            parameter, for example:\nwidth = 40; // [10:100]\nModel > Edit \
                            source opens the file.";
                ui.add(egui::Label::new(ui::dim(text)).wrap())
            });
        }
        true
    }

    /// Sets all values back to the model defaults.
    pub(crate) fn reset_all_button(&mut self, ui: &mut egui::Ui, size: f32) {
        let any = self.params.iter().any(|p| p.changed());
        let reset = ui
            .add_enabled_ui(any, |ui| {
                ui::icon_button(ui, ui::Icon::Reset, size, false)
                    .on_hover_text("Reset all: set all values back to the model defaults")
            })
            .inner;
        if reset.clicked() {
            for p in &mut self.params {
                p.value = p.default.clone();
            }
            self.dirty_since = Some(Instant::now());
            self.mark_set_edited();
        }
    }
}

/// One parameter row. Returns true when the value changed. The label line
/// and the control sit close together, so that more parameters fit.
pub(crate) fn param_row(ui: &mut egui::Ui, p: &mut Param) -> bool {
    ui.scope(|ui| {
        let sp = ui.spacing_mut();
        sp.item_spacing.y = 2.0;
        sp.interact_size.y = 20.0;
        param_lines(ui, p)
    })
    .inner
}

pub(crate) fn param_lines(ui: &mut egui::Ui, p: &mut Param) -> bool {
    let before = p.value.clone();
    // The description is the label when the file has one. Line 1 holds the
    // label and the inline value, line 2 the slider, list or text field.
    // A unit at the end of the description shows after the value, not in
    // the label.
    let (text, unit) = match (&p.value, &p.widget) {
        (Value::Num(_), Widget::Slider { .. } | Widget::Plain) => {
            cgeocad_params::unit::label_and_unit(&p.description)
        }
        // A list or a text field does not show a unit: the label keeps it.
        _ => (p.description.as_str(), None),
    };
    let label = if text.is_empty() {
        humanize(&p.name)
    } else {
        text.to_string()
    };
    let suffix = match &unit {
        Some(Unit::Plain(u)) => cgeocad_params::unit::suffix(u),
        _ => String::new(),
    };
    let changed = p.changed();
    let step = p.step();
    let decimals = decimals(step);

    ui.horizontal(|ui| {
        if changed {
            let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 6.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 3.0, ui::ACCENT);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Inline value widgets for sliders, numbers and switches.
            match (&mut p.value, &p.widget) {
                (Value::Num(n), Widget::Slider { min, max, .. }) => {
                    ui.add(
                        egui::DragValue::new(n)
                            .speed(step)
                            .range(*min..=*max)
                            .max_decimals(decimals)
                            .min_decimals(decimals.min(1))
                            .suffix(suffix.as_str()),
                    );
                }
                (Value::Num(n), Widget::Plain) => {
                    ui.add(
                        egui::DragValue::new(n)
                            .speed(step)
                            .max_decimals(decimals)
                            .suffix(suffix.as_str()),
                    );
                }
                (Value::Bool(b), _) => {
                    ui::toggle(ui, b);
                }
                _ => {}
            }
            // A value in steps shows its length at the left of the value:
            // 578.9 mm for 7 steps. The value fields of all rows stay in
            // one column.
            if let (Value::Num(n), Some(u)) = (&p.value, &unit)
                && let (Some(length), Some(formula)) = (u.length_of(*n), u.formula(*n))
            {
                ui.label(ui::dim(length).size(12.5)).on_hover_text(formula);
            }
            // The icon of the app: the font has no arrow sign for it.
            if changed
                && ui::icon_button(ui, ui::Icon::Reset, 22.0, false)
                    .on_hover_text(format!("Reset to {}", p.default.to_scad()))
                    .clicked()
            {
                p.value = p.default.clone();
            }
            // The label gets the space the values leave. A long description
            // is cut short and shows in full on hover.
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(&label).size(14.0)).truncate())
                    .on_hover_text(&p.name);
            });
        });
    });

    let full = ui.available_width();
    match (&mut p.value, &p.widget) {
        (Value::Num(n), Widget::Slider { min, max, .. }) => {
            ui.spacing_mut().slider_width = full;
            ui.add(
                egui::Slider::new(n, *min..=*max)
                    .step_by(step)
                    .show_value(false),
            );
        }
        (Value::Num(n), Widget::Dropdown(opts)) => {
            let cur = opts
                .iter()
                .find(|(v, _)| *v == Value::Num(*n))
                .map(|o| o.1.clone())
                .unwrap_or(Value::Num(*n).to_scad());
            egui::ComboBox::from_id_salt(&p.name)
                .selected_text(cur)
                .width(full)
                .truncate()
                .show_ui(ui, |ui| {
                    for (v, l) in opts {
                        if let Value::Num(x) = v {
                            ui.selectable_value(n, *x, l);
                        }
                    }
                });
        }
        (Value::Str(s), Widget::Dropdown(opts)) => {
            let cur = opts
                .iter()
                .find(|(v, _)| *v == Value::Str(s.clone()))
                .map(|o| o.1.clone())
                .unwrap_or(s.clone());
            egui::ComboBox::from_id_salt(&p.name)
                .selected_text(cur)
                .width(full)
                .truncate()
                .show_ui(ui, |ui| {
                    for (v, l) in opts {
                        if let Value::Str(x) = v {
                            ui.selectable_value(s, x.clone(), l);
                        }
                    }
                });
        }
        (Value::Str(s), w) => {
            let mut edit = egui::TextEdit::singleline(s)
                .desired_width(full)
                .margin(Vec2::new(10.0, 7.0));
            if let Widget::TextMax(n) = w {
                edit = edit.char_limit(*n);
            }
            ui.add(edit);
        }
        (Value::Vec(v), w) => {
            let range = match w {
                Widget::Slider { min, max, .. } => *min..=*max,
                _ => f64::MIN..=f64::MAX,
            };
            let n = v.len().max(1) as f32;
            let each = (full - (n - 1.0) * 8.0) / n;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (i, x) in v.iter_mut().enumerate() {
                    let axis = ["x", "y", "z", "w"][i.min(3)];
                    ui.add_sized(
                        Vec2::new(each, 30.0),
                        egui::DragValue::new(x)
                            .speed(step)
                            .range(range.clone())
                            .max_decimals(decimals)
                            .prefix(format!("{axis}  ")),
                    );
                }
            });
        }
        _ => {}
    }
    match &mut p.value {
        Value::Num(n) => *n = params::clean(*n),
        Value::Vec(v) => v.iter_mut().for_each(|n| *n = params::clean(*n)),
        _ => {}
    }
    !params::same(&p.value, &before)
}
