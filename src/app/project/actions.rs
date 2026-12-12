//! The project actions of the window: New project, Add object, Add box,
//! Remove object, and the project of an example. The Objects list and the
//! File menu call them (`project_panel.rs`, `app.rs`).
//!
//! Add object opens a menu: a file, a box, a new model, or a model from a
//! template of a plugin. A new model and a model from a template are
//! written to a file that the user picks, and go into the open project.
//! File > New model asks, while a project is open, if the model goes into
//! the project or opens alone.

use crate::app::App;
use crate::app::plugin_menu::new_file_name;
use crate::app::project_file::{Shown, first_object};
use crate::app::project_menu::project_path;
use crate::ui;
use cgeocad_plugin_host::TemplateFile;
use cgeocad_scene::{EXTENSION, Object, Source};
use cgeocad_session::project::ProjectSession;
use eframe::egui::{self, Vec2};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The size of a new box object in mm.
pub(crate) const NEW_BOX: [f64; 3] = [100.0, 100.0, 100.0];

/// A choice of the Add object menu.
pub(crate) enum Add {
    /// A `.scad`, STL or 3MF file that exists.
    File,
    /// A box of `NEW_BOX`.
    Box,
    /// A new small model.
    Model,
    /// A new model from a template of a plugin.
    Template(Box<TemplateFile>),
}

impl App {
    /// Shows the scene `id`. The selected object stays when the scene shows
    /// it, else the first object of the scene shows. The camera stays.
    pub(crate) fn switch_scene(&mut self, id: &str) {
        self.flush_autosave();
        self.store_values();
        let old = self.view_frame();
        let cam = (self.cam.target, self.cam.yaw, self.cam.dist);
        let Some(s) = &mut self.project else { return };
        if let Err(e) = s.set_scene(id) {
            self.fail(format!("{e:#}"));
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
    pub(crate) fn new_project(&mut self) {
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
    pub(crate) fn new_project_at(&mut self, path: &Path) {
        let path = project_path(path);
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let mut s = ProjectSession::new_project(&path, Some(&stem));
        match s.save() {
            Ok(()) => self.open(path),
            Err(e) => self.error = Some(format!("Cannot write the project: {e:#}")),
        }
    }

    /// The menu of the Add object button `button`, below it. Its state is
    /// in the memory of the panel. Gives the choice of the user.
    pub(crate) fn add_menu(&mut self, ui: &mut egui::Ui, button: &egui::Response) -> Option<Add> {
        let id = ui.make_persistent_id("add_object_menu");
        let toggled = button.clicked();
        let was_open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        let open = was_open != toggled;
        ui.data_mut(|d| d.insert_temp(id, open));
        if !open {
            return None;
        }
        let templates: Vec<TemplateFile> = (self.plugins.host.templates(false).into_iter())
            .filter(|t| !t.example)
            .collect();
        let mut pick = None;
        let area = egui::Area::new(id.with("area"))
            .kind(egui::UiKind::Popup)
            .order(egui::Order::Foreground)
            .fixed_pos(button.rect.left_bottom() + Vec2::new(0.0, 4.0))
            .constrain(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(280.0);
                    if ui::menu_item(ui, "File…", ".scad, STL, 3MF", true, false).clicked() {
                        pick = Some(Add::File);
                    }
                    if ui::menu_item(ui, "Box", "", true, false).clicked() {
                        pick = Some(Add::Box);
                    }
                    if ui::menu_item(ui, "New model…", "", true, false)
                        .on_hover_text("Write a small model with parameters and add it")
                        .clicked()
                    {
                        pick = Some(Add::Model);
                    }
                    if !templates.is_empty() {
                        ui::menu_separator(ui);
                        ui::menu_header(ui, "New from a template");
                    }
                    for t in templates {
                        if ui::menu_item(ui, &t.title, &t.plugin_name, true, false)
                            .on_hover_text(
                                "Write the template to a file and add it with its plugin",
                            )
                            .clicked()
                        {
                            pick = Some(Add::Template(Box::new(t)));
                        }
                    }
                });
            });
        // A choice, Escape or a click outside the menu closes it.
        let outside =
            !toggled && ui.input(|i| i.pointer.any_click()) && !area.response.contains_pointer();
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if pick.is_some() || outside || escape {
            ui.data_mut(|d| d.insert_temp(id, false));
        }
        pick
    }

    /// Does the choice of the Add object menu.
    pub(crate) fn add_choice(&mut self, choice: Add) {
        match choice {
            Add::File => self.add_object_file(),
            Add::Box => self.add_object(Source::Box { size: NEW_BOX }, Some("Box")),
            Add::Model => self.new_model_in_project(None),
            Add::Template(t) => self.new_model_in_project(Some(&t)),
        }
    }

    /// Asks for a file name, writes a new model to it and adds the model
    /// to the open project. With a template `t`, the model has the text of
    /// the template and includes its plugin, as a template of the start
    /// page does: the click on the template is the yes of the user.
    pub(crate) fn new_model_in_project(&mut self, t: Option<&TemplateFile>) {
        let Some(s) = &self.project else { return };
        let dir = match (s.is_temp(), &self.temp_scad) {
            (true, Some(scad)) => scad.parent().map(Path::to_path_buf),
            _ => Some(s.base_dir().to_path_buf()),
        };
        let title = match t {
            Some(t) => format!("New {}", t.title),
            None => "New model".to_string(),
        };
        let mut d = rfd::FileDialog::new()
            .add_filter("OpenSCAD", &["scad"])
            .set_file_name(new_file_name(t))
            .set_title(title);
        if let Some(dir) = dir {
            d = d.set_directory(dir);
        }
        let Some(path) = d.save_file() else { return };
        let path = match crate::app::start::write_new(&path, t.map(|t| t.text.as_str())) {
            Ok(p) => p,
            Err(e) => {
                let text = format!("cannot write {}: {e}", path.display());
                self.toast = Some((text, Instant::now()));
                return;
            }
        };
        let objects = self
            .project
            .as_ref()
            .map_or(0, |s| s.project().objects.len());
        self.add_file(&path);
        let added = self
            .project
            .as_ref()
            .map_or(0, |s| s.project().objects.len())
            > objects;
        if let (Some(t), true) = (t, added && self.file.as_deref() == Some(path.as_path())) {
            self.include_plugin(&t.plugin);
        }
    }

    /// File > Add object: asks for a `.scad`, STL or 3MF file.
    pub(crate) fn add_object_file(&mut self) {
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
    pub(crate) fn add_file(&mut self, path: &Path) {
        let Some(s) = &self.project else { return };
        match s.source_for(path) {
            Ok(source) => self.add_object(source, None),
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    /// Adds an object at the origin of the active scene and shows it.
    pub(crate) fn add_object(&mut self, source: Source, name: Option<&str>) {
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
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    /// Adds a copy of the selected object and selects it. The copy is at
    /// the right of the other objects, in line with the selected object.
    pub(crate) fn duplicate_object(&mut self) {
        let id = self.object.clone();
        self.flush_autosave();
        self.store_values();
        let shift = self.copy_shift();
        let Some(s) = &mut self.project else { return };
        match s.duplicate_object(&id, shift) {
            Ok(new) => {
                self.work_at = Some(Instant::now());
                self.select_object(&new);
                // The copy can be out of the view: the view fits all
                // objects when they are built.
                self.fit_all_soon();
                let text = format!("Added {}", self.object_label());
                self.offer_undo(text);
            }
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    /// Removes the selected object. The next object shows.
    pub(crate) fn remove_object(&mut self) {
        let label = self.object_label();
        let id = self.object.clone();
        self.flush_autosave();
        let Some(s) = &mut self.project else { return };
        match s.remove_object(&id) {
            Ok(()) => {
                self.work_at = Some(Instant::now());
                self.show_again();
                self.offer_undo(format!("Removed {label}"));
            }
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    /// The `.cgeocad` file of the example project that has the model
    /// `scad`: the file in its folder with the name of the folder.
    pub(crate) fn example_project(scad: &Path) -> Option<PathBuf> {
        let dir = scad.parent()?;
        let name = dir.file_name()?.to_string_lossy();
        let file = dir.join(format!("{name}.{EXTENSION}"));
        file.is_file().then_some(file)
    }
}
