use super::*;

impl App {
    /// Shows the selected object again after the project changed, for
    /// example after Discard changes. An object that is gone gives the
    /// first object.
    pub(crate) fn show_again(&mut self) {
        let Some(s) = &self.project else { return };
        if s.project().object(&self.object).is_none() {
            self.object = first_object(s);
        }
        self.show_object(Shown::Selected);
    }

    /// Shows the selected object. A `scad` object shows its `.scad` file,
    /// the data of the model, its set and its values. Another object, or no
    /// object, shows without parameters (`show_mesh`).
    pub(crate) fn show_object(&mut self, how: Shown) {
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
    pub(crate) fn take_values(
        &mut self,
        set: Option<String>,
        values: &Values,
        autoload: Option<&Path>,
    ) {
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
    pub(crate) fn show_values_again(&mut self) {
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
    pub(crate) fn show_mesh(&mut self, source: Option<&Source>, how: Shown) {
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
    pub(crate) fn recent_key_for(&self, scad: &Path) -> PathBuf {
        self.recent_key().unwrap_or_else(|| scad.to_path_buf())
    }
}
