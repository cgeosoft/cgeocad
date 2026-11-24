//! The mesh library: one GPU buffer for each different shape.

use crate::context::Gpu;
use crate::lines::{SegBuffer, SegRaw, Segment};
use glam::Vec3;
use wgpu::util::DeviceExt;

/// A mesh to add to the library. The triangles index `vertices`. Each
/// triangle shows flat, with its own normal. `edges` are the wireframe
/// lines. `None` uses all edges of the triangles.
#[derive(Clone, Copy, Debug)]
pub struct MeshData<'a> {
    pub vertices: &'a [Vec3],
    pub triangles: &'a [[u32; 3]],
    pub edges: Option<&'a [[u32; 2]]>,
}

/// A mesh in the library.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MeshId(pub(crate) u32);

/// One vertex of a mesh: position and the normal of its triangle.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct MeshVertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
}

pub(crate) const MESH_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<MeshVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
};

/// A mesh on the GPU, with a CPU copy for picking.
pub(crate) struct GpuMesh {
    pub vertices: wgpu::Buffer,
    pub count: u32,
    pub edges: SegBuffer,
    pub min: Vec3,
    pub max: Vec3,
    /// The triangles, for picking.
    pub tris: Vec<[Vec3; 3]>,
}

/// The unique edges of the triangles.
fn all_edges(triangles: &[[u32; 3]]) -> Vec<[u32; 2]> {
    let mut keys: Vec<u64> = Vec::with_capacity(triangles.len() * 3);
    for t in triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            keys.push(((lo as u64) << 32) | hi as u64);
        }
    }
    keys.sort_unstable();
    keys.dedup();
    keys.iter().map(|&k| [(k >> 32) as u32, k as u32]).collect()
}

/// The color of the wireframe lines, as in 0.8.
const EDGE_COLOR: [f32; 3] = [0.08, 0.05, 0.02];

impl GpuMesh {
    pub fn new(gpu: &Gpu, seg_layout: &wgpu::BindGroupLayout, m: &MeshData) -> GpuMesh {
        let mut verts = Vec::with_capacity(m.triangles.len() * 3);
        let mut tris = Vec::with_capacity(m.triangles.len());
        let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for t in m.triangles {
            let p = t.map(|i| m.vertices[i as usize]);
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            for v in p {
                verts.push(MeshVertex {
                    pos: v.to_array(),
                    nrm: n.to_array(),
                });
                min = min.min(v);
                max = max.max(v);
            }
            tris.push(p);
        }
        if tris.is_empty() {
            (min, max) = (Vec3::ZERO, Vec3::ZERO);
        }
        let owned;
        let edges = match m.edges {
            Some(e) => e,
            None => {
                owned = all_edges(m.triangles);
                &owned
            }
        };
        let segs: Vec<SegRaw> = edges
            .iter()
            .map(|e| {
                SegRaw::new(&Segment::new(
                    m.vertices[e[0] as usize],
                    m.vertices[e[1] as usize],
                    EDGE_COLOR,
                    1.0,
                ))
            })
            .collect();
        let vertices = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh"),
                contents: if verts.is_empty() {
                    &[0u8; 24]
                } else {
                    bytemuck::cast_slice(&verts)
                },
                usage: wgpu::BufferUsages::VERTEX,
            });
        GpuMesh {
            vertices,
            count: verts.len() as u32,
            edges: SegBuffer::new(gpu, seg_layout, &segs),
            min,
            max,
            tris,
        }
    }
}
