//! The project of the window. A `.scad` file opens into its temporary
//! project, a `.cgeocad` file opens as it is (`cgeocad_session::project`).
//! The window shows one object of the project: the selected object. At the
//! open, this is the first `scad` object of the active scene. The set and
//! the values of a `scad` object go into the object, and the autosave
//! writes the project to its work file (`project_save` of the session):
//! the temporary project, or the working copy of a real project. A `mesh`
//! or `box` object shows its mesh, without parameters.
//!
//! This file has the open and the selection. `project_values.rs` has the
//! values of the object and the autosave, `project_menu.rs` Save project,
//! Save project as, Discard changes and the notices, `project_panel.rs` the
//! project card and the Objects list, and `project_actions.rs` New project,
//! Add object and Remove.

use super::{App, MeshInfo, mtime, state};
use crate::assembly::Assembly;
use crate::definition::DefPlace;
use crate::telemetry::{self, Event};
use crate::{params, recent};
use cgeocad_scene::{EXTENSION, Source, Values};
use cgeocad_session::project::ProjectSession;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

/// True for the path of a project file.
pub(super) fn is_project(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// How an object comes to show.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shown {
    /// A new temporary project: the last set and the last values of 0.9
    /// come back from the state of the window.
    Made,
    /// The open of a project.
    Opened,
    /// A click in the Objects list. The panels stay as they are.
    Selected,
}

/// The object that shows at the open: the first `scad` object of the active
/// scene, else of the project, else the first object of the scene, else of
/// the project. Empty for a project without objects.
pub(super) fn first_object(s: &ProjectSession) -> String {
    let scad = |id: &str| {
        s.project()
            .object(id)
            .is_some_and(|o| matches!(o.source, Source::Scad { .. }))
    };
    let ids: Vec<String> = (s.objects().into_iter().map(|v| v.id))
        .chain(s.project().objects.iter().map(|o| o.id.clone()))
        .collect();
    (ids.iter().find(|id| scad(id)))
        .or(ids.first())
        .cloned()
        .unwrap_or_default()
}

/// The first object of the active scene, else of the project, whose file
/// is `model`.
fn object_of_model(s: &ProjectSession, model: &Path) -> Option<String> {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let want = real(model);
    let of = |id: &str| {
        (s.project().object(id))
            .and_then(|o| o.source.file())
            .is_some_and(|f| real(&s.path_of(f)) == want)
    };
    (s.objects().into_iter().map(|v| v.id))
        .chain(s.project().objects.iter().map(|o| o.id.clone()))
        .find(|id| of(id))
}

impl App {
    /// Opens a `.scad` file into its temporary project, or a project file.
    /// The open project is written first. A project opens in the scene
    /// `scene`, else in its first scene.
    pub(super) fn open_in(&mut self, path: PathBuf, scene: Option<&str>) {
        self.open_with(path, scene, None);
    }

    /// `open_in`, and shows the object of the model `model` when the
    /// project has one.
    pub(super) fn open_with(&mut self, path: PathBuf, scene: Option<&str>, model: Option<&Path>) {
        self.close_project();
        self.scene_reset();
        let opened = if is_project(&path) {
            ProjectSession::open(&path).map(|s| (s, None, false))
        } else {
            ProjectSession::open_scad(&path).map(|(s, o)| (s, o.listed_in, o.made))
        };
        let temp_scad = (!is_project(&path)).then(|| path.clone());
        let (mut s, listed, made) = match opened {
            Ok(o) => o,
            Err(e) => {
                self.error = Some(format!("{e:#}"));
                return;
            }
        };
        // The scene and the object of the last time, when the caller names
        // none and they still exist.
        let last = (temp_scad.clone())
            .or_else(|| s.file().map(Path::to_path_buf))
            .and_then(|k| state::load(&k));
        let last_of = |k: &str| {
            (last.as_ref())
                .and_then(|st| st.get(k)?.as_str().map(str::to_string))
        };
        if let Some(id) = scene {
            if let Err(e) = s.set_scene(id) {
                self.fail(format!("{e:#}"));
            }
        } else if let Some(id) = last_of("scene") {
            let _ = s.set_scene(&id);
        }
        self.show_all = (last.as_ref())
            .and_then(|st| st.get("show_all")?.as_bool())
            .unwrap_or(false);
        self.place_new = None;
        let shown = |id: &str| s.objects().iter().any(|v| v.id == id);
        self.object = model
            .and_then(|m| object_of_model(&s, m))
            .or_else(|| last_of("object").filter(|id| shown(id)))
            .unwrap_or_else(|| first_object(&s));
        self.temp_scad = temp_scad;
        self.work_offer = s.unsaved_work();
        self.work_changes = self.work_offer.as_ref().and_then(|_| s.work_changes());
        self.listed_in = listed;
        self.project = Some(s);
        self.show_object(if made { Shown::Made } else { Shown::Opened });
        if self.project.is_some() {
            if let Some(k) = self.recent_key() {
                self.recent = recent::add(&k);
            }
            telemetry::event(Event::ModelOpened {
                parameters: self.params.len(),
            });
        }
    }

    /// Shows the object `id` of the open project. The values of the object
    /// that showed are in the project already. Its set autosave runs now.
    /// The camera stays where it is in the room (`keep_camera`).
    pub(super) fn select_object(&mut self, id: &str) {
        if id == self.object {
            return;
        }
        self.flush_autosave();
        self.store_values();
        let old = self.view_frame();
        let cam = (self.cam.target, self.cam.yaw, self.cam.dist);
        self.object = id.to_string();
        self.show_object(Shown::Selected);
        // With all objects in the view, the camera stays in the room. Else
        // the view fits the new object after its build.
        if self.show_all {
            self.keep_camera(old, cam);
        }
    }

    pub(super) fn open(&mut self, path: PathBuf) {
        self.open_in(path, None);
    }

    /// Writes the open project and the state of the window before another
    /// project opens or the window closes.
    pub(super) fn close_project(&mut self) {
        // The model that closes gets a new thumbnail.
        self.queue_thumb();
        self.flush_autosave();
        self.flush_project();
        self.save_state();
    }

    /// File > Close project: writes the open project and the state of the
    /// window, then shows the start page. Changes that are not in the
    /// project file stay in the working copy: the next open of the project
    /// offers them.
    pub(super) fn close_to_start(&mut self) {
        if self.project.is_none() {
            return;
        }
        // A project with changes that are not in its file asks first.
        if self.asks_at_close() {
            self.close_question = Some(super::close_ask::CloseTo::StartPage);
            return;
        }
        self.close_to_start_now();
    }

    /// `close_to_start` without the question.
    pub(super) fn close_to_start_now(&mut self) {
        if self.project.is_none() {
            return;
        }
        self.close_project();
        self.scene_reset();
        self.project = None;
        self.object.clear();
        self.temp_scad = None;
        self.work_offer = None;
        self.work_discard_ask = false;
        self.discard_ask = false;
        self.listed_in = None;
        self.place_new = None;
        self.undo_offer = None;
        // No object: the parameters, the build, the mesh and the tabs of
        // the plugins go away.
        self.show_mesh(None, Shown::Selected);
        self.mesh = None;
        self.set_assembly(None);
        self.show_log = false;
    }

    /// The path of the open project for the recent list, the state of the
    /// window and the thumbnail: the `.scad` file of a temporary project,
    /// else the project file.
    pub(super) fn recent_key(&self) -> Option<PathBuf> {
        let s = self.project.as_ref()?;
        if s.is_temp() {
            self.temp_scad.clone()
        } else {
            s.file().map(Path::to_path_buf)
        }
    }

    /// The text for the user of the place of the data: the name of the
    /// project file, or `the unsaved project of <name>.scad`.
    pub(super) fn data_label(&self) -> String {
        match (&self.project, &self.temp_scad) {
            (Some(s), Some(scad)) if s.is_temp() => format!(
                "the unsaved project of {}",
                scad.file_name().unwrap_or_default().to_string_lossy()
            ),
            (Some(s), _) if s.file().is_some() => (s.file())
                .and_then(Path::file_name)
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            _ => self.def_place.label(),
        }
    }

    /// Shows the selected object again after the project changed, for
    /// example after Discard changes. An object that is gone gives the
    /// first object.
    pub(super) fn show_again(&mut self) {
        let Some(s) = &self.project else { return };
        if s.project().object(&self.object).is_none() {
            self.object = first_object(s);
        }
        self.show_object(Shown::Selected);
    }

    /// Shows the selected object. A `scad` object shows its `.scad` file,
    /// the data of the model, its set and its values. Another object, or no
    /// object, shows without parameters (`show_mesh`).
    pub(super) fn show_object(&mut self, how: Shown) {
        let Some(s) = &self.project else { return };
        let source = s.project().object(&self.object).map(|o| o.source.clone());
        let Some(Source::Scad { file: key }) = source else {
            self.show_mesh(source.as_ref(), how);
            return;
        };
        let Some(o) = s.project().object(&self.object) else {
            return;
        };
        let made = how == Shown::Made;
        let scad = s.path_of(&key);
        let (set, values) = (o.set.clone(), o.values.clone());
        let place_file = s.work_file().unwrap_or_default();
        let state_key = self.recent_key_for(&scad);
        let src = match std::fs::read_to_string(&scad) {
            Ok(src) => src,
            Err(e) => {
                // The object shows without its model, so that no change goes
                // to the wrong model. The project and its other objects stay.
                self.show_mesh(None, how);
                self.error = Some(format!("cannot read {}: {e}", scad.display()));
                return;
            }
        };
        let saved = state::load(&state_key);
        // A model without stored settings: the Render tab selects the
        // photo settings when it opens.
        if how != Shown::Selected {
            self.photo_first = saved.is_none();
        }
        self.def_place = DefPlace::new(place_file, key);
        self.params = params::parse(&src);
        self.mtime = mtime(&scad);
        // The plugins read the source of `file` in `load_def`.
        self.file = Some(scad.clone());
        self.load_def();
        self.take_values(set, &values, made.then_some(scad.as_path()));
        self.reset_model_view();
        if let Some(st) = saved.as_ref().filter(|_| how != Shown::Selected) {
            self.restore_panels(st);
            if made && self.restore_params(st) {
                self.set_edited = self.active_set.is_some();
                let text = match &self.active_set {
                    Some(n) => format!("Restored your last values of set {n}"),
                    None => "Restored your last values".to_string(),
                };
                self.toast = Some((text, Instant::now()));
            }
        }
        // A new temporary project takes the set and the values of 0.9.
        // Another project does not change at the open.
        if made {
            self.store_values();
        }
        self.model_opened();
    }

    /// Gives the parameters the set `set` and the values `values` of the
    /// selected object, and the values of the scene. The parameters have
    /// their defaults before the call. `autoload` is the `.scad` file of a
    /// new temporary project: without a set, it loads the set of 0.9.
    fn take_values(&mut self, set: Option<String>, values: &Values, autoload: Option<&Path>) {
        self.active_set = None;
        self.set_edited = false;
        self.confirm_delete = false;
        self.new_set = None;
        self.autosave_at = None;
        match set {
            Some(name) if self.sets.contains(&name) => {
                if let Err(e) = self.apply_named_set(&name) {
                    self.fail(e);
                }
                self.active_set = Some(name);
            }
            Some(name) => {
                self.toast = Some((
                    format!("The model has no set {name}. The values are the defaults"),
                    Instant::now(),
                ));
            }
            None => {
                if let Some(scad) = autoload {
                    self.autoload_set(scad);
                }
            }
        }
        // The values of the scene win over the values of the object.
        let scene_values = self.scene_values();
        let mut skipped = self.apply_values(values);
        skipped.extend(self.apply_values(&scene_values));
        if !skipped.is_empty() {
            self.toast = Some((format!("Skipped: {}", skipped.join(", ")), Instant::now()));
        }
        self.set_edited =
            self.active_set.is_some() && !(values.is_empty() && scene_values.is_empty());
    }

    /// Shows the set and the values of the selected `scad` object again
    /// after the project changed, for example after Undo: the data of the
    /// model, the parameters and a new build. The view, the selection and
    /// the tabs stay as they are.
    pub(super) fn show_values_again(&mut self) {
        let Some(s) = &self.project else { return };
        let Some(o) = s.project().object(&self.object) else {
            return;
        };
        let (set, values) = (o.set.clone(), o.values.clone());
        self.load_def();
        for p in &mut self.params {
            p.value = p.default.clone();
        }
        self.take_values(set, &values, None);
        self.dirty_since = None;
        self.start_render();
    }

    /// Shows a `mesh` or `box` object, or no object. The 3D view shows the
    /// mesh. The object has no parameters, no sets and no build.
    fn show_mesh(&mut self, source: Option<&Source>, how: Shown) {
        if let Some(j) = self.job.take() {
            j.cancel.store(true, Ordering::Relaxed);
        }
        let place_file = (self.project.as_ref())
            .and_then(|s| s.work_file())
            .unwrap_or_default();
        self.def_place = DefPlace::new(place_file, String::new());
        self.file = None;
        self.mtime = None;
        self.params.clear();
        self.active_set = None;
        self.set_edited = false;
        self.confirm_delete = false;
        self.new_set = None;
        self.autosave_at = None;
        self.dirty_since = None;
        self.load_def();
        self.reset_model_view();
        if how != Shown::Selected
            && let Some(st) = self.recent_key().and_then(|k| state::load(&k))
        {
            self.restore_panels(&st);
        }
        let mesh = match (source, &self.project) {
            (Some(Source::Mesh { file }), Some(s)) => {
                Some(cgeocad_session::project_build::read_mesh(&s.path_of(file)))
            }
            (Some(Source::Box { size }), _) => {
                Some(Ok(cgeocad_session::project_build::box_mesh(*size)))
            }
            _ => None,
        };
        self.log.clear();
        self.error = None;
        match mesh {
            Some(Ok(m)) => {
                self.info = MeshInfo::of(&m);
                let m = Arc::new(m);
                let label = self.object_label();
                self.set_assembly(Some(Assembly::shells(&m, Some(&label))));
                self.mesh = Some(m);
                self.mesh_rev += 1;
                self.fit_pending = false;
                self.fit_view();
                self.place_new_object();
            }
            Some(Err(e)) => self.error = Some(format!("{e:#}")),
            None => {}
        }
        self.slice_rev += 1;
    }

    /// The key of the state of the window for a project whose model is
    /// `scad`, before `self.file` is set.
    fn recent_key_for(&self, scad: &Path) -> PathBuf {
        self.recent_key().unwrap_or_else(|| scad.to_path_buf())
    }
}
