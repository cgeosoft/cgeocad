//! The photo path tracer as a compute shader (`shaders/trace.wgsl`). The
//! BVH stays on the CPU: the caller gives the flat triangle and node arrays
//! (`TraceTri`, `TraceNode`), as `src/pathtrace.rs` builds them. Each call
//! of `PathTracer::step` adds some samples, so that a caller can keep each
//! submit short (GPU watchdog).

use crate::context::Gpu;
use glam::{Vec2, Vec3, Vec4};
use wgpu::util::DeviceExt;

/// One triangle of the tracer: a corner, two edges, the face normal `g`,
/// the shading normals at the corners and the index in the mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceTri {
    pub v0: Vec3,
    pub e1: Vec3,
    pub e2: Vec3,
    pub g: Vec3,
    pub n: [Vec3; 3],
    pub id: u32,
}

/// One BVH node. A leaf has `count` triangles from `start`. An inner node
/// has `count` 0 and its children at `start` and `start + 1`. Node 0 is the
/// root.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceNode {
    pub min: Vec3,
    pub max: Vec3,
    pub start: u32,
    pub count: u32,
}

/// The geometry and the parts of a photo.
#[derive(Clone, Copy, Debug)]
pub struct TraceScene<'a> {
    pub tris: &'a [TraceTri],
    pub nodes: &'a [TraceNode],
    /// (end, linear color) ranges of `TraceTri::id`: the part colors. An id
    /// after the last range has the color of the look.
    pub paint: &'a [(u32, Vec3)],
    /// (end, offset) ranges of `TraceTri::id`: the section planes apply to
    /// `p - offset` (the explode of each part).
    pub clip: &'a [(u32, Vec3)],
    /// The section planes (at most `MAX_PLANES`).
    pub planes: &'a [Vec4],
}

/// The studio: sky, floor and key light. `TraceSky::studio` gives the
/// values of 0.8.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceSky {
    pub horizon: Vec3,
    pub zenith: Vec3,
    /// The strength of the soft box overhead.
    pub top: f32,
    pub floor_albedo: Vec3,
    pub floor_z: f32,
    /// The center and the radius of the model: the floor fades far away.
    pub center: Vec3,
    pub radius: f32,
    pub key_dir: Vec3,
    pub key_cos: f32,
    pub key_radiance: f32,
}

impl TraceSky {
    /// The dark or the light studio of 0.8, for a model with these bounds.
    pub fn studio(dark: bool, min: Vec3, max: Vec3) -> TraceSky {
        let key_cos = 8f32.to_radians().cos();
        let solid_angle = 2.0 * std::f32::consts::PI * (1.0 - key_cos);
        let (horizon, zenith, top, floor, irradiance) = if dark {
            (
                Vec3::splat(0.012),
                Vec3::new(0.03, 0.032, 0.038),
                0.35,
                Vec3::splat(0.05),
                2.6,
            )
        } else {
            (
                Vec3::splat(0.75),
                Vec3::new(0.95, 0.96, 0.98),
                0.6,
                Vec3::splat(0.7),
                1.6,
            )
        };
        TraceSky {
            horizon,
            zenith,
            top,
            floor_albedo: floor,
            floor_z: min.z - 1e-3,
            center: (min + max) * 0.5,
            radius: ((max - min).length() * 0.5).max(1.0),
            key_dir: Vec3::new(0.45, -0.55, 0.85).normalize(),
            key_cos,
            key_radiance: irradiance / solid_angle,
        }
    }
}

/// Camera, size and look of a photo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceView {
    pub eye: Vec3,
    pub target: Vec3,
    /// The vertical field of view in radians.
    pub fov: f32,
    pub width: u32,
    pub height: u32,
    /// The linear albedo of the model.
    pub color: Vec3,
    /// 0 is a mirror, 1 is matte.
    pub roughness: f32,
    /// The height of the printed layer lines, 0 for none.
    pub layer_lines: f32,
    pub exposure: f32,
    pub sky: TraceSky,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    size: [u32; 2],
    pass_index: u32,
    npaint: u32,
    eye: [f32; 4],
    fwd: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    cam: [f32; 4],
    color: [f32; 4],
    horizon: [f32; 4],
    zenith: [f32; 4],
    floor_albedo: [f32; 4],
    center: [f32; 4],
    key: [f32; 4],
    misc: [f32; 4],
    nclip: u32,
    nplanes: u32,
    /// The first row and the end row of the band.
    pad: [u32; 2],
    planes: [[f32; 4]; 3],
}

fn sign(v: f32) -> f32 {
    if v >= 0.0 { 1.0 } else { -1.0 }
}

/// A unit vector in two signed 16 bit values (octahedral map), as 0.8.
fn oct(n: Vec3) -> u32 {
    let s = n.x.abs() + n.y.abs() + n.z.abs();
    if s.is_nan() || s <= 0.0 {
        return 0;
    }
    let n = n / s;
    let e = if n.z < 0.0 {
        (Vec2::ONE - Vec2::new(n.y.abs(), n.x.abs())) * Vec2::new(sign(n.x), sign(n.y))
    } else {
        Vec2::new(n.x, n.y)
    };
    let q = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16 as u32;
    q(e.x) | (q(e.y) << 16)
}

fn pack(scene: &TraceScene) -> (Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>) {
    let b = f32::to_bits;
    let mut tris = Vec::with_capacity(scene.tris.len() * 16);
    for t in scene.tris {
        tris.extend_from_slice(&[
            b(t.v0.x),
            b(t.v0.y),
            b(t.v0.z),
            t.id,
            b(t.e1.x),
            b(t.e1.y),
            b(t.e1.z),
            b(t.g.x),
            b(t.e2.x),
            b(t.e2.y),
            b(t.e2.z),
            b(t.g.y),
            oct(t.n[0]),
            oct(t.n[1]),
            oct(t.n[2]),
            b(t.g.z),
        ]);
    }
    let mut nodes = Vec::with_capacity(scene.nodes.len() * 8);
    for n in scene.nodes {
        nodes.extend_from_slice(&[
            b(n.min.x),
            b(n.min.y),
            b(n.min.z),
            n.start,
            b(n.max.x),
            b(n.max.y),
            b(n.max.z),
            n.count,
        ]);
    }
    let ranges = |r: &[(u32, Vec3)]| -> Vec<u32> {
        r.iter()
            .flat_map(|(e, v)| [*e, b(v.x), b(v.y), b(v.z)])
            .collect()
    };
    (tris, nodes, ranges(scene.paint), ranges(scene.clip))
}

fn storage(gpu: &Gpu, label: &str, data: &[u32]) -> wgpu::Buffer {
    // A binding must not be empty.
    let pad = [0u32; 4];
    let data = if data.is_empty() { &pad[..] } else { data };
    gpu.device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(data),
            usage: wgpu::BufferUsages::STORAGE,
        })
}

/// A progressive photo render on the GPU.
pub struct PathTracer {
    view: TraceView,
    params: Params,
    params_buf: wgpu::Buffer,
    inputs: [wgpu::Buffer; 4],
    accum: wgpu::Buffer,
    image: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    bind: wgpu::BindGroup,
    trace: wgpu::ComputePipeline,
    tone: wgpu::ComputePipeline,
    passes: u32,
    /// Rows of one submit, 0 for all.
    band: u32,
}

fn entry(binding: u32, ty: wgpu::BufferBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

impl PathTracer {
    /// Uploads the scene. The view sets the camera, the size and the look.
    pub fn new(gpu: &Gpu, scene: &TraceScene, view: TraceView) -> PathTracer {
        let (tris, nodes, paint, clip) = pack(scene);
        let inputs = [
            storage(gpu, "trace tris", &tris),
            storage(gpu, "trace nodes", &nodes),
            storage(gpu, "trace paint", &paint),
            storage(gpu, "trace clip", &clip),
        ];
        let read = wgpu::BufferBindingType::Storage { read_only: true };
        let write = wgpu::BufferBindingType::Storage { read_only: false };
        let layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("trace"),
                entries: &[
                    entry(0, wgpu::BufferBindingType::Uniform),
                    entry(1, read),
                    entry(2, read),
                    entry(3, read),
                    entry(4, read),
                    entry(5, write),
                    entry(6, write),
                ],
            });
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("trace"),
                source: wgpu::ShaderSource::Wgsl(include_str!("shaders/trace.wgsl").into()),
            });
        let pl = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("trace"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
        let pipe = |entry: &str| {
            gpu.device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(entry),
                    layout: Some(&pl),
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                })
        };
        let params_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("trace params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut planes = [[0.0; 4]; 3];
        for (k, p) in scene.planes.iter().take(crate::MAX_PLANES).enumerate() {
            planes[k] = p.to_array();
        }
        let params = Params {
            npaint: scene.paint.len() as u32,
            nclip: scene.clip.len() as u32,
            nplanes: scene.planes.len().min(crate::MAX_PLANES) as u32,
            planes,
            ..bytemuck::Zeroable::zeroed()
        };
        let (accum, image) = images(gpu, view.width, view.height);
        let bind = bind(gpu, &layout, &params_buf, &inputs, &accum, &image);
        let mut t = PathTracer {
            view,
            params,
            params_buf,
            inputs,
            accum,
            image,
            bind,
            layout,
            trace: pipe("trace_pass"),
            tone: pipe("tone_map"),
            passes: 0,
            band: 0,
        };
        t.set_view(gpu, view);
        t
    }

    /// Sets a new camera, size or look. The samples start again.
    pub fn set_view(&mut self, gpu: &Gpu, view: TraceView) {
        let (w, h) = (view.width.max(1), view.height.max(1));
        if (w, h) != (self.view.width.max(1), self.view.height.max(1)) {
            (self.accum, self.image) = images(gpu, w, h);
            self.bind = bind(
                gpu,
                &self.layout,
                &self.params_buf,
                &self.inputs,
                &self.accum,
                &self.image,
            );
        } else {
            gpu.queue
                .write_buffer(&self.accum, 0, &vec![0u8; (w * h * 16) as usize]);
        }
        self.view = view;
        self.passes = 0;
        let fwd = (view.target - view.eye).normalize();
        let right = fwd.cross(Vec3::Z).normalize_or(Vec3::X);
        let up = right.cross(fwd);
        let s = view.sky;
        let p = &mut self.params;
        p.size = [w, h];
        p.eye = view.eye.extend(0.0).to_array();
        p.fwd = fwd.extend(0.0).to_array();
        p.right = right.extend(0.0).to_array();
        p.up = up.extend(0.0).to_array();
        p.cam = [
            (view.fov * 0.5).tan(),
            w as f32 / h as f32,
            view.roughness,
            view.layer_lines,
        ];
        p.color = view.color.extend(s.floor_z).to_array();
        p.horizon = s.horizon.extend(0.0).to_array();
        p.zenith = s.zenith.extend(s.top).to_array();
        p.floor_albedo = s.floor_albedo.extend(s.radius).to_array();
        p.center = s.center.extend(0.0).to_array();
        p.key = s.key_dir.extend(s.key_cos).to_array();
        p.misc = [s.key_radiance, 0.0, 0.0, 0.0];
    }

    /// The samples of each pixel so far.
    pub fn samples(&self) -> u32 {
        self.passes
    }

    /// Sets the rows of one submit. A slow GPU or a large scene can use
    /// fewer rows, so that no submit takes long enough for the watchdog of
    /// the system. 0 (the default) is all rows.
    pub fn set_band(&mut self, rows: u32) {
        self.band = rows;
    }

    /// Adds `n` samples to each pixel. Each sample of each band of rows is
    /// its own submit. It does not wait for the GPU.
    pub fn step(&mut self, gpu: &Gpu, n: u32) {
        let (w, h) = (self.params.size[0], self.params.size[1]);
        let band = if self.band == 0 { h } else { self.band.min(h) };
        for _ in 0..n {
            self.params.pass_index = self.passes;
            let mut y0 = 0;
            while y0 < h {
                let rows = band.min(h - y0);
                self.params.pad = [y0, y0 + rows];
                gpu.queue
                    .write_buffer(&self.params_buf, 0, bytemuck::bytes_of(&self.params));
                let mut enc = gpu.device.create_command_encoder(&Default::default());
                {
                    let mut pass = enc.begin_compute_pass(&Default::default());
                    pass.set_pipeline(&self.trace);
                    pass.set_bind_group(0, &self.bind, &[]);
                    pass.dispatch_workgroups(w.div_ceil(8), rows.div_ceil(8), 1);
                }
                gpu.queue.submit([enc.finish()]);
                y0 += rows;
            }
            self.passes += 1;
        }
    }

    /// The image: exposure, ACES filmic fit and sRGB, as 0.8. RGBA bytes,
    /// top row first. Waits for the GPU.
    pub fn read_rgba(&mut self, gpu: &Gpu) -> Vec<u8> {
        let (w, h) = (self.params.size[0], self.params.size[1]);
        self.params.misc[1] = self.view.exposure / self.passes.max(1) as f32;
        gpu.queue
            .write_buffer(&self.params_buf, 0, bytemuck::bytes_of(&self.params));
        let size = (w * h * 4) as u64;
        let read = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("trace read"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.tone);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        }
        enc.copy_buffer_to_buffer(&self.image, 0, &read, 0, size);
        gpu.queue.submit([enc.finish()]);
        let slice = read.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        gpu.wait();
        let out = slice
            .get_mapped_range()
            .map(|d| d.to_vec())
            .unwrap_or_default();
        read.unmap();
        out
    }
}

fn images(gpu: &Gpu, w: u32, h: u32) -> (wgpu::Buffer, wgpu::Buffer) {
    let (w, h) = (w.max(1) as u64, h.max(1) as u64);
    let buf = |label, size, usage| {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::STORAGE | usage,
            mapped_at_creation: false,
        })
    };
    (
        buf("trace accum", w * h * 16, wgpu::BufferUsages::COPY_DST),
        buf("trace image", w * h * 4, wgpu::BufferUsages::COPY_SRC),
    )
}

fn bind(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    params: &wgpu::Buffer,
    inputs: &[wgpu::Buffer; 4],
    accum: &wgpu::Buffer,
    image: &wgpu::Buffer,
) -> wgpu::BindGroup {
    let all = [
        params, &inputs[0], &inputs[1], &inputs[2], &inputs[3], accum, image,
    ];
    let entries: Vec<wgpu::BindGroupEntry> = (all.iter().enumerate())
        .map(|(k, b)| wgpu::BindGroupEntry {
            binding: k as u32,
            resource: b.as_entire_binding(),
        })
        .collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("trace"),
        layout,
        entries: &entries,
    })
}
