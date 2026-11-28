//! The File menu items of the project and its notices: Save project, Save
//! project as, Discard changes, the notice of a project in the folder that
//! lists the model, and the window that offers a working copy with
//! changes. The project of the window is in `project_file.rs`.

use super::App;
use super::mtime;
use super::project_file::is_project;
use crate::definition::DefPlace;
use crate::{recent, ui};
use cgeocad_scene::EXTENSION;
use eframe::egui::{self, RichText, Vec2};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// `path` with `.cgeocad` at the end when it is missing.
pub(super) fn project_path(path: &Path) -> PathBuf {
    if is_project(path) {
        path.to_path_buf()
    } else {
        let mut p = path.as_os_str().to_owned();
        p.push(format!(".{EXTENSION}"));
        PathBuf::from(p)
    }
}

impl App {
    /// True when a real project has changes that are not in its file. A
    /// temporary project has no file to go back to.
    pub(super) fn can_discard(&self) -> bool {
        self.project
            .as_ref()
            .is_some_and(|s| !s.is_temp() && s.is_dirty())
    }

    /// File > Save project. A temporary project asks for a file.
    pub(super) fn save_project(&mut self) {
        let Some(s) = &self.project else { return };
        if s.is_temp() {
            self.save_project_as();
            return;
        }
        self.flush_autosave();
        self.work_at = None;
        let Some(s) = &mut self.project else { return };
        let text = match s.save() {
            Ok(()) => format!("Saved {}", self.data_label()),
            Err(e) => format!("Cannot save the project: {e:#}"),
        };
        self.def_mtime = self.data_file().and_then(|f| mtime(&f));
        self.toast = Some((text, Instant::now()));
    }

    /// File > Save project as: asks for a folder and a name. The default is
    /// the folder of the project, or of the `.scad` file of a temporary
    /// project, and its name.
    pub(super) fn save_project_as(&mut self) {
        let Some(s) = &self.project else { return };
        let (dir, stem) = match (s.is_temp(), s.file(), &self.temp_scad) {
            (false, Some(f), _) => (f.parent().map(Path::to_path_buf), f.file_stem()),
            (_, _, Some(scad)) => (scad.parent().map(Path::to_path_buf), scad.file_stem()),
            _ => (None, None),
        };
        let name = format!("{}.{EXTENSION}", stem.unwrap_or_default().to_string_lossy());
        let mut d = rfd::FileDialog::new()
            .add_filter("CgeoCAD project", &[EXTENSION])
            .set_file_name(name)
            .set_title("Save project");
        if let Some(dir) = dir {
            d = d.set_directory(dir);
        }
        if let Some(path) = d.save_file() {
            self.save_project_to(&path);
        }
    }

    /// Writes the project to `path` (`.cgeocad` is added when it is
    /// missing) and makes it the open project.
    pub(super) fn save_project_to(&mut self, path: &Path) {
        let path = project_path(path);
        self.flush_autosave();
        self.work_at = None;
        let Some(s) = &mut self.project else { return };
        if let Err(e) = s.save_as(&path) {
            self.toast = Some((format!("Cannot save the project: {e:#}"), Instant::now()));
            return;
        }
        let key = (s.project().object(&self.object))
            .and_then(|o| o.source.file())
            .unwrap_or_default()
            .to_string();
        self.def_place = DefPlace::new(s.work_file().unwrap_or_default(), key);
        self.def_mtime = self.data_file().and_then(|f| mtime(&f));
        self.listed_in = None;
        self.recent = recent::add(&path);
        self.save_state();
        self.load_def();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.toast = Some((format!("Saved the project {name}"), Instant::now()));
    }

    /// File > Discard changes: the project of its file again.
    pub(super) fn discard_changes(&mut self) {
        self.autosave_at = None;
        self.work_at = None;
        let Some(s) = &mut self.project else { return };
        match s.discard() {
            Ok(()) => {
                self.show_again();
                self.toast = Some(("Discarded the changes".into(), Instant::now()));
            }
            Err(e) => self.toast = Some((format!("{e:#}"), Instant::now())),
        }
    }

    /// The notice of a project in the folder of the model that lists it.
    /// Open project opens that project.
    pub(super) fn listed_notice(&mut self, ui: &mut egui::Ui) {
        let Some(project) = self.listed_in.clone() else {
            return;
        };
        let name = project.file_name().unwrap_or_default().to_string_lossy();
        let (mut open, mut close) = (false, false);
        ui::card(ui, |ui| {
            ui.label(RichText::new("Project").strong());
            ui.label(format!(
                "The project {name} lists this model. Changes go to an unsaved project."
            ));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    open = ui
                        .add(ui::primary("Open project"))
                        .on_hover_text(project.display().to_string())
                        .clicked();
                    close = ui.add(ui::ghost("Not now", false)).clicked();
                });
            });
        });
        ui.add_space(4.0);
        if open {
            self.open(project);
        } else if close {
            self.listed_in = None;
        }
    }

    /// The window that offers the working copy of a project with changes
    /// that are not in its file.
    pub(super) fn work_notice(&mut self, ctx: &egui::Context) {
        if self.work_offer.is_none() {
            return;
        }
        let name = self.data_label();
        let (mut restore, mut discard) = (false, false);
        egui::Modal::new(egui::Id::unique("work_offer"))
            .frame(Self::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.heading("Unsaved changes");
                ui.add_space(4.0);
                ui.label(format!(
                    "{name} has changes that are not saved in the file. Restore them?"
                ));
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    restore = ui.add(ui::primary("Restore")).clicked();
                    discard = ui
                        .add(ui::ghost("Discard", false))
                        .on_hover_text("Open the project as its file has it")
                        .clicked();
                });
            });
        if !(restore || discard) {
            return;
        }
        self.work_offer = None;
        let Some(s) = &mut self.project else { return };
        let done = if restore { s.restore_work() } else { s.discard() };
        match done {
            Ok(()) => self.show_again(),
            Err(e) => self.toast = Some((format!("{e:#}"), Instant::now())),
        }
    }
}
