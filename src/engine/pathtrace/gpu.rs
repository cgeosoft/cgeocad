//! GPU path tracer for the Render tab and the MCP photos: the compute
//! shader of `cgeocad-sys-gpu` (`PathTracer`). It traces the same scene,
//! material and light as the CPU tracer, on the same BVH (`Geometry`).
//!
//! Each job has a worker thread that adds samples in bands of rows, about
//! `BUDGET` of GPU time for each submit, so that the window stays smooth.
//! A watchdog thread for each job moves the job to the CPU when the GPU
//! makes no progress or fails.

use super::{Camera, Frame, Geometry, Look, Model, Studio, run_cpu, studio};
use cgeocad_sys_gpu::{
    Gpu, MAX_PLANES, PathTracer, TraceNode, TraceScene, TraceSky, TraceTri, TraceView,
};
use glam::Vec3;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// GPU time for one submit (one band of rows of one sample).
const BUDGET: Duration = Duration::from_millis(12);
/// A GPU job with no new samples for this long goes on with the CPU.
const STALL: Duration = Duration::from_secs(3);
/// Time between two images of a running render.
const READ_EVERY: Duration = Duration::from_millis(250);

// The states of a job.
const RUN: u8 = 0;
const DONE: u8 = 1;
const FAILED: u8 = 2;
const CPU: u8 = 3;

/// The state of one GPU job, shared by the `Job`, its watchdog thread and
/// its GPU thread.
pub struct Shared {
    model: Model,
    cam: Camera,
    look: Look,
    size: (usize, usize),
    samples: u32,
    frame: Arc<Mutex<Frame>>,
    cancel: Arc<AtomicBool>,
    /// `RUN`, `DONE`, `FAILED` or `CPU`. A change to `DONE` or `CPU` happens
    /// with the frame locked.
    state: AtomicU8,
    /// Counts the submits of the job.
    beat: AtomicU64,
    /// The scene, when the watchdog has built it.
    geo: OnceLock<Arc<Geometry>>,
}

impl Shared {
    pub(super) fn new(
        model: Model,
        cam: Camera,
        look: Look,
        size: (usize, usize),
        samples: u32,
        frame: Arc<Mutex<Frame>>,
        cancel: Arc<AtomicBool>,
    ) -> Shared {
        Shared {
            model,
            cam,
            look,
            size,
            samples,
            frame,
            cancel,
            state: AtomicU8::new(RUN),
            beat: AtomicU64::new(0),
            geo: OnceLock::new(),
        }
    }

    /// The GPU renders the job, or has rendered it.
    pub(super) fn on_gpu(&self) -> bool {
        matches!(self.state.load(Ordering::Relaxed), RUN | DONE)
    }

    fn running(&self) -> bool {
        !self.cancel.load(Ordering::Relaxed) && self.state.load(Ordering::Relaxed) == RUN
    }

    /// The GPU cannot render the job. The watchdog moves it to the CPU.
    fn fail(&self) {
        let _ = (self.state).compare_exchange(RUN, FAILED, Ordering::Relaxed, Ordering::Relaxed);
    }
}

/// The GPU for `Job::start_with`. A queue without a GPU starts no GPU
/// work: its jobs go to the CPU after `STALL` (for the tests).
#[derive(Clone, Default)]
pub struct Queue(Option<Arc<Gpu>>);

impl Queue {
    /// The queue of this GPU, or why it does not render photos. The
    /// `CGEOCAD_RENDER` variable (`gpu` or `cpu`) forces one tracer. On a
    /// software adapter, the CPU tracer is faster.
    pub fn new(gpu: Arc<Gpu>) -> Result<Queue, String> {
        let force = std::env::var("CGEOCAD_RENDER").unwrap_or_default();
        if force == "cpu" {
            return Err("CGEOCAD_RENDER=cpu".into());
        }
        if force != "gpu" && gpu.info.software {
            return Err(format!("software renderer ({})", gpu.info.name));
        }
        Ok(Queue(Some(gpu)))
    }
}

/// Starts a job: its watchdog and its GPU thread.
pub(super) fn submit(queue: &Queue, shared: Shared) -> Arc<Shared> {
    let s = Arc::new(shared);
    let w = s.clone();
    std::thread::spawn(move || watch(&w));
    if let Some(gpu) = queue.0.clone() {
        let g = s.clone();
        std::thread::spawn(move || {
            if let Err(e) = run_gpu(&gpu, &g) {
                eprintln!("gpu render: {e}, the CPU renders the image");
                g.fail();
            }
        });
    }
    s
}

/// Builds the scene of the job, then watches the GPU. When the GPU fails
/// or makes no progress for `STALL`, the job goes on with the CPU.
fn watch(s: &Shared) {
    let _ = s.geo.set(Geometry::cached(&s.model.mesh));
    let mut beat = s.beat.load(Ordering::Relaxed);
    let mut since = Instant::now();
    loop {
        if s.cancel.load(Ordering::Relaxed) {
            return;
        }
        match s.state.load(Ordering::Relaxed) {
            DONE | CPU => return,
            FAILED => break,
            _ => {}
        }
        let b = s.beat.load(Ordering::Relaxed);
        if b != beat {
            (beat, since) = (b, Instant::now());
        } else if since.elapsed() > STALL {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    {
        // The GPU thread writes the frame only in the `RUN` state, with the
        // frame locked. After this block it does not write it again.
        let _f = s.frame.lock().unwrap();
        if s.state.load(Ordering::Relaxed) == DONE {
            return;
        }
        s.state.store(CPU, Ordering::Relaxed);
    }
    run_cpu(
        &s.model, s.cam, s.look, s.size, s.samples, &s.frame, &s.cancel,
    );
}

/// The ranges of a paint or a clip as (end, value) pairs.
fn ranges(ends: &[u32], values: &[Vec3]) -> Vec<(u32, Vec3)> {
    ends.iter().copied().zip(values.iter().copied()).collect()
}

/// Renders the job on the GPU until it is done, cancelled or on the CPU.
fn run_gpu(gpu: &Gpu, s: &Shared) -> Result<(), String> {
    let geo = loop {
        if !s.running() {
            return Ok(());
        }
        if let Some(g) = s.geo.get() {
            break g.clone();
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let (w, h) = s.size;
    if w == 0 || h == 0 || s.samples == 0 {
        return Err("empty image".into());
    }
    let limits = gpu.device.limits();
    let biggest = (w * h * 16).max(geo.tris.len() * 64) as u64;
    if biggest
        > limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size)
    {
        return Err(format!("{w} × {h} or the mesh is too large for the GPU"));
    }
    let planes = s
        .model
        .clip
        .as_ref()
        .map_or(Vec::new(), |c| c.planes.clone());
    if planes.len() > MAX_PLANES {
        return Err(format!("{} section planes", planes.len()));
    }
    let tris: Vec<TraceTri> = (geo.tris.iter())
        .map(|t| TraceTri {
            v0: t.v0,
            e1: t.e1,
            e2: t.e2,
            g: t.g,
            n: t.n,
            id: t.id,
        })
        .collect();
    let nodes: Vec<TraceNode> = (geo.nodes.iter())
        .map(|n| TraceNode {
            min: n.min,
            max: n.max,
            start: n.start,
            count: n.count,
        })
        .collect();
    let paint = s
        .model
        .paint
        .as_ref()
        .map_or(Vec::new(), |p| ranges(&p.ends, &p.colors));
    let clip = match &s.model.clip {
        Some(c) if !planes.is_empty() => ranges(&c.ends, &c.offsets),
        _ => Vec::new(),
    };
    let scene = TraceScene {
        tris: &tris,
        nodes: &nodes,
        paint: &paint,
        clip: &clip,
        planes: &planes,
    };
    let mut tracer = PathTracer::new(gpu, &scene, view(s, &geo));
    drop((tris, nodes));
    let mut band = Band::new(h as u32);
    let mut last_read: Option<Instant> = None;
    while s.running() {
        tracer.set_band(band.rows);
        let t = Instant::now();
        tracer.step(gpu, 1);
        gpu.wait();
        band.update(t.elapsed(), h as u32);
        s.beat.fetch_add(1, Ordering::Relaxed);
        let passes = tracer.samples();
        if passes >= s.samples || last_read.is_none_or(|l| l.elapsed() >= READ_EVERY) {
            let px = tracer.read_rgba(gpu);
            last_read = Some(Instant::now());
            if !publish(s, px, passes) {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// The rows of one submit: `BUDGET` over the time of one row.
///
/// The time of one row is the smallest time so far. A slow step, for
/// example when other work uses the GPU, gives a time that is too large.
/// On some GPUs a small band takes almost as long as a large band. Then
/// a smaller band from a slow step makes the next steps slower, the band
/// gets smaller again, and the watchdog moves the job to the CPU.
struct Band {
    rows: u32,
    /// Seconds for one row. Infinite before the first step.
    per_row: f64,
}

impl Band {
    fn new(height: u32) -> Band {
        Band {
            rows: 32u32.min(height),
            per_row: f64::INFINITY,
        }
    }

    /// Takes the time of one step (one sample of all `height` rows) and
    /// sets the rows of the next step.
    fn update(&mut self, step: Duration, height: u32) {
        self.per_row = self.per_row.min(step.as_secs_f64() / height.max(1) as f64);
        let want = (BUDGET.as_secs_f64() / self.per_row.max(1e-9)) as u32;
        self.rows = want.clamp(1, height.max(1));
    }
}

/// The camera, the size, the look and the studio of a job.
fn view(s: &Shared, geo: &Geometry) -> TraceView {
    let st = studio(s.look.studio);
    let mut sky = TraceSky::studio(s.look.studio == Studio::Dark, Vec3::ZERO, Vec3::ONE);
    sky.horizon = st.horizon;
    sky.zenith = st.zenith;
    sky.top = st.top;
    sky.floor_albedo = st.floor;
    sky.floor_z = geo.floor;
    sky.center = geo.center;
    sky.radius = geo.radius;
    TraceView {
        eye: s.cam.eye,
        target: s.cam.target,
        fov: s.cam.fov,
        width: s.size.0 as u32,
        height: s.size.1 as u32,
        color: s.look.color,
        roughness: s.look.roughness,
        layer_lines: s.look.layer_lines,
        exposure: s.look.exposure,
        sky,
    }
}

/// Puts the image of `passes` samples in the frame, unless the CPU has the
/// job now. Returns false when the job ends.
fn publish(s: &Shared, rgba: Vec<u8>, passes: u32) -> bool {
    let mut f = s.frame.lock().unwrap();
    if s.state.load(Ordering::Relaxed) != RUN {
        return false;
    }
    if passes > f.samples {
        f.rgba = rgba;
        f.samples = passes;
    }
    if passes >= s.samples {
        s.state.store(DONE, Ordering::Relaxed);
        return false;
    }
    true
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/pathtrace/gpu.rs"]
mod tests;
