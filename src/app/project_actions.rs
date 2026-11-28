//! The project actions of the window: New project, Add object, Add box,
//! Remove object, and the project of an example. The Objects list and the
//! File menu call them (`project_panel.rs`, `app.rs`).

use super::App;
use super::project_file::{Shown, first_object};
use super::project_menu::project_path;
use cgeocad_scene::{EXTENSION, Object, Source};
use cgeocad_session::project::ProjectSession;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The size of a new box object in mm.
pub(super) const NEW_BOX: [f64; 3] = [100.0, 100.0, 100.0];

impl App {
    /// Shows the scene `id`. The selected object stays when the scene shows
    /// it, else the first object of the scene shows. The camera stays.
    pub(super) fn switch_scene(&mut self, id: &str) {
        self.flush_autosave();
        self.store_values();
        let old = self.view_frame();
        let cam = (self.cam.target, self.cam.yaw, self.cam.dist);
        let Some(s) = &mut self.project else { return };
        if let Err(e) = s.set_scene(id) {
            self.toast = Some((format!("{e:#}"), Instant::now()));
            return;
        }
        if !s.objects().iter().any(|v| v.id == self.object) {
            self.object = first_object(s);
        }
        self.show_object(Shown::Selected);
        self.keep_camera(old, cam);
    }

    /// File > New project: asks for a folder and a name, writes an empty
    /// project and opens it.
    pub(super) fn new_project(&mut self) {
        let mut d = rfd::FileDialog::new()
            .add_filter("CgeoCAD project", &[EXTENSION])
            .set_file_name(format!("project.{EXTENSION}"))
            .set_title("New project");
        let dir = (self
            .recent_key()
            .and_then(|f| f.parent().map(Path::to_path_buf)))
        .or_else(|| {
            self.recent
                .first()
                .and_then(|f| f.parent())
                .map(Path::to_path_buf)
        });
        if let Some(dir) = dir {
            d = d.set_directory(dir);
        }
        if let Some(path) = d.save_file() {
            self.new_project_at(&path);
        }
    }

    /// Writes an empty project to `path` (`.cgeocad` is added when it is
    /// missing) and opens it. The title is the name of the file.
    pub(super) fn new_project_at(&mut self, path: &Path) {
        let path = project_path(path);
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut s = ProjectSession::new_project(&path, Some(&stem));
        match s.save() {
            Ok(()) => self.open(path),
            Err(e) => self.error = Some(format!("Cannot write the project: {e:#}")),
        }
    }

    /// File > Add object: asks for a `.scad`, STL or 3MF file.
    pub(super) fn add_object_file(&mut self) {
        let Some(s) = &self.project else { return };
        let mut d = rfd::FileDialog::new()
            .add_filter("Model or mesh", &["scad", "stl", "3mf"])
            .add_filter("OpenSCAD", &["scad"])
            .add_filter("Mesh", &["stl", "3mf"])
            .set_title("Add object");
        let dir = match (s.is_temp(), &self.temp_scad) {
            (true, Some(scad)) => scad.parent().map(Path::to_path_buf),
            _ => Some(s.base_dir().to_path_buf()),
        };
        if let Some(dir) = dir {
            d = d.set_directory(dir);
        }
        if let Some(path) = d.pick_file() {
            self.add_file(&path);
        }
    }

    /// Adds the file `path` as an object and shows it.
    pub(super) fn add_file(&mut self, path: &Path) {
        let Some(s) = &self.project else { return };
        match s.source_for(path) {
            Ok(source) => self.add_object(source, None),
            Err(e) => self.toast = Some((format!("{e:#}"), Instant::now())),
        }
    }

    /// Adds an object at the origin of the active scene and shows it.
    pub(super) fn add_object(&mut self, source: Source, name: Option<&str>) {
        // At the right of the other objects. The place changes again after
        // the first build, when the bounds of the new object are known.
        let corner = self.free_corner();
        let Some(s) = &mut self.project else { return };
        let mut object = Object::new("", source);
        object.name = name.map(str::to_string);
        if let Some(c) = corner {
            object.place.at = [c.x as f64, c.y as f64, 0.0];
        }
        match s.add_object(object) {
            Ok(id) => {
                self.work_at = Some(Instant::now());
                self.place_new = corner.map(|c| (id.clone(), c));
                self.select_object(&id);
                let text = format!("Added {}", self.object_label());
                self.toast = Some((text, Instant::now()));
            }
            Err(e) => self.toast = Some((format!("{e:#}"), Instant::now())),
        }
    }

    /// Removes the selected object. The next object shows.
    pub(super) fn remove_object(&mut self) {
        let label = self.object_label();
        let id = self.object.clone();
        self.flush_autosave();
        let Some(s) = &mut self.project else { return };
        match s.remove_object(&id) {
            Ok(()) => {
                self.work_at = Some(Instant::now());
                self.show_again();
                self.toast = Some((format!("Removed {label}"), Instant::now()));
            }
            Err(e) => self.toast = Some((format!("{e:#}"), Instant::now())),
        }
    }

    /// The `.cgeocad` file of the example project that has the model
    /// `scad`: the file in its folder with the name of the folder.
    pub(super) fn example_project(scad: &Path) -> Option<PathBuf> {
        let dir = scad.parent()?;
        let name = dir.file_name()?.to_string_lossy();
        let file = dir.join(format!("{name}.{EXTENSION}"));
        file.is_file().then_some(file)
    }
}
