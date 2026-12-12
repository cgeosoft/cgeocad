//! Background OpenSCAD model build, parts split, and slice preview launch.

use crate::app::*;

pub(crate) const DEBOUNCE: Duration = Duration::from_millis(350);

pub(crate) struct Rendered {
    pub(crate) mesh: Arc<Mesh>,
    pub(crate) info: Option<MeshInfo>,
    /// The shells of the mesh, or the parts of the marks.
    pub(crate) assembly: Assembly,
    pub(crate) log: String,
    pub(crate) elapsed: Duration,
    /// The marks of the model, when its tree has marks.
    pub(crate) marks: Option<crate::marks::Marks>,
    /// The text of the tree without marks, for the parts job.
    pub(crate) tree: Option<String>,
    /// The mesh is the view of the marks. The union build comes later
    /// (`marks_job::UnionJob`).
    pub(crate) union_later: bool,
    /// The results of the mesh steps of the plugins.
    pub(crate) step_results: marks_job::StepResults,
    /// True when mesh steps changed the mesh: the view shows the shells of
    /// the changed mesh, without the module split.
    pub(crate) stepped: bool,
}

pub(crate) struct RenderJob {
    pub(crate) rx: Receiver<Result<Rendered, String>>,
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) started: Instant,
    /// The parameter values of this render.
    pub(crate) params: Vec<Param>,
}

/// Background render of each part, for the parts of the 3D view.
pub(crate) type PartsResult = Result<(Option<Assembly>, Vec<String>), String>;

pub(crate) struct PartsJob {
    /// `None`: the model has no parts, and the shells of the mesh stay.
    /// The notes go to the OpenSCAD output.
    pub(crate) rx: Receiver<PartsResult>,
    pub(crate) cancel: Arc<AtomicBool>,
    /// The mesh revision that the parts are for.
    pub(crate) mesh_rev: u64,
    /// The Parts card shows this while the job runs.
    pub(crate) note: &'static str,
}

pub(crate) struct MeshInfo {
    pub(crate) bounds: Bounds,
    pub(crate) volume: f32,
    pub(crate) open_edges: usize,
}

impl MeshInfo {
    pub(crate) fn of(m: &Mesh) -> Option<MeshInfo> {
        m.bounds().map(|bounds| MeshInfo {
            bounds,
            volume: m.volume().abs(),
            open_edges: m.open_edges(),
        })
    }

    /// The figures of the view of a model with marks. The open edges of
    /// separate parts mean nothing: the union build gives them later.
    pub(crate) fn of_view(m: &Mesh) -> Option<MeshInfo> {
        m.bounds().map(|bounds| MeshInfo {
            bounds,
            volume: m.volume().abs(),
            open_edges: 0,
        })
    }
}

/// The files that an export wrote, and a note (for example the parts that
/// it left out).
pub(crate) type Exported = (Vec<PathBuf>, Option<String>);

impl App {
    /// Starts the first build of a model that shows. The open of a project
    /// sends the event of the open (`open_in`), a selection does not.
    pub(crate) fn model_opened(&mut self) {
        self.slice_rev += 1;
        self.fit_pending = true;
        self.thumb_due = true;
        self.error = None;
        self.start_render();
    }

    /// Re-reads the file after an outside change and keeps edited values.
    pub(crate) fn reload(&mut self) {
        let Some(path) = self.file.clone() else {
            return;
        };
        let Ok(src) = std::fs::read_to_string(&path) else {
            return;
        };
        let mut fresh = params::parse(&src);
        self.def.apply_parts(&mut fresh);
        for p in &mut fresh {
            if let Some(old) = self.params.iter().find(|o| o.name == p.name && o.changed())
                && std::mem::discriminant(&old.value) == std::mem::discriminant(&p.value)
            {
                p.value = old.value.clone();
            }
        }
        self.params = fresh;
        self.plugins.feeds = plugins::plugin_feeds(&src, &self.plugins.host);
        self.reload_sets();
        self.store_values();
        self.mtime = mtime(&path);
        self.start_render();
    }

    /// The time of the file that the data comes from.
    pub(crate) fn def_source_mtime(&self) -> Option<SystemTime> {
        self.data_file().and_then(|f| mtime(&f))
    }

    /// Reads the data of the model from the project, and gives its parts
    /// to the part parameter. The project takes the entries of its file
    /// first, when a writer or another program changed it. A file that
    /// cannot be read keeps the data of the project. The problems go to
    /// the console, and a new problem to a message.
    pub(crate) fn load_def(&mut self) {
        let name = self.data_label();
        let mut notes = Vec::new();
        let entry = match &mut self.project {
            Some(s) => {
                if let Err(e) = s.sync_models() {
                    notes.push(format!("{e:#}"));
                }
                (s.project().model(&self.def_place.model).cloned()).unwrap_or_default()
            }
            None => Default::default(),
        };
        self.def_mtime = self.def_source_mtime();
        self.def = definition::parse_entry(&entry);
        let warnings = self.def.warnings.clone();
        notes.extend(
            (warnings.into_iter())
                .chain(self.def.apply_parts(&mut self.params))
                .map(|w| format!("{name}: {w}")),
        );
        if notes != self.def_notes
            && let Some(first) = notes.first()
        {
            self.toast = Some((first.clone(), Instant::now()));
        }
        self.def_notes = notes;
        self.sets = self.def.set_names();
        self.plugins_open();
    }

    /// Probes the OpenSCAD binary again.
    pub(crate) fn check_openscad(&mut self) {
        openscad::forget();
        let binary = self.cfg.binary();
        let probe = openscad::probe(&binary);
        let was_missing = self.no_manifold.is_some();
        self.no_manifold = (!probe.manifold).then_some((binary, probe));
        if was_missing && self.no_manifold.is_none() && self.mesh.is_none() {
            self.start_render();
        }
    }

    pub(crate) fn start_render(&mut self) {
        let Some(file) = self.file.clone() else {
            return;
        };
        // CgeoCAD needs Manifold. The notice tells how to get it.
        if self.no_manifold.is_some() {
            return;
        }
        if let Some(j) = self.job.take() {
            j.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(j) = self.parts_job.take() {
            j.cancel.store(true, Ordering::Relaxed);
        }
        self.cancel_union();
        self.dirty_since = None;
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let (utx, urx) = channel();
        let input = marks_job::BuildInput {
            cfg: self.cfg.clone(),
            file,
            params: self.params.clone(),
            def: self.plugins_def(),
            steps: self.object_steps(),
        };
        let c = cancel.clone();
        // The shells and the checks can take a moment for a large mesh.
        std::thread::spawn(move || marks_job::run(input, tx, utx, c));
        self.union_job = Some(marks_job::UnionJob {
            rx: urx,
            cancel: cancel.clone(),
        });
        self.job = Some(RenderJob {
            rx,
            cancel,
            started: Instant::now(),
            params: self.params.clone(),
        });
    }

    pub(crate) fn cancel_parts(&mut self) {
        if let Some(j) = self.parts_job.take() {
            j.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn cancel_union(&mut self) {
        if let Some(j) = self.union_job.take() {
            j.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn set_assembly(&mut self, assembly: Option<Assembly>) {
        self.assembly = assembly.map(Arc::new);
        self.assembly_rev += 1;
        let parts = self.assembly.as_ref().and_then(|a| a.bounds(&[]));
        (self.view3d.section).set_bounds(section::Space::Model, parts);
    }

    /// Finds the parts of the new mesh in the background, with
    /// `csg_split::find_parts`: a multicolor part list, a part list or the
    /// module split. The parts then replace the shells of the mesh. A model
    /// that shows one part of its multicolor list keeps the shells,
    /// in the color of that part. Call it after `self.log` has the log of
    /// the build.
    pub(crate) fn color_parts(&mut self, params: Vec<Param>, tree: Option<String>) {
        self.cancel_parts();
        let Some(file) = self.file.clone() else {
            return;
        };
        let cfg = self.cfg.clone();
        // The same values as the main build.
        let defines = params::defines(&params);
        let paint = crate::parts::shown_color(&params, &self.log);
        let note = if crate::parts::needs_render(&params) {
            "Building the named parts…"
        } else if crate::part_param::needs_render(&params) {
            "Building the parts…"
        } else {
            "Finding the parts…"
        };
        self.start_parts_job(paint, note, move |cancel| {
            crate::csg_split::find_parts_in(&cfg, &file, &params, &defines, tree.as_deref(), cancel)
        });
    }

    /// Starts a background job that renders the parts of the current mesh
    /// one by one. When it is done, its parts replace the shells of the mesh
    /// in the 3D view (see `Assembly::assemble`). When `render` gives
    /// `None`, the shells stay. `paint` gives all printed parts one color. A
    /// new build or file cancels the job. The Parts card shows `note` while
    /// the job runs.
    pub(crate) fn start_parts_job(
        &mut self,
        paint: Option<[u8; 3]>,
        note: &'static str,
        render: impl FnOnce(&Arc<AtomicBool>) -> anyhow::Result<Option<crate::csg_split::Split>>
        + Send
        + 'static,
    ) {
        self.cancel_parts();
        let Some(mesh) = self.mesh.clone() else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let c = cancel.clone();
        std::thread::spawn(move || {
            let r = render(&c)
                .map(|found| match found {
                    Some(s) => {
                        let mut a = Assembly::from_split(&mesh, &s);
                        if let Some(color) = paint {
                            a.paint_all(color);
                        }
                        (Some(a), s.notes)
                    }
                    None => (None, Vec::new()),
                })
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(r);
        });
        self.parts_job = Some(PartsJob {
            rx,
            cancel,
            mesh_rev: self.mesh_rev,
            note,
        });
    }

    /// Slices the plate in the background.
    pub(crate) fn start_slice(&mut self) {
        let Some(o) = self.opt.outcome.clone() else {
            return;
        };
        self.slice_dirty_since = None;
        let (tx, rx) = channel();
        let s = self.settings;
        let rev = self.plate_key();
        std::thread::spawn(move || {
            let t = Instant::now();
            let mesh = o.plate_mesh();
            let r = slicer::slice(&mesh, &s);
            let _ = tx.send((rev, r, t.elapsed()));
        });
        self.slice_for_rev = rev;
        self.slice_job = Some(rx);
    }

    /// True when the slice preview must follow the plate: in the Optimize
    /// tab, or for a tool call.
    pub(crate) fn slice_wanted(&self) -> bool {
        self.tab_view() == TabView::Plate || self.tool_needs_slice()
    }
}
