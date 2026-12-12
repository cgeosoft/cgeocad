//! The values of the selected object and the autosave of the project.
//! The set and the values of the window go into the object
//! (`store_values`), and the autosave writes the project to its work file
//! (`project_save` of the session). The open and the selection are in
//! `project_file.rs`.

use crate::app::{App, mtime};
use crate::definition::{self, DefPlace};
use crate::{params, presets};
use cgeocad_scene::Values;
use cgeocad_scene::ops::Op;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Changes of the same values in this time are one undo step.
pub(crate) const JOIN: Duration = Duration::from_secs(1);

/// The names of the values that differ between `old` and `new`, in name
/// order.
fn changed_keys(old: &Values, new: &Values) -> Vec<String> {
    let mut out: Vec<String> = (new.iter())
        .filter(|(k, v)| old.get(*k) != Some(*v))
        .map(|(k, _)| k.clone())
        .collect();
    out.extend(old.keys().filter(|k| !new.contains_key(*k)).cloned());
    out.sort();
    out
}

/// True when a change of the values `keys` of `object` joins the undo
/// step of `last`: the same values of the same object, a short time
/// after it. A change of the set is always a step of its own.
fn joins(
    last: Option<&(Instant, String, Vec<String>)>,
    object: &str,
    keys: &[String],
    now: Instant,
) -> bool {
    let Some((at, last_object, last_keys)) = last else {
        return false;
    };
    now.duration_since(*at) < JOIN
        && last_object == object
        && last_keys == keys
        && !keys.iter().any(|k| k == SET_KEY)
}

/// The name of a change of the set in the list of changed values.
const SET_KEY: &str = "set";

impl App {
    /// Applies the set `name` of the data of the model to the parameters.
    /// Gives the names that could not be applied.
    pub(crate) fn apply_named_set(&mut self, name: &str) -> Result<Vec<String>, String> {
        let set = self
            .def
            .set(name)
            .ok_or_else(|| format!("no parameter set '{name}' in {}", self.data_label()))?;
        Ok(presets::apply_set(set, &mut self.params))
    }

    /// Applies the values of the object to the parameters. Gives the names
    /// that could not be applied.
    pub(crate) fn apply_values(&mut self, values: &Values) -> Vec<String> {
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
    /// not have stays. A key that the active scene sets for the object goes
    /// to the scene (`scene_values`). The open of a project does not call
    /// this, so that the open changes nothing. A change of the same values
    /// a short time after the last one joins its undo step, so that the
    /// move of a slider is one step.
    pub(crate) fn store_values(&mut self) {
        let mut base = self.params.clone();
        for p in &mut base {
            p.value = p.default.clone();
        }
        if let Some(set) = self.active_set.as_deref().and_then(|n| self.def.set(n)) {
            presets::apply_set(set, &mut base);
        }
        let scene_values = self.scene_values();
        let Some(s) = &mut self.project else { return };
        let Some(o) = s.project().object(&self.object) else {
            return;
        };
        let mut ops = Vec::new();
        let mut keys: Vec<String> = Vec::new();
        let mut values: Values = o.values.clone();
        for (p, b) in self.params.iter().zip(&base) {
            let v = definition::json_of(&p.value);
            if let Some(old) = scene_values.get(&p.name) {
                if *old != v {
                    keys.push(format!("scene/{}", p.name));
                    ops.push(Op::SetSceneValue {
                        id: s.scene_id().to_string(),
                        object: self.object.clone(),
                        key: p.name.clone(),
                        value: Some(v),
                    });
                }
            } else if p.value != b.value {
                values.insert(p.name.clone(), v);
            } else {
                values.shift_remove(&p.name);
            }
        }
        if o.set != self.active_set {
            keys.push(SET_KEY.to_string());
            ops.push(Op::SetObjectSet {
                id: self.object.clone(),
                set: self.active_set.clone(),
            });
        }
        if o.values != values {
            keys.extend(changed_keys(&o.values, &values));
            ops.push(Op::SetValues {
                id: self.object.clone(),
                values,
            });
        }
        if ops.is_empty() {
            return;
        }
        let now = Instant::now();
        let join = joins(self.value_step.as_ref(), &self.object, &keys, now);
        match s.apply_joined(Op::Batch(ops), join) {
            Ok(()) => {
                self.work_at = Some(now);
                self.value_step = Some((now, self.object.clone(), keys));
                // A step of a place does not take a later change of a place.
                self.place_step = None;
            }
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    /// The values that the active scene sets for the selected object. They
    /// win over the values of the object.
    pub(crate) fn scene_values(&self) -> Values {
        (self.project.as_ref())
            .and_then(|s| s.project().scene(s.scene_id()))
            .and_then(|sc| sc.values.get(&self.object))
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default()
    }

    /// The file that the data of the model is read from: the work file
    /// after the window wrote it, else the project file.
    pub(crate) fn data_file(&self) -> Option<PathBuf> {
        self.project.as_ref()?.data_file()
    }

    /// The place of the data of the model for a writer: the entry in the
    /// work file. The work file gets the project first.
    pub(crate) fn work_place(&mut self) -> Result<DefPlace, String> {
        let s = self.project.as_mut().ok_or("no model is open")?;
        let work = s.ensure_work().map_err(|e| format!("{e:#}"))?;
        self.def_mtime = self.data_file().and_then(|f| mtime(&f));
        Ok(DefPlace::new(work, self.def_place.model.clone()))
    }

    /// Writes the project to its work file now.
    pub(crate) fn autosave_project(&mut self) {
        self.work_at = None;
        let Some(s) = &mut self.project else { return };
        if let Err(e) = s.autosave() {
            self.toast = Some((format!("Cannot write the project: {e:#}"), Instant::now()));
        }
        self.def_mtime = self.data_file().and_then(|f| mtime(&f));
    }

    /// Writes the waiting autosave of the project now.
    pub(crate) fn flush_project(&mut self) {
        if self.work_at.is_some() {
            self.autosave_project();
        }
    }

    /// Calls the autosave when the values stopped changing.
    pub(crate) fn poll_project(&mut self) {
        if self.work_at.is_some_and(|t| t.elapsed() > AUTOSAVE) {
            self.autosave_project();
        }
    }
}

use crate::params::Param;
use std::path::Path;

/// Auto save writes the set when the values do not change for this time.
pub(crate) const AUTOSAVE: Duration = Duration::from_millis(600);

impl App {
    pub(crate) fn reload_sets(&mut self) {
        let m = self.def_source_mtime();
        if m == self.def_mtime {
            return;
        }
        let Some(file) = self.data_file() else { return };
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        if cgeocad_scene::parse(&text).is_err() {
            return;
        }
        let parts = |params: &[Param]| {
            crate::part_param::selector(params).map(|(p, l)| (p.name.clone(), l.clone()))
        };
        let before = parts(&self.params);
        self.load_def();
        if parts(&self.params) != before {
            self.dirty_since = Some(Instant::now());
        }
        let Some(name) = self.active_set.clone() else {
            return;
        };
        if !self.sets.contains(&name) {
            self.active_set = None;
            self.set_edited = false;
            self.confirm_delete = false;
            self.toast = Some((format!("Set {name} is not in the file"), Instant::now()));
        } else if !self.set_edited {
            let before: Vec<_> = self.params.iter().map(|p| p.value.clone()).collect();
            let skipped = self.apply_named_set(&name);
            if self.params.iter().map(|p| &p.value).ne(before.iter()) {
                let text = match skipped {
                    Ok(s) if !s.is_empty() => format!("Skipped: {}", s.join(", ")),
                    Ok(_) => format!("Set {name} reloaded"),
                    Err(e) => e,
                };
                self.toast = Some((text, Instant::now()));
                self.dirty_since = Some(Instant::now());
            }
        }
        self.store_values();
    }

    /// Loads a set of the definition when a model opens: the set that was
    /// active last, else the first set. See `presets::autoload`.
    pub(crate) fn autoload_set(&mut self, scad: &Path) {
        let Some(name) = presets::autoload(scad, &self.sets) else {
            return;
        };
        let text = match self.apply_named_set(&name) {
            Ok(skipped) if !skipped.is_empty() => {
                format!("Loaded set {name}. Skipped: {}", skipped.join(", "))
            }
            Ok(_) => format!("Loaded set {name}"),
            Err(e) => {
                self.fail(e);
                return;
            }
        };
        self.toast = Some((text, Instant::now()));
        self.active_set = Some(name);
    }

    /// Makes `name` the active set with no edits, and writes it to the
    /// object. `None` is Model defaults.
    pub(crate) fn set_active(&mut self, name: Option<String>) {
        self.active_set = name;
        self.set_edited = false;
        self.confirm_delete = false;
        self.autosave_at = None;
        self.store_values();
    }

    /// Call after a value change. The values go to the object. The active
    /// set then has edits, and auto save writes them to the set when the
    /// values stop changing.
    pub(crate) fn mark_set_edited(&mut self) {
        self.set_edited = self.active_set.is_some();
        self.autosave_at = self.set_edited.then(Instant::now);
        self.store_values();
    }

    /// Writes the edits to the active set when auto save is on.
    pub(crate) fn autosave(&mut self) {
        self.autosave_at = None;
        if !self.cfg.autosave_sets || !self.set_edited {
            return;
        }
        let Some(name) = self.active_set.clone() else {
            return;
        };
        let saved = self.work_place().and_then(|place| {
            presets::save(&place, &name, &self.params).map_err(|e| e.to_string())
        });
        match saved {
            Ok(()) => {
                self.set_edited = false;
                self.load_def();
                self.store_values();
            }
            Err(e) => {
                self.toast = Some((format!("Cannot save set {name}: {e}"), Instant::now()));
            }
        }
    }

    /// Writes the waiting auto save now, before the active set or the model
    /// changes.
    pub(crate) fn flush_autosave(&mut self) {
        if self.autosave_at.is_some() {
            self.autosave();
        }
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/project_values.rs"]
mod tests;
