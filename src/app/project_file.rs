//! The project of the window. A `.scad` file opens into its temporary
//! project, a `.cgeocad` file opens as it is (`cgeocad_session::project`).
//! The window shows one `scad` object of the project: the first one of the
//! active scene. Its set and its values go into the object, and the
//! autosave writes the project to its work file (`project_save` of the
//! session): the temporary project, or the working copy of a real project.
//!
//! This file has the open, the values of the object and the autosave.
//! `project_menu.rs` has Save project, Save project as, Discard changes
//! and the notices.

use super::{App, AUTOSAVE, mtime, state};
use crate::definition::{self, DefPlace};
use crate::{params, presets, recent};
use cgeocad_scene::ops::Op;
use cgeocad_scene::{EXTENSION, Source, Values};
use cgeocad_session::project::ProjectSession;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// True for the path of a project file.
pub(super) fn is_project(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// The first `scad` object of the active scene, else of the project.
fn first_scad(s: &ProjectSession) -> Option<String> {
    let scad = |id: &str| {
        s.project()
            .object(id)
            .is_some_and(|o| matches!(o.source, Source::Scad { .. }))
    };
    (s.objects().into_iter().map(|v| v.id))
        .chain(s.project().objects.iter().map(|o| o.id.clone()))
        .find(|id| scad(id))
}

impl App {
    /// Opens a `.scad` file into its temporary project, or a project file.
    /// The open project is written first. A project opens in the scene
    /// `scene`, else in its first scene.
    pub(super) fn open_in(&mut self, path: PathBuf, scene: Option<&str>) {
        self.close_project();
        let opened = if is_project(&path) {
            ProjectSession::open(&path).map(|s| (s, None, false))
        } else {
            ProjectSession::open_scad(&path).map(|(s, o)| (s, o.listed_in, o.made))
        };
        let (mut s, listed, made) = match opened {
            Ok(o) => o,
            Err(e) => {
                self.error = Some(format!("{e:#}"));
                return;
            }
        };
        if let Some(id) = scene
            && let Err(e) = s.set_scene(id)
        {
            self.toast = Some((format!("{e:#}"), Instant::now()));
        }
        let Some(object) = first_scad(&s) else {
            self.error = Some(format!(
                "{} has no OpenSCAD model. The window shows only OpenSCAD models of a project now",
                path.display()
            ));
            return;
        };
        self.work_offer = s.unsaved_work();
        self.listed_in = listed;
        self.project = Some(s);
        self.object = object;
        self.show_object(made);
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

    /// The path of the open project for the recent list, the state of the
    /// window and the thumbnail: the `.scad` file of a temporary project,
    /// else the project file.
    pub(super) fn recent_key(&self) -> Option<PathBuf> {
        let s = self.project.as_ref()?;
        if s.is_temp() {
            self.file.clone()
        } else {
            s.file().map(Path::to_path_buf)
        }
    }

    /// The text for the user of the place of the data: the name of the
    /// project file, or `the unsaved project of <name>.scad`.
    pub(super) fn data_label(&self) -> String {
        match self.project.as_ref().and_then(|s| s.file()) {
            Some(f) if !self.project.as_ref().is_some_and(|s| s.is_temp()) => {
                f.file_name().unwrap_or_default().to_string_lossy().into_owned()
            }
            _ => self.def_place.label(),
        }
    }

    /// Shows the selected object: its `.scad` file, the data of the model,
    /// its set and its values. `made` is true for a temporary project that
    /// the open made: then the last set and the last values of 0.9 come
    /// back from the state of the window, when it has them.
    pub(super) fn show_object(&mut self, made: bool) {
        let Some(s) = &self.project else { return };
        let Some(o) = s.project().object(&self.object) else {
            return;
        };
        let Some(key) = o.source.file().map(str::to_string) else {
            return;
        };
        let scad = s.path_of(&key);
        let (set, values) = (o.set.clone(), o.values.clone());
        let place_file = s.work_file().unwrap_or_default();
        let state_key = self.recent_key_for(&scad);
        let src = match std::fs::read_to_string(&scad) {
            Ok(src) => src,
            Err(e) => {
                // Without its model the window shows no project, so that no
                // change goes to the wrong object.
                self.error = Some(format!("cannot read {}: {e}", scad.display()));
                self.project = None;
                self.file = None;
                self.work_offer = None;
                self.listed_in = None;
                return;
            }
        };
        let saved = state::load(&state_key);
        self.def_place = DefPlace::new(place_file, key);
        self.params = params::parse(&src);
        self.mtime = mtime(&scad);
        self.load_def();
        self.active_set = None;
        self.set_edited = false;
        self.confirm_delete = false;
        self.new_set = None;
        self.autosave_at = None;
        match set {
            Some(name) if self.sets.contains(&name) => {
                if let Err(e) = self.apply_named_set(&name) {
                    self.toast = Some((e, Instant::now()));
                }
                self.active_set = Some(name);
            }
            Some(name) => {
                self.toast = Some((
                    format!("The model has no set {name}. The values are the defaults"),
                    Instant::now(),
                ));
            }
            None if made => self.autoload_set(&scad),
            None => {}
        }
        let skipped = self.apply_values(&values);
        if !skipped.is_empty() {
            self.toast = Some((format!("Skipped: {}", skipped.join(", ")), Instant::now()));
        }
        self.set_edited = self.active_set.is_some() && !values.is_empty();
        self.file = Some(scad);
        self.reset_model_view();
        if let Some(st) = &saved {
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
        if let Some(k) = self.recent_key() {
            self.recent = recent::add(&k);
        }
        self.model_opened();
    }

    /// The key of the state of the window for a project whose model is
    /// `scad`, before `self.file` is set.
    fn recent_key_for(&self, scad: &Path) -> PathBuf {
        match &self.project {
            Some(s) if !s.is_temp() => s.file().map(Path::to_path_buf).unwrap_or_default(),
            _ => scad.to_path_buf(),
        }
    }

    /// Applies the set `name` of the data of the model to the parameters.
    /// Gives the names that could not be applied.
    pub(super) fn apply_named_set(&mut self, name: &str) -> Result<Vec<String>, String> {
        let set = self
            .def
            .set(name)
            .ok_or_else(|| format!("no parameter set '{name}' in {}", self.data_label()))?;
        Ok(presets::apply_set(set, &mut self.params))
    }

    /// Applies the values of the object to the parameters. Gives the names
    /// that could not be applied.
    fn apply_values(&mut self, values: &Values) -> Vec<String> {
        let mut skipped = Vec::new();
        for (k, v) in values {
            let Some(p) = self.params.iter_mut().find(|p| p.name == *k) else {
                skipped.push(k.clone());
                continue;
            };
            match params::from_json(p, v) {
                Ok(x) => p.value = x,
                Err(_) => skipped.push(k.clone()),
            }
        }
        skipped
    }

    /// Writes the set and the values of the window to the selected object,
    /// and starts the timer of the autosave. A value that differs from the
    /// default with the set goes into the values of the object. A value
    /// that is the same goes out. A key for a parameter that the file does
    /// not have stays. The open of a project does not call this, so that
    /// the open changes nothing.
    pub(super) fn store_values(&mut self) {
        let mut base = self.params.clone();
        for p in &mut base {
            p.value = p.default.clone();
        }
        if let Some(set) = self.active_set.as_deref().and_then(|n| self.def.set(n)) {
            presets::apply_set(set, &mut base);
        }
        let Some(s) = &mut self.project else { return };
        let Some(o) = s.project().object(&self.object) else {
            return;
        };
        let mut values: Values = o.values.clone();
        for (p, b) in self.params.iter().zip(&base) {
            if p.value != b.value {
                values.insert(p.name.clone(), definition::json_of(&p.value));
            } else {
                values.shift_remove(&p.name);
            }
        }
        let mut ops = Vec::new();
        if o.set != self.active_set {
            ops.push(Op::SetObjectSet {
                id: self.object.clone(),
                set: self.active_set.clone(),
            });
        }
        if o.values != values {
            ops.push(Op::SetValues {
                id: self.object.clone(),
                values,
            });
        }
        if ops.is_empty() {
            return;
        }
        match s.apply(Op::Batch(ops)) {
            Ok(()) => self.work_at = Some(Instant::now()),
            Err(e) => self.toast = Some((format!("{e:#}"), Instant::now())),
        }
    }

    /// The file that the data of the model is read from: the work file
    /// after the window wrote it, else the project file.
    pub(super) fn data_file(&self) -> Option<PathBuf> {
        self.project.as_ref()?.data_file()
    }

    /// The place of the data of the model for a writer: the entry in the
    /// work file. The work file gets the project first.
    pub(super) fn work_place(&mut self) -> Result<DefPlace, String> {
        let s = self.project.as_mut().ok_or("no model is open")?;
        let work = s.ensure_work().map_err(|e| format!("{e:#}"))?;
        self.def_mtime = self.data_file().and_then(|f| mtime(&f));
        Ok(DefPlace::new(work, self.def_place.model.clone()))
    }

    /// Writes the project to its work file now.
    pub(super) fn autosave_project(&mut self) {
        self.work_at = None;
        let Some(s) = &mut self.project else { return };
        if let Err(e) = s.autosave() {
            self.toast = Some((format!("Cannot write the project: {e:#}"), Instant::now()));
        }
        self.def_mtime = self.data_file().and_then(|f| mtime(&f));
    }

    /// Writes the waiting autosave of the project now.
    pub(super) fn flush_project(&mut self) {
        if self.work_at.is_some() {
            self.autosave_project();
        }
    }

    /// Calls the autosave when the values stopped changing.
    pub(super) fn poll_project(&mut self) {
        if self.work_at.is_some_and(|t| t.elapsed() > AUTOSAVE) {
            self.autosave_project();
        }
    }
}
