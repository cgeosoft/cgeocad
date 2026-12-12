//! Progressive CPU path tracer for photo renders: plastic model on a studio
//! floor, soft key light, environment fill, optional printed layer lines.

use crate::mesh::Mesh;
use glam::{Vec3, Vec4};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

pub mod gpu;

mod bvh;
mod cpu;

use bvh::*;
use cpu::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Studio {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Linear RGB albedo of the model.
    pub color: Vec3,
    /// 0 = mirror-like, 1 = matte.
    pub roughness: f32,
    /// Bump the sides with print layer lines of this height (0 = off).
    pub layer_lines: f32,
    pub studio: Studio,
    pub exposure: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    pub target: Vec3,
    /// Vertical field of view in radians.
    pub fov: f32,
}

/// Coat roughness for a finish name.
pub fn finish_roughness(name: &str) -> f32 {
    match name {
        "matte" => 0.9,
        "gloss" => 0.15,
        _ => 0.45,
    }
}

/// The viewer's iso view, fitted to the mesh.
pub fn iso_camera(mesh: &Mesh, aspect: f32) -> Camera {
    fit_camera(mesh, -0.9, 0.55, aspect)
}

/// A view from this direction with the whole mesh in frame.
pub fn fit_camera(mesh: &Mesh, yaw: f32, pitch: f32, aspect: f32) -> Camera {
    let b = mesh.bounds().expect("empty mesh");
    let fov = 0.6f32;
    let r = (b.size().length() * 0.5).max(1.0);
    // Fit the bounding sphere in the narrower direction.
    let half = if aspect < 1.0 {
        (fov * 0.5).tan() * aspect
    } else {
        (fov * 0.5).tan()
    };
    let dist = r / half.atan().sin() * 1.05;
    let dir = Vec3::new(
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        pitch.sin(),
    );
    Camera {
        eye: b.center() + dir * dist,
        target: b.center(),
        fov,
    }
}

/// The latest image of a running render.
#[derive(Default)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    /// sRGB, 4 bytes per pixel.
    pub rgba: Vec<u8>,
    pub samples: u32,
}

/// The albedo of triangle ranges. It replaces the color of the `Look`, for
/// example to show each part in its own color.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paint {
    /// The end of each range (exclusive), ascending.
    ends: Vec<u32>,
    /// Linear RGB albedo of each range.
    colors: Vec<Vec3>,
}

impl Paint {
    /// `ranges` holds the end triangle (exclusive) and the linear color of
    /// each range, in triangle order. The first range starts at 0.
    pub fn new(ranges: impl IntoIterator<Item = (u32, Vec3)>) -> Paint {
        let (ends, colors) = ranges.into_iter().unzip();
        Paint { ends, colors }
    }

    /// The color of triangle `tri`, or `None` after the last range.
    pub fn color(&self, tri: u32) -> Option<Vec3> {
        self.colors
            .get(self.ends.partition_point(|&e| e <= tri))
            .copied()
    }
}

/// A section cut for the photo. The planes are in model space: a part can
/// have an offset (the explode), and the cut moves with the part. A point p
/// of a part with offset o stays when `n.dot(p - o) + w >= 0` for each
/// plane `(n, w)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub(super) planes: Vec<Vec4>,
    /// The end triangle (exclusive) of each part, ascending.
    ends: Vec<u32>,
    /// The offset of each part.
    offsets: Vec<Vec3>,
}

impl Clip {
    /// `parts` holds the end triangle (exclusive) and the offset of each
    /// part, in triangle order. Triangles after the last part have no
    /// offset.
    pub fn new(planes: Vec<Vec4>, parts: impl IntoIterator<Item = (u32, Vec3)>) -> Clip {
        let (ends, offsets) = parts.into_iter().unzip();
        Clip {
            planes,
            ends,
            offsets,
        }
    }

    fn offset(&self, tri: u32) -> Vec3 {
        (self.offsets.get(self.ends.partition_point(|&e| e <= tri)))
            .copied()
            .unwrap_or(Vec3::ZERO)
    }

    /// Point `p` on triangle `tri` is on the kept side of all planes.
    fn keeps(&self, p: Vec3, tri: u32) -> bool {
        let q = p - self.offset(tri);
        (self.planes.iter()).all(|c| c.truncate().dot(q) + c.w >= 0.0)
    }

    /// Where the ray `o + t d` goes into the kept space of the part of
    /// triangle `tri`: (t, normal of the cut face). The normal points out of
    /// the kept space, to the ray. `None` when the ray starts in the kept
    /// space.
    fn entry(&self, o: Vec3, d: Vec3, tri: u32) -> Option<(f32, Vec3)> {
        let q = o - self.offset(tri);
        let mut best: Option<(f32, Vec3)> = None;
        for c in &self.planes {
            let n = c.truncate();
            let nd = n.dot(d);
            if nd > 0.0 {
                let t = -(n.dot(q) + c.w) / nd;
                if best.is_none_or(|(bt, _)| t > bt) {
                    best = Some((t, -n.normalize_or_zero()));
                }
            }
        }
        best.filter(|(t, _)| *t > 0.0)
    }
}

/// What the path tracer renders: a mesh and, if set, the colors of its
/// triangles and a section cut. Without a paint, the model has the color of
/// the `Look`.
#[derive(Clone)]
pub struct Model {
    pub mesh: Arc<Mesh>,
    pub paint: Option<Arc<Paint>>,
    pub clip: Option<Arc<Clip>>,
}

impl From<Arc<Mesh>> for Model {
    fn from(mesh: Arc<Mesh>) -> Model {
        Model {
            mesh,
            paint: None,
            clip: None,
        }
    }
}

/// Where a render runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Cpu,
    Gpu,
}

pub struct Job {
    pub frame: Arc<Mutex<Frame>>,
    cancel: Arc<AtomicBool>,
    /// The GPU state of the job. `None` for a CPU job.
    gpu: Option<Arc<gpu::Shared>>,
}

impl Job {
    /// Starts rendering on the GPU of `queue`, or on all cores without a
    /// queue. A GPU job goes on with the CPU when the GPU stops.
    pub fn start_with(
        queue: Option<&gpu::Queue>,
        model: impl Into<Model>,
        cam: Camera,
        look: Look,
        width: usize,
        height: usize,
        max_samples: u32,
    ) -> Job {
        let frame = Arc::new(Mutex::new(Frame {
            width,
            height,
            ..Default::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let model = model.into();
        if let Some(q) = queue {
            let shared = gpu::submit(
                q,
                gpu::Shared::new(
                    model,
                    cam,
                    look,
                    (width, height),
                    max_samples,
                    frame.clone(),
                    cancel.clone(),
                ),
            );
            return Job {
                frame,
                cancel,
                gpu: Some(shared),
            };
        }
        let (f, c) = (frame.clone(), cancel.clone());
        std::thread::spawn(move || {
            run_cpu(&model, cam, look, (width, height), max_samples, &f, &c);
        });
        Job {
            frame,
            cancel,
            gpu: None,
        }
    }

    /// Stops the render. The frame keeps the samples that are done.
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Where the job renders now.
    pub fn backend(&self) -> Backend {
        match &self.gpu {
            Some(s) if s.on_gpu() => Backend::Gpu,
            _ => Backend::Cpu,
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Renders on all cores until `max_samples` per pixel or `cancel`. A frame
/// that has samples already (from the GPU, before a fallback) keeps them
/// until the CPU has more.
fn run_cpu(
    model: &Model,
    cam: Camera,
    look: Look,
    (width, height): (usize, usize),
    max_samples: u32,
    frame: &Mutex<Frame>,
    cancel: &AtomicBool,
) {
    let mut scene = Scene::cached(&model.mesh, look);
    scene.paint = model.paint.clone();
    scene.clip = model.clip.clone().filter(|c| !c.planes.is_empty());
    let mut accum = vec![Vec3::ZERO; width * height];
    for pass in 0..max_samples {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        scene.pass(&cam, width, height, pass, &mut accum, cancel);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        if pass < frame.lock().unwrap().samples {
            continue;
        }
        let rgba = tonemap(&accum, pass + 1, look.exposure);
        let mut fr = frame.lock().unwrap();
        fr.rgba = rgba;
        fr.samples = pass + 1;
    }
}

fn tonemap(accum: &[Vec3], spp: u32, exposure: f32) -> Vec<u8> {
    let k = exposure / spp as f32;
    let mut out = Vec::with_capacity(accum.len() * 4);
    for c in accum {
        // ACES filmic fit (Narkowicz), then sRGB.
        let x = *c * k;
        let m = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
        for ch in m.to_array() {
            let v = ch.clamp(0.0, 1.0);
            let s = if v <= 0.0031308 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            };
            out.push((s * 255.0 + 0.5) as u8);
        }
        out.push(255);
    }
    out
}

/// sRGB hex color to linear RGB.
pub fn srgb(hex: u32) -> Vec3 {
    linear([(hex >> 16) as u8, (hex >> 8) as u8, hex as u8])
}

/// sRGB color to linear RGB.
pub fn linear(c: [u8; 3]) -> Vec3 {
    let f = |c: u8| {
        let v = c as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    Vec3::new(f(c[0]), f(c[1]), f(c[2]))
}

/// Writes RGBA as PNG.
pub fn save_png(path: &std::path::Path, f: &Frame) -> anyhow::Result<()> {
    write_png(std::io::BufWriter::new(std::fs::File::create(path)?), f)
}

/// RGB PNG file data, packed small for tool results.
pub fn png_bytes(f: &Frame) -> anyhow::Result<Vec<u8>> {
    let rgb: Vec<u8> = (f.rgba.iter().enumerate())
        .filter(|(i, _)| i % 4 != 3)
        .map(|(_, b)| *b)
        .collect();
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, f.width as u32, f.height as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Best);
    enc.write_header()?.write_image_data(&rgb)?;
    Ok(out)
}

fn write_png(out: impl std::io::Write, f: &Frame) -> anyhow::Result<()> {
    let mut enc = png::Encoder::new(out, f.width as u32, f.height as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&f.rgba)?;
    Ok(())
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/pathtrace.rs"]
mod tests;
