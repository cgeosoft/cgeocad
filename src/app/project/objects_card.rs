//! The Objects list of the Project tab: one row for each object of the
//! project. A click on a row selects the object, a double click gives it a
//! new name. The eye at the right of a row shows the object in the active
//! scene, or hides it. The buttons below the list add an object, and copy,
//! rename and remove the selected object. Their actions are in
//! `project_actions.rs`.

use crate::app::App;
use crate::app::marks_ui::list_row;
use crate::app::object_fields::name_of;
use crate::app::project_actions::NEW_BOX;
use crate::app::project_panel::three;
use crate::app::rename::{Named, Rename, Typed};
use crate::ui;
use cgeocad_scene::Source;
use cgeocad_session::project::ProjectSession;
use cgeocad_session::project_objects::ObjectChange;
use eframe::egui;
use std::time::Instant;

/// The height of a row and the size of its eye.
const ROW: f32 = 22.0;

/// The kind of an object for the user.
fn kind(source: &Source) -> &'static str {
    match source {
        Source::Scad { .. } => "Model",
        Source::Mesh { .. } => "Mesh",
        Source::Box { .. } => "Box",
    }
}

/// One row of the Objects list.
pub(crate) struct Row {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) kind: &'static str,
    /// True when the active scene shows the object.
    pub(crate) shown: bool,
}

/// The objects of the project, in the sequence of the project file.
pub(crate) fn rows(s: &ProjectSession) -> Vec<Row> {
    (s.project().objects.iter())
        .map(|o| Row {
            kind: kind(&o.source),
            id: o.id.clone(),
            label: o.label().to_string(),
            shown: s.shows(&o.id),
        })
        .collect()
}

/// The text at the right of a row and the tooltip of the row. `reason` is
/// the short and the long text of an object that does not build.
pub(crate) fn row_texts(r: &Row, reason: Option<&(String, String)>) -> (String, String) {
    let mut hover = format!("Id: {}", r.id);
    let right = match reason {
        Some((short, long)) => {
            hover = format!("{hover}\n{long}");
            short.clone()
        }
        None if r.shown => r.kind.to_string(),
        None => "Hidden".to_string(),
    };
    if !r.shown {
        hover.push_str(
            "\nThe scene does not show this object. The 3D view shows it while it is selected.",
        );
    }
    hover.push_str("\nDouble-click to rename.");
    (right, hover)
}

/// What the user did in the list in one frame.
#[derive(Default)]
struct Act {
    pick: Option<String>,
    /// The object and its new state in the scene.
    show: Option<(String, bool)>,
    /// The object whose rename starts.
    rename: Option<String>,
    /// The object and the text of a rename that ended.
    named: Option<(String, String)>,
    cancel: bool,
}

impl App {
    /// One row: the name and the kind, or the field of a rename, then the
    /// eye.
    fn object_row(&mut self, ui: &mut egui::Ui, r: &Row, eye: bool, act: &mut Act) {
        let on = r.id == self.object;
        // An object that did not build tells the reason in a few words,
        // and the way to repair it in its tooltip.
        let reason = self.not_built(&r.id);
        let (right, hover) = row_texts(r, reason.as_ref());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let room = if eye { ROW + 4.0 } else { 0.0 };
            let width = ui.available_width() - room;
            let edit = (self.rename.as_mut()).filter(|e| e.what == Named::Object(r.id.clone()));
            if let Some(edit) = edit {
                match edit.field(ui, egui::vec2(width, ROW), &r.id) {
                    Typed::Open => {}
                    Typed::Done(text) => act.named = Some((r.id.clone(), text)),
                    Typed::Cancel => act.cancel = true,
                }
            } else {
                let ltr = egui::Layout::left_to_right(egui::Align::Center);
                let resp = ui
                    .allocate_ui_with_layout(egui::vec2(width, ROW), ltr, |ui| {
                        if !r.shown {
                            ui.multiply_opacity(0.55);
                        }
                        list_row(ui, on, true, &r.label, &right)
                    })
                    .inner
                    .on_hover_text(hover);
                if resp.double_clicked() {
                    act.rename = Some(r.id.clone());
                } else if resp.clicked() {
                    act.pick = Some(r.id.clone());
                }
            }
            if !eye {
                return;
            }
            let (icon, tip) = if r.shown {
                (
                    ui::Icon::Eye,
                    "The scene shows this object. Click to hide it.",
                )
            } else {
                (
                    ui::Icon::EyeOff,
                    "The scene does not show this object. Click to show it.",
                )
            };
            if ui::icon_button(ui, icon, ROW, false)
                .on_hover_text(tip)
                .clicked()
            {
                act.show = Some((r.id.clone(), !r.shown));
            }
        });
    }

    /// The Objects list and its buttons.
    pub(crate) fn objects_card(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.project else { return };
        let rows = rows(s);
        // A model that is open alone has one object that always shows.
        let eye = !self.single_model();
        let mut act = Act::default();
        let mut add = None;
        let (mut add_box, mut copy, mut remove) = (false, false, false);
        let mut show_all = self.show_all;
        ui::card(ui, |ui| {
            let info = "The objects of the project. Click an object to show it, double-click \
                        to rename it. The eye shows or hides an object in the scene. \
                        A model shows its parameters in the Parameters tab.";
            if !self.left_card(ui, "Objects", &rows.len().to_string(), info) {
                return;
            }
            ui.horizontal(|ui| {
                ui.label("Show all");
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.with_layout(rtl, |ui| {
                    ui::toggle(ui, &mut show_all).on_hover_text(
                        "On: the 3D view shows all objects of the scene at their places. \
                         Off: only the selected object.",
                    );
                });
            });
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            if rows.is_empty() {
                ui.add(
                    egui::Label::new(ui::dim(
                        "The project has no objects. Add a .scad, STL or 3MF file, or a box.",
                    ))
                    .wrap(),
                );
            }
            for r in &rows {
                self.object_row(ui, r, eye, &mut act);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let button = ui
                    .add(ui::secondary("Add object…"))
                    .on_hover_text("Add a file, a box, a new model or a model from a template");
                add = self.add_menu(ui, &button);
                add_box = ui
                    .add(ui::secondary("Add box"))
                    .on_hover_text(format!("Add a box of {} mm", three(NEW_BOX)))
                    .clicked();
            });
            ui.add_space(4.0);
            // The actions of the selected object.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let label = self.object_label();
                let has = !self.object.is_empty();
                copy = ui
                    .add_enabled(has, ui::secondary("Duplicate"))
                    .on_hover_text(format!("Add a copy of {label} at the right of the objects"))
                    .clicked();
                let rename = ui
                    .add_enabled(has, ui::secondary("Rename"))
                    .on_hover_text(format!("Give a new name to {label}"))
                    .clicked();
                if rename {
                    act.rename = Some(self.object.clone());
                }
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.with_layout(rtl, |ui| {
                    remove = ui
                        .add_enabled(has, ui::secondary("Remove"))
                        .on_hover_text(format!("Remove {label} from the project"))
                        .clicked();
                });
            });
        });
        if show_all != self.show_all {
            self.set_show_all(show_all);
        }
        if act.cancel {
            self.rename = None;
        }
        if let Some((id, text)) = act.named {
            self.rename = None;
            self.rename_object(&id, &text);
        }
        if let Some(id) = act.pick {
            self.select_object(&id);
        }
        if let Some(id) = act.rename {
            self.select_object(&id);
            let name = (rows.iter().find(|r| r.id == id)).map_or("", |r| r.label.as_str());
            self.rename = Some(Rename::new(Named::Object(id.clone()), name));
        }
        if let Some((id, on)) = act.show {
            self.set_shown(&id, on);
        }
        if let Some(choice) = add {
            self.add_choice(choice);
        }
        if add_box {
            self.add_object(Source::Box { size: NEW_BOX }, Some("Box"));
        }
        if copy {
            self.duplicate_object();
        }
        if remove {
            self.remove_object();
        }
    }

    /// Gives the name `text` to the object `id` as one undo step. An empty
    /// text removes the name: the object then shows its id.
    pub(crate) fn rename_object(&mut self, id: &str, text: &str) {
        let Some(s) = &mut self.project else { return };
        let name = name_of(text);
        let old = s.project().object(id).map(|o| o.name.clone());
        if old.is_none() || old == Some(name.clone()) {
            return;
        }
        let change = ObjectChange {
            name: Some(name),
            ..ObjectChange::default()
        };
        match s.change_object(id, change) {
            Ok(()) => self.work_at = Some(Instant::now()),
            Err(e) => self.fail(format!("{e:#}")),
        }
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/objects_card.rs"]
mod tests;
