//! The shadow map of one sun light (O46).

use crate::context::Gpu;
use crate::pipelines::SHADOW_FORMAT;
use glam::{Mat4, Vec3};

/// The side of the shadow map in pixels.
pub(crate) const SHADOW_SIZE: u32 = 2048;

/// The direction to the sun: the key light of the mesh shader.
pub(crate) fn sun() -> Vec3 {
    Vec3::new(0.45, 0.3, 1.0).normalize()
}

pub(crate) struct ShadowMap {
    pub view: wgpu::TextureView,
    /// A 1 x 1 map for frames without a shadow, and for the shadow pass.
    pub dummy: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
}

fn depth_texture(gpu: &Gpu, size: u32) -> wgpu::TextureView {
    gpu.device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SHADOW_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

impl ShadowMap {
    pub fn new(gpu: &Gpu) -> ShadowMap {
        ShadowMap {
            view: depth_texture(gpu, SHADOW_SIZE),
            dummy: depth_texture(gpu, 1),
            sampler: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("shadow"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                compare: Some(wgpu::CompareFunction::LessEqual),
                ..Default::default()
            }),
        }
    }
}

/// The matrix of the sun view that holds the box `min..max` and the ground
/// under it.
pub(crate) fn light_matrix(min: Vec3, max: Vec3) -> Mat4 {
    let center = (min + max) * 0.5;
    let r = ((max - min).length() * 0.5).max(1.0);
    let l = sun();
    let eye = center + l * r * 2.0;
    let view = Mat4::look_at_rh(eye, center, Vec3::Z);
    view_ortho(r) * view
}

fn view_ortho(r: f32) -> Mat4 {
    Mat4::orthographic_rh(-r, r, -r, r, 0.0, r * 4.0)
}

/// The ground rectangle at height `z` under the box, wide enough for the
/// shadow: 6 vertices.
pub(crate) fn ground_quad(min: Vec3, max: Vec3, z: f32) -> [[f32; 3]; 6] {
    let l = sun();
    let h = (max.z - z).max(0.0);
    // The shadow falls away from the sun.
    let reach = h / l.z.max(0.05) * l.truncate().length() + 1.0;
    let (x0, y0) = (min.x - reach, min.y - reach);
    let (x1, y1) = (max.x + reach, max.y + reach);
    let c = [[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]];
    [c[0], c[1], c[2], c[0], c[2], c[3]]
}
