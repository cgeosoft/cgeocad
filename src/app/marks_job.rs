//! The build job of the window (see `crate::marks`).
//!
//! - `copies = off`, or a file that cannot have marks: one build of the
//!   whole model, then the parts job, as in CoCAD 0.8.0.
//! - Else the union build and the tree start at the same time. A tree
//!   without marks waits for the union build and gives its text to the
//!   parts job. A tree with marks shows its parts at once. The union build
//!   comes later on its own channel: the export, the volume and the slice
//!   use it.

use super::{App, MeshInfo, Rendered};
use crate::assembly::Assembly;
use crate::marks::{FromTree, Marks, TreeResult, from_tree, may_have_marks, print_assembly};
use crate::mesh::Mesh;
use crate::openscad::{self, RenderOutput};
use crate::params::{self, Param};
use crate::settings::AppSettings;
use cocad_params::definition::Definition;
use cocad_session::report::register_values;
use cocad_store::config::Copies;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::Duration;

/// The union build of a model whose view comes from the marks.
pub(super) struct UnionJob {
    pub rx: Receiver<Result<Union, String>>,
    pub cancel: Arc<AtomicBool>,
}

/// The mesh of the whole model, built as one union.
pub(super) struct Union {
    mesh: Arc<Mesh>,
    info: Option<MeshInfo>,
    log: String,
}

/// The marks of the model in the window, with the assembly for the plate.
pub(super) struct MarkState {
    pub marks: Marks,
    /// The assembly of the print plate (`crate::marks::print_assembly`).
    /// `None` when the view does not come from the marks.
    pub print: Option<Arc<Assembly>>,
}

/// What the job thread needs.
pub(super) struct BuildInput {
    pub cfg: AppSettings,
    pub file: PathBuf,
    pub params: Vec<Param>,
    pub def: Definition,
}

/// The result of the union build as `Rendered`: the shells of the mesh, as
/// in CoCAD 0.8.0.
pub(super) fn union_rendered(out: RenderOutput, params: &[Param]) -> Rendered {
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
pub(super) fn run(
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
    } = input;
    let defines = params::defines(&params);
    let union = |stop: &Arc<AtomicBool>| {
        openscad::render(&cfg, &file, &defines, stop).map_err(|e| e.to_string())
    };
    let first = register_values(&file, &def);
    if cfg.copies == Copies::Off || !may_have_marks(&file) {
        let r = union(&cancel);
        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(Err("cancelled".into()));
            return;
        }
        let _ = tx.send(r.map(|out| union_rendered(out, &params)));
        return;
    }
    std::thread::scope(|s| {
        let mut stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let mut job = s.spawn(move || union(&st));
        let tree = from_tree(&cfg, &file, &params, &def, &cancel);
        if let Ok(TreeResult { defines: d, .. }) = &tree
            && *d != first
        {
            // A unit value is not used: the union builds again without it.
            stop.store(true, Ordering::Relaxed);
            let _ = wait(job, &cancel, &stop);
            stop = Arc::new(AtomicBool::new(false));
            let st = stop.clone();
            job = s.spawn(move || union(&st));
        }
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
            }) => {
                let mesh = assembly.mesh.clone();
                let _ = tx.send(Ok(Rendered {
                    info: MeshInfo::of(&mesh),
                    mesh,
                    assembly,
                    log: String::new(),
                    elapsed,
                    marks: Some(marks),
                    tree: None,
                    union_later: true,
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
        let _ = tx.send(r.map(|out| {
            let mut r = union_rendered(out, &params);
            if let Some(n) = note {
                r.log = format!("{}\n\n{n}\n", r.log.trim_end());
            }
            r.tree = tree;
            r.marks = marks;
            r
        }));
    });
}

impl App {
    /// Keeps the marks of a new build, with the assembly of the plate.
    pub(super) fn set_marks(&mut self, marks: Option<Marks>) {
        self.marks = marks.map(|marks| {
            let print = (marks.view)
                .then(|| self.assembly.as_ref().map(|a| Arc::new(print_assembly(a, &marks))))
                .flatten();
            MarkState { marks, print }
        });
    }

    /// Takes the union build of a model whose view comes from the marks.
    pub(super) fn poll_union(&mut self) {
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
