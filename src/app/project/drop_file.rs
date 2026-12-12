//! A file that the user drops on the window. A project file opens. An STL
//! or 3MF file goes into the open project as an object. A `.scad` file
//! opens alone, but while a project with more than a model alone is open,
//! a window asks first: add the model to the project, or open it alone.

use crate::app::App;
use crate::ui;
use eframe::egui;
use std::path::{Path, PathBuf};

/// What the window does with a dropped file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Drop {
    /// Opens the file. The open project closes.
    Open,
    /// Adds the file to the open project as an object.
    Add,
    /// Asks: add the model to the project, or open it alone.
    Ask,
}

/// What a drop of `path` does. `project` is true while a project or a
/// model is open, `alone` is true for a model that is open alone.
pub(crate) fn drop_of(path: &Path, project: bool, alone: bool) -> Drop {
    let ext = (path.extension())
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "stl" | "3mf" if project => Drop::Add,
        "scad" if project && !alone => Drop::Ask,
        _ => Drop::Open,
    }
}

impl App {
    /// Takes the first file of a drop on the window.
    pub(crate) fn take_drop(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        let Some(path) = dropped else { return };
        match drop_of(&path, self.project.is_some(), self.single_model()) {
            Drop::Add => self.add_file(&path),
            Drop::Ask => self.dropped_model = Some(path),
            Drop::Open => self.open(path),
        }
    }

    /// Modal prompt asking whether `subject` joins the open project (`Some(true)`),
    /// opens alone (`Some(false)`), or is cancelled (`Some(...)` vs `None` while open).
    pub(crate) fn ask_add_or_alone(
        &self,
        ctx: &egui::Context,
        id: &str,
        title: &str,
        subject: &str,
    ) -> Option<Option<bool>> {
        let project = self.project_name().unwrap_or_default();
        let (mut add, mut alone, mut cancel) = (false, false, false);
        egui::Modal::new(egui::Id::unique(id))
            .frame(Self::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.heading(title);
                ui.add_space(4.0);
                ui.label(format!(
                    "The project {project} is open. Add {subject} to this project, or open it alone?"
                ));
                ui.add_space(12.0);
                ui::dialog_buttons(ui, |ui| {
                    add = ui.add(ui::primary("Add to this project")).clicked();
                    alone = ui
                        .add(ui::secondary("Open alone"))
                        .on_hover_text("The project closes. Its changes stay for the next open")
                        .clicked();
                    cancel = ui.add(ui::secondary("Cancel")).clicked();
                });
                cancel |= ui.input(|i| i.key_pressed(egui::Key::Escape));
            });
        (add || alone || cancel).then_some(if add {
            Some(true)
        } else if alone {
            Some(false)
        } else {
            None
        })
    }

    /// The window that asks where a dropped `.scad` file goes while a
    /// project is open.
    pub(crate) fn drop_window(&mut self, ctx: &egui::Context) {
        let Some(path) = self.dropped_model.clone() else {
            return;
        };
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        if let Some(choice) = self.ask_add_or_alone(ctx, "dropped_model", "Add the model", &file) {
            self.dropped_model = None;
            match choice {
                Some(true) => self.add_file(&path),
                Some(false) => self.open(path),
                None => {}
            }
        }
    }
}

/// The type of the field of the dropped model.
pub(crate) type Dropped = Option<PathBuf>;

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/drop_file.rs"]
mod tests;
