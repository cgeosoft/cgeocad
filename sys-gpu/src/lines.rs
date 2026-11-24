//! Lines as thin quads. The vertex shader makes each segment a quad with a
//! width in pixels, so the width is the same on all systems.

use crate::context::Gpu;
use glam::Vec3;

/// A straight line from `a` to `b`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub a: Vec3,
    pub b: Vec3,
    /// sRGB and alpha, 0 to 1.
    pub color: [f32; 4],
    /// The width in pixels (before `Frame::line_scale`).
    pub width: f32,
}

impl Segment {
    pub fn new(a: Vec3, b: Vec3, color: [f32; 3], width: f32) -> Segment {
        Segment {
            a,
            b,
            color: [color[0], color[1], color[2], 1.0],
            width,
        }
    }
}

/// One segment in a storage buffer: `a.w` is the width in pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct SegRaw {
    a: [f32; 4],
    b: [f32; 4],
    color: [f32; 4],
}

impl SegRaw {
    pub fn new(s: &Segment) -> SegRaw {
        SegRaw {
            a: s.a.extend(s.width).to_array(),
            b: s.b.extend(0.0).to_array(),
            color: s.color,
        }
    }
}

/// The vertices of one segment quad: two triangles.
pub(crate) const SEG_VERTICES: u32 = 6;

/// A storage buffer of segments with its bind group. It grows when the
/// data does not fit.
pub(crate) struct SegBuffer {
    buf: wgpu::Buffer,
    pub bind: wgpu::BindGroup,
    cap: u64,
    pub len: u32,
}

impl SegBuffer {
    pub fn new(gpu: &Gpu, layout: &wgpu::BindGroupLayout, data: &[SegRaw]) -> SegBuffer {
        let cap = (data.len().max(16) * std::mem::size_of::<SegRaw>()) as u64;
        let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("segments"),
            size: cap,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = bind(gpu, layout, &buf);
        let mut s = SegBuffer {
            buf,
            bind,
            cap,
            len: 0,
        };
        s.write(gpu, layout, data);
        s
    }

    pub fn write(&mut self, gpu: &Gpu, layout: &wgpu::BindGroupLayout, data: &[SegRaw]) {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        if bytes.len() as u64 > self.cap {
            let cap = (bytes.len() as u64).next_power_of_two();
            self.buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("segments"),
                size: cap,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.bind = bind(gpu, layout, &self.buf);
            self.cap = cap;
        }
        if !bytes.is_empty() {
            gpu.queue.write_buffer(&self.buf, 0, bytes);
        }
        self.len = data.len() as u32;
    }
}

fn bind(gpu: &Gpu, layout: &wgpu::BindGroupLayout, buf: &wgpu::Buffer) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("segments"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buf.as_entire_binding(),
        }],
    })
}
