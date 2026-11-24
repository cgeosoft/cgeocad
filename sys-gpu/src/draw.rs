//! The uniform data of a frame (`Globals`) and of each draw (`DrawParams`).

use crate::context::Gpu;

/// The data of the whole frame. Same layout as `Globals` in `common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Globals {
    pub view_proj: [[f32; 4]; 4],
    pub light_vp: [[f32; 4]; 4],
    pub eye: [f32; 4],
    /// Width, height, line scale, 0.
    pub viewport: [f32; 4],
    pub planes: [[f32; 4]; 3],
    /// Direction to the sun, and 1 when the shadow is on.
    pub light: [f32; 4],
    /// Plane count, cut faces on, 0, 0.
    pub info: [u32; 4],
    /// Ground height, shadow strength, shadow texel size, 0.
    pub ground: [f32; 4],
}

/// What one draw needs. Same layout as `Draw` in `common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct DrawParams {
    pub color: [f32; 4],
    pub color2: [f32; 4],
    /// Bit k on: plane k cuts.
    pub mask: u32,
    pub mode: u32,
    pub tint: f32,
    pub alpha: f32,
}

impl DrawParams {
    /// All planes, tint 1, alpha 1.
    pub fn plain(planes: usize) -> DrawParams {
        DrawParams {
            mask: (1u32 << planes) - 1,
            tint: 1.0,
            alpha: 1.0,
            ..Default::default()
        }
    }
}

/// A uniform buffer with one slot for each draw of the frame. A draw binds
/// its slot with a dynamic offset.
pub(crate) struct DrawSlots {
    pub buf: wgpu::Buffer,
    pub bind: wgpu::BindGroup,
    stride: u64,
    cap: u64,
    data: Vec<u8>,
}

impl DrawSlots {
    pub fn new(gpu: &Gpu, layout: &wgpu::BindGroupLayout, cap: u64) -> DrawSlots {
        let align = gpu.device.limits().min_uniform_buffer_offset_alignment as u64;
        let size = std::mem::size_of::<DrawParams>() as u64;
        let stride = size.div_ceil(align) * align;
        let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("draw params"),
            size: stride * cap,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("draw params"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(size),
                }),
            }],
        });
        DrawSlots {
            buf,
            bind,
            stride,
            cap,
            data: Vec::new(),
        }
    }

    /// Forgets the slots of the last frame.
    pub fn clear(&mut self) {
        self.data.clear();
    }

    /// Adds a slot. Returns its dynamic offset.
    pub fn push(&mut self, p: DrawParams) -> u32 {
        let at = self.data.len() as u64;
        self.data.extend_from_slice(bytemuck::bytes_of(&p));
        self.data.resize((at + self.stride) as usize, 0);
        at as u32
    }

    /// Writes the slots to the GPU. Makes a larger buffer when necessary.
    pub fn upload(&mut self, gpu: &Gpu, layout: &wgpu::BindGroupLayout) {
        let n = self.data.len() as u64 / self.stride;
        if n > self.cap {
            let data = std::mem::take(&mut self.data);
            *self = DrawSlots::new(gpu, layout, n.next_power_of_two());
            self.data = data;
        }
        if !self.data.is_empty() {
            gpu.queue.write_buffer(&self.buf, 0, &self.data);
        }
    }
}
