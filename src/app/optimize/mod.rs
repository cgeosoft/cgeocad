//! The Optimize tab: the print preparation of the model (see
//! `docs/optimize-tab.md`, "Optimize tab layout").
//!
//! - The state of the tab (`pipeline::State`) is stored per model in
//!   `models.json` (see `state.rs`).
//! - The pipeline (`crate::optimize::pipeline::run`) runs in a background
//!   thread when the tab or an export needs it and an input changed: the
//!   parts of the model, the state, the layer heights or the limits.
//! - The 3D view of the tab shows the plate on the bed, or the layers of
//!   the slice preview of the plate. There is one plate: the print area
//!   sets the fit of the parts and the splits. When the parts need more room
//!   than the bed, the slicer arranges them on its plates.
//! - The STL and 3MF exports write the plate. STEP writes the model.

use crate::app::tabs::TabView;
use crate::app::{App, fmt_duration, rgb, setting, stat};
use crate::assembly::{Assembly, PALETTE, Source};
use crate::export::{self, Format, Meta};
use crate::mesh::{Bounds, Mesh};
use crate::optimize::{self as opt, Layers, Limits, check, fixes, orient, pipeline, split};
use crate::render::PartStyle;
use crate::slicer::{Kind, kind_color};
use crate::ui;
use cgeocad_plugin_api::quantity;
use eframe::egui::{self, RichText, Vec2};
use glam::{Mat3, Mat4, Vec3};
use serde_json::{Map, Value as Json, json};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod check_layers;
pub mod fix_info;
mod helpers;
mod orient_fixes;
mod plate_card;
mod printer_json;
mod view;

pub(crate) use helpers::*;

/// The pipeline starts when its inputs do not change for this time.
pub(crate) const SETTLE: Duration = Duration::from_millis(300);
/// The renderer revision of the plate view starts here, so that it does not
/// agree with a revision of the model assembly.
pub(crate) const PLATE_REV: u64 = 1 << 62;
/// The color of the faces of a check problem.
pub(crate) const WARN: [f32; 3] = [0.86, 0.18, 0.78];
/// The Check card shows at most this many problems.
pub(crate) const MAX_ISSUES: usize = 80;
/// The opacity of the last figures of the plate while new figures come.
pub(crate) const STALE_OPACITY: f32 = 0.45;

/// What the 3D view of the Optimize tab shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PlateView {
    /// The parts on the bed.
    #[default]
    Plate,
    /// The slice preview of the plate.
    Layers,
}

/// The inputs of one pipeline run, taken on the UI thread. `job` makes the
/// `pipeline::Job` in the background thread.
#[derive(Clone)]
pub(crate) struct Inputs {
    pub(crate) assembly: Arc<Assembly>,
    pub(crate) assembly_rev: u64,
    pub(crate) mesh: Arc<Mesh>,
    pub(crate) multicolor: bool,
    pub(crate) model_name: String,
    pub(crate) state: pipeline::State,
    pub(crate) layers: Layers,
    pub(crate) limits: Limits,
}

impl Inputs {
    /// A key that changes when an input of the pipeline changes.
    pub fn key(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.assembly_rev.hash(&mut h);
        self.multicolor.hash(&mut h);
        self.model_name.hash(&mut h);
        format!("{:?} {:?} {:?}", self.state, self.layers, self.limits).hash(&mut h);
        h.finish()
    }

    /// The job: one input for each printable part of the assembly. The
    /// reference (`%`) parts and the parts with Printable off are not
    /// printed.
    pub fn job(&self) -> pipeline::Job {
        let a = &self.assembly;
        let parts = (a.parts.iter())
            .filter(|p| !p.reference && self.state.printed(&p.name))
            .map(|p| pipeline::Input {
                name: p.name.clone(),
                mesh: Arc::new(opt::sub_mesh(&a.mesh, p.tris.clone())),
            })
            .collect();
        pipeline::Job {
            parts,
            whole_volume: self.mesh.volume().abs(),
            multicolor: self.multicolor,
            model_name: self.model_name.clone(),
            state: self.state.clone(),
            layers: self.layers,
            limits: self.limits,
        }
    }
}

/// Where an export gets the plate from.
pub(crate) enum PlateSource {
    /// The outcome of the window is current.
    Ready(Arc<pipeline::Outcome>),
    /// The export thread runs the pipeline first.
    Run(
        Box<Inputs>,
        crate::openscad::Config,
        Arc<Mutex<pipeline::Cache>>,
    ),
}

impl PlateSource {
    /// The outcome. Runs the pipeline when it is not ready (slow).
    pub fn outcome(self) -> Result<Arc<pipeline::Outcome>, String> {
        match self {
            PlateSource::Ready(o) => Ok(o),
            PlateSource::Run(inputs, cfg, cache) => {
                let cancel = Arc::new(AtomicBool::new(false));
                pipeline::run(&cfg, &inputs.job(), &cache, &cancel)
                    .map(Arc::new)
                    .map_err(|e| format!("{e:#}"))
            }
        }
    }
}

/// A pipeline run in the background.
pub(crate) struct Run {
    pub(crate) rx: Receiver<(u64, Result<pipeline::Outcome, String>, Duration)>,
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) key: u64,
    pub(crate) started: Instant,
}

/// What made a part of the plate assembly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Owner {
    /// The index in `Outcome::instances`.
    pub instance: usize,
    /// `Some(j)`: the faces of issue `j` of the print part, in the warning
    /// color.
    pub issue: Option<usize>,
}

/// The display of the plate.
pub(crate) struct PlateMesh {
    /// Outcome revision, all issues shown, marked issue.
    pub(crate) key: (u64, bool, Option<(usize, usize)>),
    pub(crate) assembly: Arc<Assembly>,
    pub(crate) owners: Vec<Owner>,
}

/// The values and the work of the Optimize tab.
pub(crate) struct Opt {
    pub state: pipeline::State,
    /// The printer preset that the user selected for `state.area`.
    pub area_preset: String,
    pub limits: Limits,
    pub cache: Arc<Mutex<pipeline::Cache>>,
    pub(crate) run: Option<Run>,
    pub outcome: Option<Arc<pipeline::Outcome>>,
    /// The input key of `outcome` (or of `error`).
    pub(crate) outcome_key: Option<u64>,
    /// Goes up with each new outcome.
    pub outcome_rev: u64,
    pub error: Option<String>,
    pub time: Option<Duration>,
    /// The wanted input key and when it changed.
    pub(crate) want: Option<(u64, Instant)>,
    /// The selected print part, by name.
    pub selected: Option<String>,
    /// The marked check problem: print part and issue.
    pub issue: Option<(usize, usize)>,
    pub view: PlateView,
    pub(crate) plate: Option<PlateMesh>,
    pub(crate) plate_rev: u64,
    /// Split values that the user changed and did not apply yet, by part
    /// name.
    pub(crate) drafts: HashMap<String, split::Split>,
    /// The part whose split editor is open, by part name. For a split part:
    /// the name of the whole part.
    pub(crate) split_open: Option<String>,
    /// The state as it was stored last.
    pub(crate) saved: Option<Json>,
    /// The print area that the camera fits now.
    pub(crate) fit_area: Option<opt::Area>,
}

impl Opt {
    pub fn new(area: opt::Area, preset: &str) -> Opt {
        let state = pipeline::State::new(area);
        Opt {
            saved: Some(state.to_json()),
            state,
            area_preset: preset.to_string(),
            limits: Limits::default(),
            cache: Arc::new(Mutex::new(pipeline::Cache::default())),
            run: None,
            outcome: None,
            outcome_key: None,
            outcome_rev: 0,
            error: None,
            time: None,
            want: None,
            selected: None,
            issue: None,
            view: PlateView::Plate,
            plate: None,
            plate_rev: 0,
            drafts: HashMap::new(),
            split_open: None,
            fit_area: None,
        }
    }

    /// A new model: the state of `area`, an empty cache and no outcome.
    /// The caller then restores the stored values.
    pub fn new_model(&mut self, area: opt::Area, preset: &str) {
        self.cancel();
        let view = self.view;
        *self = Opt::new(area, preset);
        self.view = view;
    }

    /// The state that was just read from `models.json`: it is not a change.
    pub fn restored(&mut self) {
        self.saved = Some(self.state.to_json());
    }

    pub fn cancel(&mut self) {
        if let Some(r) = self.run.take() {
            r.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// True while a pipeline run works.
    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    /// The seconds of the running pipeline.
    pub fn run_seconds(&self) -> Option<f32> {
        self.run.as_ref().map(|r| r.started.elapsed().as_secs_f32())
    }

    pub(crate) fn part_mut(&mut self, name: &str) -> &mut pipeline::PartState {
        self.state.parts.entry(name.to_string()).or_default()
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/optimize_tab.rs"]
mod tests;
