//! The own render target: a color texture (with MSAA), the resolved color
//! texture that egui shows or that the readback copies, and a depth and
//! stencil texture.

use crate::context::Gpu;

/// The format of the color textures. The shaders write sRGB values, as the
/// OpenGL renderer of 0.8 did, so the format has no sRGB conversion.
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The format of the depth and stencil texture.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

/// A render target of a fixed size and sample count.
pub struct Target {
    width: u32,
    height: u32,
    samples: u32,
    /// The multisampled color texture. `None` with 1 sample.
    msaa: Option<wgpu::TextureView>,
    resolved: wgpu::Texture,
    resolved_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
}

fn texture(
    gpu: &Gpu,
    label: &str,
    (w, h): (u32, u32),
    samples: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: if format == COLOR_FORMAT {
            &[wgpu::TextureFormat::Rgba8UnormSrgb]
        } else {
            &[]
        },
    })
}

impl Target {
    /// A target of `width` x `height` pixels with `samples` samples (1 or
    /// 4; other values use 4).
    pub fn new(gpu: &Gpu, width: u32, height: u32, samples: u32) -> Target {
        let samples = if samples <= 1 { 1 } else { 4 };
        let size = (width.max(1), height.max(1));
        let att = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let msaa = (samples > 1).then(|| {
            texture(gpu, "msaa color", size, samples, COLOR_FORMAT, att)
                .create_view(&Default::default())
        });
        let resolved = texture(
            gpu,
            "color",
            size,
            1,
            COLOR_FORMAT,
            att | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        );
        let depth = texture(gpu, "depth stencil", size, samples, DEPTH_FORMAT, att);
        Target {
            width: size.0,
            height: size.1,
            samples,
            msaa,
            resolved_view: resolved.create_view(&Default::default()),
            resolved,
            depth_view: depth.create_view(&Default::default()),
        }
    }

    /// Makes the textures again when the size or the samples change.
    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32, samples: u32) {
        let s = if samples <= 1 { 1 } else { 4 };
        if (width.max(1), height.max(1), s) != (self.width, self.height, self.samples) {
            *self = Target::new(gpu, width, height, samples);
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn samples(&self) -> u32 {
        self.samples
    }

    /// The resolved color texture: egui shows it.
    pub fn texture(&self) -> &wgpu::Texture {
        &self.resolved
    }

    pub fn view(&self) -> &wgpu::TextureView {
        &self.resolved_view
    }

    /// A view of the resolved texture that decodes sRGB to linear when a
    /// shader samples it. Use it when the consumer (for example egui)
    /// expects linear values from its textures.
    pub fn srgb_view(&self) -> wgpu::TextureView {
        self.resolved.create_view(&wgpu::TextureViewDescriptor {
            format: Some(wgpu::TextureFormat::Rgba8UnormSrgb),
            ..Default::default()
        })
    }

    /// The view to draw into and the view to resolve into.
    pub(crate) fn color_attachment(&self) -> (&wgpu::TextureView, Option<&wgpu::TextureView>) {
        match &self.msaa {
            Some(m) => (m, Some(&self.resolved_view)),
            None => (&self.resolved_view, None),
        }
    }

    pub(crate) fn depth_view(&self) -> &wgpu::TextureView {
        &self.depth_view
    }

    /// The resolved pixels as RGBA bytes, top row first. Waits for the GPU.
    pub fn read_rgba(&self, gpu: &Gpu) -> Vec<u8> {
        let row = self.width * 4;
        let padded =
            row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: padded as u64 * self.height as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.resolved,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        gpu.wait();
        let mut out = Vec::with_capacity((row * self.height) as usize);
        if let Ok(data) = slice.get_mapped_range() {
            for r in data.chunks_exact(padded as usize) {
                out.extend_from_slice(&r[..row as usize]);
            }
        }
        buf.unmap();
        out
    }
}
