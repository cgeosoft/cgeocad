//! The project in the panel at the left: the project card of the Project
//! tab, the card of a `mesh` or `box` object, and the object picker of the
//! Parameters tab. The Objects list is in `objects_card.rs`, the Scene row
//! of the project card in `scenes.rs`. The actions of the buttons are in
//! `project_actions.rs`.

use crate::app::App;
use crate::app::left_tabs::text_field;
use crate::app::objects_card::rows;
use crate::app::save_state::SaveState;
use crate::app::short_text::path_field;
use crate::ui;
use cgeocad_plugin_api::quantity;
use cgeocad_scene::Source;
use eframe::egui::{self, RichText};
use std::path::Path;

/// The size of a box for the user, for example `100 × 40 × 2.5`.
pub(crate) fn three(v: [f64; 3]) -> String {
    quantity::sizes(&v)
}

/// The reason in the row of an object that does not build, and the text
/// of its tooltip. `plugins` are the names of the plugins that its model
/// needs, `error` the text of its failed build. `None` when the object has
/// no error.
pub(crate) fn row_reason(plugins: &[String], error: Option<&str>) -> Option<(String, String)> {
    let error = error?;
    match plugins {
        [] => {
            let long = format!(
                "{}\nSelect the object: the 3D view then has Edit source and Show details.",
                cgeocad_openscad::plain_error(error)
            );
            Some((cgeocad_openscad::short_error(error), long))
        }
        [one] => Some((
            format!("Needs {one}"),
            format!("The model needs the plugin {one}. Click Include all at the top of this tab."),
        )),
        many => Some((
            format!("Needs {} plugins", many.len()),
            format!(
                "The model needs the plugins {}. Click Include all at the top of this tab.",
                crate::app::plugin_notices::names(many)
            ),
        )),
    }
}

/// The name of a temporary project of the model `scad` with `objects`
/// objects: the file name for a model that is open alone, else
/// `Unsaved project: <stem>`.
fn temp_name(scad: &Path, objects: usize) -> String {
    if objects == 1 {
        return (scad.file_name().unwrap_or_default())
            .to_string_lossy()
            .into_owned();
    }
    let stem = scad.file_stem().unwrap_or_default().to_string_lossy();
    format!("Unsaved project: {stem}")
}

impl App {
    /// True for a model that is open alone: a temporary project with one
    /// object. The window then shows the model first, not the project.
    pub(crate) fn single_model(&self) -> bool {
        (self.project.as_ref()).is_some_and(|s| s.is_temp() && s.project().objects.len() == 1)
    }

    /// The name of the open project for the menu bar and the title bar: its
    /// title, else the name of its file. A model that is open alone gives
    /// the name of its `.scad` file. A temporary project with more objects
    /// gives `Unsaved project: <name of the .scad file>`.
    pub(crate) fn project_name(&self) -> Option<String> {
        let s = self.project.as_ref()?;
        if s.is_temp() {
            let scad = self.temp_scad.as_deref().unwrap_or(Path::new(""));
            return Some(temp_name(scad, s.project().objects.len()));
        }
        let title = s.project().title.as_deref().map(str::trim);
        if let Some(t) = title.filter(|t| !t.is_empty()) {
            return Some(t.to_string());
        }
        (s.file().and_then(Path::file_stem)).map(|n| n.to_string_lossy().into_owned())
    }

    /// The save state of the project of the window.
    pub(crate) fn file_state(&self) -> Option<SaveState> {
        let s = self.project.as_ref()?;
        Some(SaveState::of(
            self.single_model(),
            s.is_temp(),
            s.is_dirty(),
        ))
    }

    /// The name of the project and its save state at the right of the menu
    /// bar, in a layout from right to left. A dot before the name tells
    /// that the project has changes that are not in its file.
    pub(crate) fn menu_bar_title(&self, ui: &mut egui::Ui) {
        let Some(name) = self.project_name() else {
            return;
        };
        let state = self.file_state();
        // The name of a project without a file tells its state: "Unsaved
        // project: gear".
        if let Some(st) = state.filter(|s| *s != SaveState::NoFile) {
            ui.label(ui::dim(st.short()).size(12.5))
                .on_hover_text(st.tip());
            ui.label(ui::dim("·").size(12.5));
        }
        let place = match (&self.project, &self.temp_scad) {
            (Some(s), Some(scad)) if s.is_temp() => scad.display().to_string(),
            (Some(s), _) => s
                .file()
                .map(|f| f.display().to_string())
                .unwrap_or_default(),
            _ => String::new(),
        };
        ui.label(ui::dim(name).size(12.5)).on_hover_text(place);
        if state.is_some_and(SaveState::marked) {
            let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 3.5, ui::ACCENT);
        }
    }

    /// The label of the selected object, else its id.
    pub(crate) fn object_label(&self) -> String {
        (self.project.as_ref())
            .and_then(|s| s.project().object(&self.object))
            .map_or_else(|| self.object.clone(), |o| o.label().to_string())
    }

    /// The card of the project at the top of the Project tab: the name, the
    /// state of the file, and an info button with the file, the objects
    /// and the scenes.
    pub(crate) fn project_card(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.project else { return };
        let name = self.project_name().unwrap_or_default();
        let temp = s.is_temp();
        let changed = self.can_discard();
        let file = if temp {
            self.temp_scad.clone()
        } else {
            s.file().map(Path::to_path_buf)
        };
        let scenes: Vec<String> = (s.project().scenes.iter())
            .map(|c| {
                let label = c.name.clone().unwrap_or_else(|| c.id.clone());
                if c.id == s.scene_id() {
                    format!("{label} (shown)")
                } else {
                    label
                }
            })
            .collect();
        let objects = s.project().objects.len();
        let mut scene_act = None;
        let single = self.single_model();
        let state = SaveState::of(single, temp, changed);
        let file_name = (file.as_ref().and_then(|f| f.file_name()))
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut save = false;
        ui::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(RichText::new(&name).size(15.0).strong()).truncate());
                ui::info_button(ui).on_hover_ui(|ui| {
                    ui.set_max_width(300.0);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let file_text = file.as_ref().map(|f| f.display().to_string());
                    if temp {
                        text_field(ui, "Model", file_text.as_deref().unwrap_or_default());
                        text_field(ui, "Project", "In the settings folder, until you save it");
                    } else {
                        text_field(ui, "File", file_text.as_deref().unwrap_or_default());
                    }
                    text_field(ui, "Objects", &objects.to_string());
                    let scenes = if scenes.is_empty() {
                        "None: all objects show".to_string()
                    } else {
                        scenes.join(", ")
                    };
                    text_field(ui, "Scenes", &scenes);
                });
            });
            // One line for the state, so that a change of the state does
            // not move the cards below.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if state.marked() {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(8.0, 14.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.5, ui::ACCENT);
                }
                let line = ui::dim(state.line(&file_name)).size(12.5);
                ui.add(egui::Label::new(line).truncate())
                    .on_hover_text(state.tip());
            });
            scene_act = self.scene_row(ui);
            ui.add_space(2.0);
            // The button is there in each state, so that the card keeps
            // its height. A model alone is complete without a project
            // file: the project is an option.
            let (label, tip) = if single {
                (
                    "Save as project…",
                    "Write a project file, to add objects and scenes (Ctrl+S)",
                )
            } else {
                ("Save project", "Ctrl+S")
            };
            save = ui
                .add_enabled(state != SaveState::Saved, ui::secondary(label))
                .on_hover_text(tip)
                .on_disabled_hover_text("The project file has all changes")
                .clicked();
        });
        if save {
            self.save_project();
        }
        if let Some(act) = scene_act {
            self.scene_action(act);
        }
    }

    /// Why the object `id` does not build: a few words for its row of the
    /// Objects list, and the text of its tooltip. `None` for an object
    /// that builds.
    pub(crate) fn not_built(&self, id: &str) -> Option<(String, String)> {
        let s = self.project.as_ref()?;
        let selected = id == self.object;
        // The error of the scene, or of the build of the selected object:
        // its text of OpenSCAD is in the console.
        let failed = selected && self.error.is_some() && self.mesh.is_none();
        let error = (self.scene.errors.iter())
            .find(|(o, _)| o == id)
            .map(|(_, e)| e.clone())
            .or_else(|| failed.then(|| self.log.clone()));
        // The plugins that the model of the object needs.
        let model = (s.project().object(id)).and_then(|o| o.source.file().map(str::to_string));
        let plugins: Vec<String> = (self.plugins.needs.iter())
            .filter(|n| Some(&n.model) == model.as_ref())
            .map(|n| self.plugin_name(&n.plugin))
            .collect();
        row_reason(&plugins, error.as_deref())
    }

    /// The card of a selected `mesh` or `box` object: its kind, its file
    /// and its size. Its name, its place and its material are fields of
    /// the Object card at the right (`object_fields.rs`).
    pub(crate) fn object_card(&mut self, ui: &mut egui::Ui) {
        let Some(o) = (self.project.as_ref()).and_then(|s| s.project().object(&self.object)) else {
            return;
        };
        let (title, file, size) = match &o.source {
            Source::Scad { .. } => return,
            Source::Mesh { file } => (
                "A mesh from an STL or 3MF file. It has no parameters.",
                Some(file.clone()),
                self.info.as_ref().map(|i| i.bounds.size()),
            ),
            Source::Box { size } => (
                "A box. It has no parameters.",
                None,
                Some(glam::Vec3::new(
                    size[0] as f32,
                    size[1] as f32,
                    size[2] as f32,
                )),
            ),
        };
        let label = o.label().to_string();
        // The full path of the file of a mesh.
        let path = (file.as_ref()).and_then(|f| self.project.as_ref().map(|s| s.path_of(f)));
        let mut copied = false;
        ui::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(egui::Label::new(RichText::new(&label).size(15.0).strong()).wrap());
            ui.add(egui::Label::new(ui::dim(title).size(12.5)).wrap());
        });
        ui.add_space(4.0);
        ui::card(ui, |ui| {
            if !self.left_card(ui, "Details", "", "") {
                return;
            }
            ui.spacing_mut().item_spacing.y = 8.0;
            text_field(ui, "Id", &self.object);
            if let Some(p) = &path {
                copied = path_field(ui, "File", p);
            }
            if let Some(v) = size {
                let v = [v.x as f64, v.y as f64, v.z as f64];
                text_field(ui, "Size", &format!("{} mm", three(v)));
            }
        });
        if let (true, Some(p)) = (copied, &path) {
            self.path_copied(p);
        }
    }

    /// The object picker above the sets in the Parameters tab, for a
    /// project with two or more objects in the scene. It has the objects
    /// that the scene shows, and the selected object.
    pub(crate) fn object_picker(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.project else { return };
        let mut rows = rows(s);
        rows.retain(|r| r.shown || r.id == self.object);
        if rows.len() < 2 {
            return;
        }
        let label = self.object_label();
        let mut pick = None;
        ui.horizontal(|ui| {
            ui.label(ui::dim("Object"));
            let width = ui.available_width();
            egui::ComboBox::from_id_salt(("object", rows.len()))
                .selected_text(label)
                .width(width)
                .truncate()
                .show_ui(ui, |ui| {
                    for r in &rows {
                        let text = format!("{}  ·  {}", r.label, r.kind);
                        if ui.selectable_label(r.id == self.object, text).clicked() {
                            pick = Some(r.id.clone());
                        }
                    }
                })
                .response
                .on_hover_text("The object that the window shows");
        });
        ui.add_space(4.0);
        if let Some(id) = pick {
            self.select_object(&id);
        }
    }

    /// The text of the Parameters tab for an object without parameters.
    pub(crate) fn no_params_card(&self, ui: &mut egui::Ui) {
        let text = if self.object.is_empty() {
            "The project has no objects. Add one in the Project tab.".to_string()
        } else {
            format!(
                "{} has no parameters. Only an OpenSCAD model has parameters.",
                self.object_label()
            )
        };
        ui::card(ui, |ui| ui.add(egui::Label::new(ui::dim(text)).wrap()));
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/project_panel.rs"]
mod tests;
