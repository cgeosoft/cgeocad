//! The row of the parameter sets at the top of the Parameters tab, with its
//! menu, and the windows that make and delete a set.

use crate::app::*;

impl App {
    /// One box with the set list, its buttons (Save, Reset all
    /// and the set menu) and the description of the active set. The box
    /// sits directly above the parameter groups, because the set gives their
    /// values. The sets are in the data of the model in its project.
    pub(crate) fn sets_bar(&mut self, ui: &mut egui::Ui) {
        if self.file.is_none() {
            return;
        }
        let place_label = self.data_label();
        let mut msg: Option<String> = None;
        let mut gear_rect = egui::Rect::NOTHING;
        let mut pick: Option<Option<String>> = None;
        let mut new_set = false;
        let description = (self.active_set.as_deref())
            .and_then(|n| self.def.set(n))
            .and_then(|s| s.description.clone());
        egui::Frame::NONE
            .fill(ui::c().card)
            .corner_radius(12)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let label = match &self.active_set {
                        Some(n) if self.set_edited => format!("{n} (edited)"),
                        Some(n) => n.clone(),
                        None => "Model defaults".into(),
                    };
                    // Height of a button row. Save and the menu are squares of this size.
                    let sp = ui.spacing();
                    let row = (ui.text_style_height(&egui::TextStyle::Button)
                        + 2.0 * sp.button_padding.y)
                        .max(sp.interact_size.y);
                    // Show 4.5 rows. The half row tells the user that the list scrolls.
                    let list_height = 4.0 * (row + sp.item_spacing.y) + 0.5 * row;
                    // Save, the set menu and Reset all are squares.
                    let width = ui.available_width() - 3.0 * (row + sp.item_spacing.x);
                    // egui keeps the popup size of the first open. A new id for each
                    // number of sets lets the popup take the new size.
                    // egui 0.37 makes the text a few pixels wider. Less padding
                    // keeps the width of 0.8, so that the panel does not grow.
                    let (pad, gap) = (sp.button_padding, sp.icon_spacing);
                    ui.spacing_mut().button_padding.x = pad.x - 2.0;
                    ui.spacing_mut().icon_spacing = gap - 1.0;
                    egui::ComboBox::from_id_salt(("sets", self.sets.len()))
                        .selected_text(label)
                        .width(width)
                        .truncate()
                        .height(list_height)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(self.active_set.is_none(), "Model defaults")
                                .clicked()
                            {
                                pick = Some(None);
                            }
                            for n in &self.sets {
                                if ui
                                    .selectable_label(self.active_set.as_ref() == Some(n), n)
                                    .clicked()
                                {
                                    pick = Some(Some(n.clone()));
                                }
                            }
                        })
                        .response
                        .on_hover_text(format!("Parameter sets in {place_label}"));
                    ui.spacing_mut().button_padding = pad;
                    ui.spacing_mut().icon_spacing = gap;
                    let edited = self.set_edited && self.active_set.is_some();
                    let save =
                        ui::icon_button(ui, ui::Icon::Save, row, edited).on_hover_text(match &self
                            .active_set
                        {
                            Some(n) => format!("Save the values to {n}"),
                            None => "Save the values as a new set".into(),
                        });
                    if save.clicked() {
                        match self.active_set.clone() {
                            Some(n) => match self.save_set_values(&n) {
                                Ok(()) => {
                                    self.set_edited = false;
                                    self.autosave_at = None;
                                    msg = Some(format!("Saved {n}"));
                                }
                                Err(e) => msg = Some(e),
                            },
                            None => new_set = true,
                        }
                    }
                    self.reset_all_button(ui, row);
                    let gear = ui::icon_button(ui, ui::Icon::Gear, row, self.sets_menu)
                        .on_hover_text("New set, delete set");
                    if gear.clicked() {
                        self.sets_menu = !self.sets_menu;
                    }
                    gear_rect = gear.rect;
                });
                if let Some(d) = description {
                    ui.add_space(2.0);
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(4, 2))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(d).size(12.5).color(ui::c().dim))
                                    .wrap(),
                            );
                        });
                }
            });

        // The set menu, under the gear button, right aligned.
        let mut delete = false;
        if self.sets_menu {
            let ctx = ui.ctx().clone();
            let area = egui::Area::new(egui::Id::unique("sets_menu"))
                .order(egui::Order::Foreground)
                .pivot(egui::Align2::RIGHT_TOP)
                .fixed_pos(gear_rect.right_bottom() + Vec2::new(0.0, 4.0))
                .show(&ctx, |ui| {
                    ui::menu_frame_width(ui, 200.0, |ui| {
                        new_set |= ui::menu_item(ui, "New set…", "", true, false)
                            .on_hover_text("Save the values as a new set")
                            .clicked();
                        ui::menu_separator(ui);
                        let (text, on) = match &self.active_set {
                            Some(n) => (format!("Delete {n}…"), true),
                            None => ("Delete set…".to_string(), false),
                        };
                        delete = ui::menu_item(ui, &text, "", on, false)
                            .on_disabled_hover_text("Select a set first")
                            .clicked();
                    })
                });
            let outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area.response.rect.contains(p) && !gear_rect.contains(p))
            });
            let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if new_set || delete || outside || escape {
                self.sets_menu = false;
            }
        }

        let mut loaded = None;
        if let Some(choice) = pick {
            self.flush_autosave();
            loaded = Some(match &choice {
                Some(n) => format!("Loaded set {n}"),
                None => "Loaded the model defaults".to_string(),
            });
            match &choice {
                None => {
                    for p in &mut self.params {
                        p.value = p.default.clone();
                    }
                }
                Some(n) => match self.apply_named_set(n) {
                    Ok(skipped) if !skipped.is_empty() => {
                        msg = Some(format!("Skipped: {}", skipped.join(", ")));
                    }
                    Ok(_) => {}
                    Err(e) => msg = Some(e),
                },
            }
            self.set_active(choice);
            self.dirty_since = Some(Instant::now());
        }
        if new_set {
            self.flush_autosave();
            self.new_set = Some(String::new());
            self.confirm_delete = false;
        }
        if delete {
            self.confirm_delete = true;
            self.new_set = None;
        }
        if msg.is_some() {
            self.load_def();
            self.store_values();
        }
        if let Some(m) = msg {
            self.toast = Some((m, Instant::now()));
        } else if let Some(text) = loaded {
            self.offer_undo(text);
        }
    }

    /// Saves all parameter values as the set `name` in the data of the
    /// model.
    pub(crate) fn save_set_values(&mut self, name: &str) -> Result<(), String> {
        let place = self.work_place()?;
        presets::save(&place, name, &self.params).map_err(|e| format!("{e:#}"))
    }

    /// The window that asks for the name of a new set.
    pub(crate) fn new_set_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut name) = self.new_set.take() else {
            return;
        };
        let file = self.data_label();
        let mut submit = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("new_set"))
            .frame(Self::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.heading("New parameter set");
                ui.add_space(4.0);
                ui.label(ui::dim(format!("Saves the current values in {file}.")));
                ui.add_space(10.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .hint_text("Name of the set")
                        .desired_width(f32::INFINITY)
                        .margin(Vec2::new(10.0, 7.0)),
                );
                // Enter takes the focus away. Read that before the focus
                // request, which gives the focus back.
                submit = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !submit && ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                let trimmed = name.trim();
                if self.sets.iter().any(|s| s == trimmed) {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("A set {trimmed} exists. Save replaces it."))
                            .color(ui::c().warning)
                            .size(12.5),
                    );
                }
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    submit |= ui
                        .add_enabled(!trimmed.is_empty(), ui::primary("Save"))
                        .clicked();
                    cancel |= ui.add(ui::secondary("Cancel")).clicked();
                });
            });
        cancel |= modal.should_close();
        let name = name.trim().to_string();
        if submit && !name.is_empty() {
            match self.save_set_values(&name) {
                Ok(()) => {
                    self.load_def();
                    self.toast = Some((format!("Saved {name}"), Instant::now()));
                    self.set_active(Some(name));
                }
                Err(e) => self.fail(e),
            }
        } else if !cancel {
            self.new_set = Some(name);
        }
    }

    /// The window that confirms the delete of the active set.
    pub(crate) fn delete_set_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_delete {
            return;
        }
        let Some(n) = self.active_set.clone() else {
            self.confirm_delete = false;
            return;
        };
        let file = self.data_label();
        let mut delete = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("delete_set"))
            .frame(Self::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.heading("Delete parameter set");
                ui.add_space(4.0);
                ui.label(format!("Delete {n} from {file}? You cannot undo this."));
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    let b = egui::Button::new(RichText::new("Delete").color(Color32::BLACK))
                        .fill(ui::c().danger)
                        .corner_radius(8);
                    delete = ui.add(b).clicked();
                    cancel = ui.add(ui::secondary("Cancel")).clicked();
                });
            });
        cancel |= modal.should_close();
        if delete {
            let deleted = self
                .work_place()
                .and_then(|place| presets::delete(&place, &n).map_err(|e| format!("{e:#}")));
            match deleted {
                Ok(()) => {
                    self.load_def();
                    self.toast = Some((format!("Deleted {n}"), Instant::now()));
                    self.set_active(None);
                }
                Err(e) => {
                    self.fail(e);
                    self.confirm_delete = false;
                }
            }
        } else if cancel {
            self.confirm_delete = false;
        }
    }
}
