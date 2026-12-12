//! The Object card of the Model tab at the right: the selected object of
//! the project, with fields for its name, its place, its turn and its
//! material. The Part card below it is about the selected part of the
//! object (`part_card.rs`).
//!
//! A model that is open alone has no Object card: it is one object at the
//! origin. Each change is one undo step. The changes of the place of one
//! object in a short time are one step, as the move of a slider.

use crate::app::App;
use crate::app::left_tabs::field;
use crate::app::project_panel::three;
use crate::app::project_values::JOIN;
use crate::ui;
use cgeocad_scene::{Object, Source};
use cgeocad_session::project_objects::ObjectChange;
use eframe::egui::{self, Vec2};
use std::path::Path;
use std::time::Instant;

/// The text for no material in the list of materials.
const NO_MATERIAL: &str = "None";

/// The kind of an object for the user, with its file or its size.
pub(crate) fn kind_text(source: &Source) -> String {
    let name = |file: &str| {
        (Path::new(file).file_name().unwrap_or_default())
            .to_string_lossy()
            .into_owned()
    };
    match source {
        Source::Scad { file } => format!("Model  ·  {}", name(file)),
        Source::Mesh { file } => format!("Mesh  ·  {}", name(file)),
        Source::Box { size } => format!("Box  ·  {} mm", three(*size)),
    }
}

/// The name that a name field gives to an object: the text without the
/// spaces at its ends, or no name for an empty text.
pub(crate) fn name_of(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Three number fields in one row, with the names of the axes. The unit
/// is in the label above the row: a field with its unit is wider than a
/// third of the card. Returns true when a value changed.
fn three_fields(ui: &mut egui::Ui, v: &mut [f64; 3], speed: f64) -> bool {
    let full = ui.available_width();
    let each = (full - 2.0 * 6.0) / 3.0;
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.spacing_mut().button_padding.x = 4.0;
        for (i, x) in v.iter_mut().enumerate() {
            let axis = ["x", "y", "z"][i];
            let r = ui.add_sized(
                Vec2::new(each, 30.0),
                egui::DragValue::new(x)
                    .speed(speed)
                    .max_decimals(1)
                    .prefix(format!("{axis} ")),
            );
            changed |= r.changed();
        }
    });
    changed
}

impl App {
    /// The Object card: the fields of the selected object.
    pub(crate) fn object_fields_card(&mut self, ui: &mut egui::Ui) {
        if self.single_model() {
            return;
        }
        let Some(s) = &self.project else { return };
        let Some(o) = s.project().object(&self.object).cloned() else {
            return;
        };
        let materials: Vec<String> = (s.project().materials.iter())
            .map(|(name, _)| name.clone())
            .collect();
        let info = "The selected object of the project. The place is in mm from the origin \
                    of the project. The turn is in degrees about x, then y, then z. Show all \
                    in the Project tab shows the other objects at their places.";
        let mut name = None;
        let mut place = o.place;
        let mut material = None;
        ui::card(ui, |ui| {
            if !self.card_head_info(ui, "Object", o.label(), info) {
                return;
            }
            ui.spacing_mut().item_spacing.y = 8.0;
            field(ui, "Name", |ui| name = self.name_field(ui, &o));
            field(ui, "Kind", |ui| {
                ui.add(egui::Label::new(kind_text(&o.source)).wrap());
            });
            ui.label(ui::dim("Place (mm)"));
            three_fields(ui, &mut place.at, 1.0);
            ui.label(ui::dim("Turn (degrees)"));
            three_fields(ui, &mut place.turn, 1.0);
            field(ui, "Material", |ui| {
                let now = o.material.as_deref().unwrap_or(NO_MATERIAL);
                egui::ComboBox::from_id_salt("object_material")
                    .selected_text(now)
                    .width(ui.available_width())
                    .truncate()
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(o.material.is_none(), NO_MATERIAL)
                            .clicked()
                        {
                            material = Some(None);
                        }
                        for m in &materials {
                            let on = o.material.as_deref() == Some(m.as_str());
                            if ui.selectable_label(on, m).clicked() {
                                material = Some(Some(m.clone()));
                            }
                        }
                    })
                    .response
                    .on_hover_text("A material of the project file, for the color of the object");
            });
        });
        ui.add_space(4.0);
        if let Some(name) = name {
            let change = ObjectChange {
                name: Some(name),
                ..ObjectChange::default()
            };
            self.change_selected(change);
        }
        if let Some(m) = material.filter(|m| *m != o.material) {
            let change = ObjectChange {
                material: Some(m),
                ..ObjectChange::default()
            };
            self.change_selected(change);
        }
        if place != o.place {
            self.set_place(place.at, place.turn);
        }
    }

    /// The name field of the object `o`. Gives the new name when the field
    /// loses the focus with another text.
    pub(crate) fn name_field(&mut self, ui: &mut egui::Ui, o: &Object) -> Option<Option<String>> {
        let mut text = match &self.name_edit {
            Some((id, t)) if *id == o.id => t.clone(),
            _ => o.name.clone().unwrap_or_default(),
        };
        let r = ui.add(
            egui::TextEdit::singleline(&mut text)
                .hint_text(&o.id)
                .desired_width(ui.available_width())
                .margin(Vec2::new(8.0, 5.0)),
        );
        if r.has_focus() {
            self.name_edit = Some((o.id.clone(), text));
            return None;
        }
        // The field keeps the text of the edit until the frame after the
        // focus went away.
        let edited = self.name_edit.take().filter(|(id, _)| *id == o.id)?;
        let new = name_of(&edited.1);
        (new != o.name).then_some(new)
    }

    /// Changes the selected object as one undo step.
    pub(crate) fn change_selected(&mut self, change: ObjectChange) {
        let id = self.object.clone();
        let Some(s) = &mut self.project else { return };
        match s.change_object(&id, change) {
            Ok(()) => self.work_at = Some(Instant::now()),
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    /// Moves and turns the selected object. The changes of the place of
    /// one object in a short time are one undo step.
    pub(crate) fn set_place(&mut self, at: [f64; 3], turn: [f64; 3]) {
        let id = self.object.clone();
        let now = Instant::now();
        let join = (self.place_step.as_ref())
            .is_some_and(|(t, o)| now.duration_since(*t) < JOIN && *o == id);
        let Some(s) = &mut self.project else { return };
        match s.place_object_joined(&id, Some(at), Some(turn), join) {
            Ok(_) => {
                self.work_at = Some(now);
                self.place_step = Some((now, id));
                // A step of values does not take a later change of values.
                self.value_step = None;
            }
            Err(e) => self.fail(format!("{e:#}")),
        }
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/object_fields.rs"]
mod tests;
