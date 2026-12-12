//! The build job of the window (see `crate::marks`).
//!
//! - `copies = off`, or a file that cannot have marks: one build of the
//!   whole model, then the parts job, as in version 0.8.0.
//! - Else the union build and the tree start at the same time. A tree
//!   without marks waits for the union build and gives its text to the
//!   parts job. A tree with marks shows its parts at once. The union build
//!   comes later on its own channel: the export, the volume and the slice
//!   use it.

use crate::app::{App, MeshInfo, Rendered};
use crate::assembly::Assembly;
use crate::marks::{FromTree, Marks, TreeResult, from_tree, may_have_marks, print_assembly};
use crate::mesh::Mesh;
use crate::openscad::{self, RenderOutput};
use crate::params::{self, Param};
use crate::settings::AppSettings;
use cgeocad_params::definition::Definition;
use cgeocad_plugin_host::api::Finding;
use cgeocad_plugin_host::{PluginHost, facts_from_model};
use cgeocad_scene::Step;
use cgeocad_session::plugins::ShapeMeshes;
use cgeocad_session::report::register_values;
use cgeocad_session::steps;
use cgeocad_store::config::Copies;
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::Duration;

/// The union build of a model whose view comes from the marks.
pub(crate) struct UnionJob {
    pub rx: Receiver<Result<Union, String>>,
    pub cancel: Arc<AtomicBool>,
}

/// The mesh of the whole model, built as one union.
pub(crate) struct Union {
    mesh: Arc<Mesh>,
    info: Option<MeshInfo>,
    log: String,
}

/// The marks of the model in the window, with the assembly for the plate.
pub(crate) struct MarkState {
    pub marks: Marks,
    /// The assembly of the print plate (`crate::marks::print_assembly`).
    /// `None` when the view does not come from the marks.
    pub print: Option<Arc<Assembly>>,
}

/// What the job thread needs.
pub(crate) struct BuildInput {
    pub cfg: AppSettings,
    pub file: PathBuf,
    pub params: Vec<Param>,
    pub def: Definition,
    /// The mesh steps of the object (`cgeocad_session::steps`).
    pub steps: Vec<Step>,
}

/// The results of the mesh steps of a build, by plugin: findings and report.
pub(crate) type StepResults = Vec<(String, Vec<Finding>, Value)>;

/// Runs the mesh steps of a build in the job thread, with its own plugin host.
struct Steps {
    host: Option<PluginHost>,
    shapes: ShapeMeshes,
    steps: Vec<Step>,
    values: Map<String, Value>,
}

impl Steps {
    pub(crate) fn new(def: &Definition, steps: Vec<Step>, params: &[Param]) -> Steps {
        let shapes = ShapeMeshes::default();
        let host = (!steps.is_empty())
            .then(|| steps::host_for(def, &shapes))
            .filter(|h| steps::any_active(h, &steps));
        Steps {
            host,
            shapes,
            steps,
            values: steps::values_of(params),
        }
    }

    /// `true` when a step of an included plugin changes the mesh.
    pub(crate) fn active(&self) -> bool {
        self.host.is_some()
    }

    /// Runs the steps on the union mesh. The marks give the facts and the meshes of the parts.
    pub(crate) fn run(&mut self, out: &mut RenderOutput, marks: Option<&Marks>) -> StepResults {
        let Some(host) = self.host.as_mut() else {
            return Vec::new();
        };
        let facts = match marks {
            Some(m) => {
                *self.shapes.lock().unwrap_or_else(|e| e.into_inner()) = m.shapes.clone();
                facts_from_model(&m.report.model, Some(&m.report.sizes), "")
            }
            None => Vec::new(),
        };
        let s = steps::apply(host, &out.mesh, &self.steps, &facts, &self.values);
        for f in s.findings() {
            out.log = format!("{}\n\n{}\n", out.log.trim_end(), f.text);
        }
        out.mesh = s.mesh;
        s.results
    }
}

/// The result of the union build as `Rendered`: the shells of the mesh, as
/// in version 0.8.0.
pub(crate) fn union_rendered(out: RenderOutput, params: &[Param]) -> Rendered {
    let mesh = Arc::new(out.mesh);
    let label = crate::part_param::shown_label(params);
    let mut assembly = Assembly::shells(&mesh, label.as_deref());
    // One shown part of a multicolor model: all shells take its color.
    if let Some(color) = crate::parts::shown_color(params, &out.log) {
        assembly.paint_all(color);
    }
    Rendered {
        info: MeshInfo::of(&mesh),
        mesh,
        assembly,
        log: out.log,
        elapsed: out.elapsed,
        marks: None,
        tree: None,
        union_later: false,
        step_results: Vec::new(),
        stepped: false,
    }
}

/// Waits for a thread and stops its build when `cancel` becomes true.
fn wait<T>(h: std::thread::ScopedJoinHandle<'_, T>, cancel: &AtomicBool, stop: &AtomicBool) -> T {
    while !h.is_finished() {
        if cancel.load(Ordering::Relaxed) {
            stop.store(true, Ordering::Relaxed);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))
}

/// The build job. It sends the view on `tx`. For a model whose view comes
/// from the marks, the union build follows on `utx`.
pub(crate) fn run(
    input: BuildInput,
    tx: Sender<Result<Rendered, String>>,
    utx: Sender<Result<Union, String>>,
    cancel: Arc<AtomicBool>,
) {
    let BuildInput {
        cfg,
        file,
        params,
        def,
        steps,
    } = input;
    let defines = params::defines(&params);
    let union = |stop: &Arc<AtomicBool>| {
        openscad::render(&cfg, &file, &defines, stop).map_err(|e| e.to_string())
    };
    // With mesh steps, the union build shows the model after the steps. A
    // model with marks still reads its tree for the facts of the parts.
    let mut steps = Steps::new(&def, steps, &params);
    let stepped = steps.active();
    if (cfg.copies == Copies::Off && !stepped) || !may_have_marks(&file) {
        register_values(&file, &def);
        let r = union(&cancel);
        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(Err("cancelled".into()));
            return;
        }
        let _ = tx.send(r.map(|mut out| {
            let results = steps.run(&mut out, None);
            let mut r = union_rendered(out, &params);
            r.step_results = results;
            r.stepped = stepped;
            r
        }));
        return;
    }
    // The tree first: it also checks the unit values that the union build
    // gets. The union build does not take the processor from the tree.
    let tree = from_tree(&cfg, &file, &params, &def, stepped, &cancel);
    std::thread::scope(|s| {
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let job = s.spawn(move || union(&st));
        if cancel.load(Ordering::Relaxed) {
            stop.store(true, Ordering::Relaxed);
            let _ = tx.send(Err("cancelled".into()));
            return;
        }
        let (tree, marks, note) = match tree {
            Ok(TreeResult {
                found:
                    FromTree::View {
                        assembly,
                        marks,
                        elapsed,
                    },
                ..
            }) if !stepped => {
                let mesh = assembly.mesh.clone();
                let _ = tx.send(Ok(Rendered {
                    info: MeshInfo::of_view(&mesh),
                    mesh,
                    assembly,
                    log: String::new(),
                    elapsed,
                    marks: Some(marks),
                    tree: None,
                    union_later: true,
                    step_results: Vec::new(),
                    stepped: false,
                }));
                let r = wait(job, &cancel, &stop).map(|out| Union {
                    info: MeshInfo::of(&out.mesh),
                    mesh: Arc::new(out.mesh),
                    log: out.log,
                });
                if !cancel.load(Ordering::Relaxed) {
                    let _ = utx.send(r);
                }
                return;
            }
            // The steps change the union: it shows the model, and the marks
            // give only the facts.
            Ok(TreeResult {
                found: FromTree::View { mut marks, .. },
                ..
            }) => {
                marks.view = false;
                marks.part_fact.clear();
                (None, Some(marks), None)
            }
            Ok(TreeResult {
                found: FromTree::Plain { tree, .. },
                ..
            }) => (Some(tree), None, None),
            Ok(TreeResult {
                found: FromTree::Panel { tree, marks, note },
                ..
            }) => (Some(tree), Some(marks), note),
            // The union build gives the error of the model, as before.
            Err(_) => (None, None, None),
        };
        let r = wait(job, &cancel, &stop);
        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(Err("cancelled".into()));
            return;
        }
        let _ = tx.send(r.map(|mut out| {
            let results = steps.run(&mut out, marks.as_ref());
            let mut r = union_rendered(out, &params);
            if let Some(n) = note {
                r.log = format!("{}\n\n{n}\n", r.log.trim_end());
            }
            r.tree = tree;
            r.marks = marks;
            r.step_results = results;
            r.stepped = stepped;
            r
        }));
    });
}

impl App {
    /// Keeps the marks of a new build, with the assembly of the plate.
    pub(crate) fn set_marks(&mut self, marks: Option<Marks>) {
        self.marks = marks.map(|marks| {
            let print = (marks.view)
                .then(|| {
                    self.assembly
                        .as_ref()
                        .map(|a| Arc::new(print_assembly(a, &marks)))
                })
                .flatten();
            MarkState { marks, print }
        });
        self.plugins_after_build();
    }

    /// Takes the union build of a model whose view comes from the marks.
    pub(crate) fn poll_union(&mut self) {
        let Some(job) = &self.union_job else {
            return;
        };
        match job.rx.try_recv() {
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.union_job = None,
            Ok(r) => {
                self.union_job = None;
                match r {
                    Ok(u) => {
                        self.mesh = Some(u.mesh);
                        self.info = u.info;
                        self.mesh_rev += 1;
                        self.log = u.log;
                    }
                    Err(e) if e == "cancelled" => {}
                    Err(e) => {
                        self.log = format!(
                            "The parts show, but the build of the whole model failed. \
                             The export needs it.\n\n{e}"
                        );
                    }
                }
            }
        }
    }
}
