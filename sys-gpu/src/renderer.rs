//! The renderer: the mesh library, the instances, the overlay and the
//! frame description. `encode.rs` records the passes.

use crate::camera::{OrbitCamera, Ray};
use crate::context::Gpu;
use crate::draw::{DrawSlots, Globals};
use crate::instance::{Instance, InstanceRaw};
use crate::lines::{SegBuffer, Segment};
use crate::mesh::{GpuMesh, MeshData, MeshId};
use crate::overlay::{self, Overlay};
use crate::pick::{self, Hit};
use crate::pipelines::{self, Layouts, Pipelines};
use crate::shadow::ShadowMap;
use crate::target::Target;
use glam::{Mat4, Vec2, Vec3, Vec4};
use wgpu::util::DeviceExt;

/// What the view shows behind the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Background {
    /// Alpha 0, for thumbnails.
    Transparent,
    /// From the top color to the bottom color, sRGB 0 to 1.
    Gradient([f32; 3], [f32; 3]),
    /// One color, sRGB and alpha 0 to 1.
    Solid([f32; 4]),
}

impl Background {
    /// The gradient of the 3D view in `theme`.
    pub fn view(theme: crate::Theme) -> Background {
        let [top, bottom] = theme.view_gradient();
        Background::Gradient(top, bottom)
    }
}

/// The section cut of one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    /// The planes in world space (see `Instance::clip_shift`). A point p
    /// stays when `plane.truncate().dot(p) + plane.w >= 0.0` for all planes.
    /// The renderer uses the first `MAX_PLANES`.
    pub planes: Vec<Vec4>,
    /// Rectangles that show where the planes are, as 4 corners in world
    /// space.
    pub outlines: Vec<[Vec3; 4]>,
}

/// The shadow of the sun on the parts and on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowOptions {
    /// The height of the ground that gets the shadow.
    pub ground_z: f32,
    /// How dark the shadow on the ground is, 0 to 1.
    pub strength: f32,
}

impl Default for ShadowOptions {
    fn default() -> ShadowOptions {
        ShadowOptions {
            ground_z: 0.0,
            strength: 0.35,
        }
    }
}

/// What to draw in one frame.
#[derive(Clone, Debug)]
pub struct Frame {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub background: Background,
    pub show_mesh: bool,
    /// The transparency of all instances (the ghost of the slice view). It
    /// multiplies the alpha of each instance.
    pub mesh_alpha: f32,
    pub wireframe: bool,
    /// Lines with a width in pixels: grid, bounds box, axes.
    pub lines: Vec<Segment>,
    pub section: Section,
    /// Cut faces in the section. Off shows the inside in a dark color.
    pub caps: bool,
    /// The overlay steps to show: 0 to this step. `None` shows no step.
    pub overlay_step: Option<usize>,
    pub shadow: Option<ShadowOptions>,
    /// Pixels for each line width unit (the pixels per point of egui).
    pub line_scale: f32,
}

impl Default for Frame {
    fn default() -> Frame {
        Frame {
            view_proj: Mat4::IDENTITY,
            eye: Vec3::Z,
            background: Background::view(crate::Theme::Dark),
            show_mesh: true,
            mesh_alpha: 1.0,
            wireframe: false,
            lines: Vec::new(),
            section: Section::default(),
            caps: true,
            overlay_step: None,
            shadow: None,
            line_scale: 1.0,
        }
    }
}

impl Frame {
    /// A frame for the camera and the aspect (width / height) of the target.
    pub fn new(cam: &OrbitCamera, aspect: f32) -> Frame {
        Frame {
            view_proj: cam.matrix(aspect),
            eye: cam.eye(),
            ..Frame::default()
        }
    }
}

/// A label of the overlay on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelSpot {
    pub text: String,
    /// Pixels from the top left of the target.
    pub pos: Vec2,
    /// 0 at the near plane, 1 at the far plane.
    pub depth: f32,
}

/// What a frame gives back.
#[derive(Clone, Debug, Default)]
pub struct FrameInfo {
    /// The labels in front of the eye. The caller draws the text.
    pub labels: Vec<LabelSpot>,
    /// The draw calls of the frame.
    pub draws: u32,
}

/// The overlay on the GPU.
pub(crate) struct OverlayGpu {
    pub vertices: Option<wgpu::Buffer>,
    pub indices: Option<wgpu::Buffer>,
    pub step_ends: Vec<u32>,
    pub faces: std::ops::Range<u32>,
    pub clear_faces: std::ops::Range<u32>,
    pub segs: SegBuffer,
    pub labels: Vec<(String, Vec3)>,
}

/// A vertex buffer that grows.
pub(crate) struct Growing {
    pub buf: wgpu::Buffer,
    cap: u64,
    usage: wgpu::BufferUsages,
    label: &'static str,
}

impl Growing {
    pub fn new(gpu: &Gpu, label: &'static str, usage: wgpu::BufferUsages, cap: u64) -> Growing {
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        Growing {
            buf: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: cap,
                usage,
                mapped_at_creation: false,
            }),
            cap,
            usage,
            label,
        }
    }

    /// Writes `data` at byte `at`. Returns true when the buffer is new:
    /// the old data is lost then.
    pub fn write(&mut self, gpu: &Gpu, at: u64, data: &[u8]) -> bool {
        let need = at + data.len() as u64;
        let grown = need > self.cap;
        if grown {
            *self = Growing::new(gpu, self.label, self.usage, need.next_power_of_two());
        }
        if !data.is_empty() {
            gpu.queue.write_buffer(&self.buf, at, data);
        }
        grown
    }
}

/// The opaque instances in the instance buffer, by mesh.
pub(crate) struct Layout {
    /// For the key of the layout: the mesh alpha.
    pub alpha: f32,
    /// (mesh, first slot, end slot) of each run of opaque instances.
    pub runs: Vec<(MeshId, u32, u32)>,
    /// The instance index of each opaque slot.
    pub slots: Vec<u32>,
    /// The world bounds of each opaque slot.
    pub bounds: Vec<(Vec3, Vec3)>,
}

pub struct Renderer {
    pub(crate) layouts: Layouts,
    pub(crate) pipes: Vec<Pipelines>,
    pub(crate) shadow_pipe: wgpu::RenderPipeline,
    pub(crate) globals: wgpu::Buffer,
    pub(crate) globals_bind: wgpu::BindGroup,
    /// The globals with the 1 x 1 shadow map, for the shadow pass and for
    /// frames without a shadow.
    pub(crate) globals_plain: wgpu::BindGroup,
    pub(crate) slots: DrawSlots,
    pub(crate) meshes: Vec<Option<GpuMesh>>,
    pub(crate) instances: Vec<Instance>,
    pub(crate) layout: Option<Layout>,
    pub(crate) inst_buf: Growing,
    pub(crate) frame_segs: SegBuffer,
    pub(crate) overlay: Option<OverlayGpu>,
    pub(crate) caps_buf: Growing,
    pub(crate) ground_buf: wgpu::Buffer,
    pub(crate) shadow: ShadowMap,
}

impl Renderer {
    pub fn new(gpu: &Gpu) -> Renderer {
        let layouts = Layouts::new(gpu);
        let shadow = ShadowMap::new(gpu);
        let globals = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = |view: &wgpu::TextureView| {
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("globals"),
                layout: &layouts.globals,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: globals.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&shadow.sampler),
                    },
                ],
            })
        };
        let globals_bind = bind(&shadow.view);
        let globals_plain = bind(&shadow.dummy);
        let ground_buf = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ground"),
                contents: &[0u8; 72],
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
        Renderer {
            shadow_pipe: pipelines::shadow_pipeline(gpu, &layouts),
            pipes: Vec::new(),
            slots: DrawSlots::new(gpu, &layouts.draw, 64),
            frame_segs: SegBuffer::new(gpu, &layouts.segs, &[]),
            inst_buf: Growing::new(gpu, "instances", wgpu::BufferUsages::VERTEX, 1 << 16),
            caps_buf: Growing::new(gpu, "caps", wgpu::BufferUsages::VERTEX, 1 << 12),
            ground_buf,
            globals,
            globals_bind,
            globals_plain,
            meshes: Vec::new(),
            instances: Vec::new(),
            layout: None,
            overlay: None,
            shadow,
            layouts,
        }
    }

    /// Adds a mesh to the library.
    pub fn add_mesh(&mut self, gpu: &Gpu, mesh: &MeshData) -> MeshId {
        let m = GpuMesh::new(gpu, &self.layouts.segs, mesh);
        let free = self.meshes.iter().position(Option::is_none);
        let i = match free {
            Some(i) => {
                self.meshes[i] = Some(m);
                i
            }
            None => {
                self.meshes.push(Some(m));
                self.meshes.len() - 1
            }
        };
        MeshId(i as u32)
    }

    /// Removes a mesh. Instances of it do not draw.
    pub fn remove_mesh(&mut self, id: MeshId) {
        if let Some(m) = self.meshes.get_mut(id.0 as usize) {
            *m = None;
        }
        self.layout = None;
    }

    /// The bounds of a mesh in its own space.
    pub fn mesh_bounds(&self, id: MeshId) -> Option<(Vec3, Vec3)> {
        self.mesh(id).map(|m| (m.min, m.max))
    }

    pub(crate) fn mesh(&self, id: MeshId) -> Option<&GpuMesh> {
        self.meshes.get(id.0 as usize).and_then(Option::as_ref)
    }

    /// Sets all instances of the next frames.
    pub fn set_instances(&mut self, instances: &[Instance]) {
        self.instances.clear();
        self.instances.extend_from_slice(instances);
        self.layout = None;
    }

    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// The world bounds of the visible instances.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut out: Option<(Vec3, Vec3)> = None;
        for i in self.instances.iter().filter(|i| i.visible()) {
            let Some(m) = self.mesh(i.mesh) else { continue };
            let (lo, hi) = crate::caps::world_bounds(i.transform, m.min, m.max);
            out = Some(out.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
        }
        out
    }

    /// Sets the overlay, or removes it.
    pub fn set_overlay(&mut self, gpu: &Gpu, o: Option<&Overlay>) {
        let Some(o) = o else {
            self.overlay = None;
            return;
        };
        let b = overlay::build(o);
        let vertices = (!b.vertices.is_empty()).then(|| {
            gpu.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("overlay vertices"),
                    contents: bytemuck::cast_slice(&b.vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });
        let indices = (!b.indices.is_empty()).then(|| {
            gpu.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("overlay indices"),
                    contents: bytemuck::cast_slice(&b.indices),
                    usage: wgpu::BufferUsages::INDEX,
                })
        });
        self.overlay = Some(OverlayGpu {
            vertices,
            indices,
            step_ends: b.step_ends,
            faces: b.faces,
            clear_faces: b.clear_faces,
            segs: SegBuffer::new(gpu, &self.layouts.segs, &b.segs),
            labels: b.labels,
        });
    }

    /// The nearest visible instance on the ray. `planes` are the section
    /// planes of the frame: hits on the removed side do not count.
    pub fn pick(&self, ray: Ray, planes: &[Vec4]) -> Option<Hit> {
        let planes = &planes[..planes.len().min(crate::MAX_PLANES)];
        pick::pick(ray, &self.instances, |i| self.mesh(i.mesh), planes)
    }

    /// Draws `frame` into `target` and submits the work.
    pub fn render(&mut self, gpu: &Gpu, target: &Target, frame: &Frame) -> FrameInfo {
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        let info = self.encode(gpu, &mut enc, target, frame);
        gpu.queue.submit([enc.finish()]);
        info
    }

    /// Draws `frame` into a new target of `width` x `height` with `samples`
    /// and gives the RGBA pixels, top row first.
    pub fn snapshot(
        &mut self,
        gpu: &Gpu,
        frame: &Frame,
        width: u32,
        height: u32,
        samples: u32,
    ) -> Vec<u8> {
        let target = Target::new(gpu, width, height, samples);
        self.render(gpu, &target, frame);
        target.read_rgba(gpu)
    }

    /// The pipelines for a sample count. Makes them the first time.
    pub(crate) fn pipes_for(&mut self, gpu: &Gpu, samples: u32) -> usize {
        if let Some(i) = self.pipes.iter().position(|p| p.samples == samples) {
            return i;
        }
        self.pipes.push(Pipelines::new(gpu, &self.layouts, samples));
        self.pipes.len() - 1
    }

    /// Puts the opaque instances in the instance buffer, by mesh, when they
    /// or the mesh alpha changed.
    pub(crate) fn lay_out(&mut self, gpu: &Gpu, mesh_alpha: f32) {
        if self.layout.as_ref().is_some_and(|l| l.alpha == mesh_alpha) {
            return;
        }
        let mut order: Vec<u32> = (0..self.instances.len() as u32)
            .filter(|&i| {
                let inst = &self.instances[i as usize];
                inst.visible() && inst.alpha_in(mesh_alpha) >= 1.0 && self.mesh(inst.mesh).is_some()
            })
            .collect();
        order.sort_by_key(|&i| self.instances[i as usize].mesh);
        let raw: Vec<InstanceRaw> = order
            .iter()
            .map(|&i| InstanceRaw::of(&self.instances[i as usize], 1.0))
            .collect();
        let mut runs: Vec<(MeshId, u32, u32)> = Vec::new();
        for (slot, &i) in order.iter().enumerate() {
            let m = self.instances[i as usize].mesh;
            match runs.last_mut() {
                Some((last, _, end)) if *last == m => *end = slot as u32 + 1,
                _ => runs.push((m, slot as u32, slot as u32 + 1)),
            }
        }
        let bounds = order
            .iter()
            .map(|&i| {
                let inst = &self.instances[i as usize];
                let m = self.mesh(inst.mesh).expect("checked above");
                crate::caps::world_bounds(inst.transform, m.min, m.max)
            })
            .collect();
        self.inst_buf.write(gpu, 0, bytemuck::cast_slice(&raw));
        self.layout = Some(Layout {
            alpha: mesh_alpha,
            runs,
            slots: order,
            bounds,
        });
    }
}
