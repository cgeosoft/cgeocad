//! Instances: copies of a mesh with a matrix, a color and flags.

use crate::mesh::MeshId;
use glam::{Mat3, Mat4, Vec3};

/// Flags of an instance. Combine them with `|`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Flags(pub u32);

impl Flags {
    pub const NONE: Flags = Flags(0);
    /// Brighter, with an accent rim (the selection look of 0.8).
    pub const SELECTED: Flags = Flags(1);
    /// Not drawn and not picked.
    pub const HIDDEN: Flags = Flags(2);
    /// A reference part: transparent, no cut face, no shadow.
    pub const GHOST: Flags = Flags(4);
    /// Under the pointer: half the selection look.
    pub const HOVER: Flags = Flags(8);

    pub fn has(self, f: Flags) -> bool {
        self.0 & f.0 == f.0 && f.0 != 0
    }
}

impl std::ops::BitOr for Flags {
    type Output = Flags;
    fn bitor(self, o: Flags) -> Flags {
        Flags(self.0 | o.0)
    }
}

impl std::ops::BitOrAssign for Flags {
    fn bitor_assign(&mut self, o: Flags) {
        self.0 |= o.0;
    }
}

/// The alpha of a ghost instance, as the reference parts of 0.8.
pub const GHOST_ALPHA: f32 = 0.3;

/// One copy of a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub mesh: MeshId,
    /// Model to world. Any turn, move, scale or mirror. A mirror (negative
    /// determinant) turns the winding: the renderer corrects the faces.
    pub transform: Mat4,
    /// sRGB, 0 to 1.
    pub color: [f32; 3],
    /// 1 is opaque. Transparent instances draw after the opaque ones, from
    /// back to front. 0 hides the instance.
    pub alpha: f32,
    pub flags: Flags,
    /// The section planes apply to `p - clip_shift` for a world point `p`
    /// of this instance. 0 is a cut in world space. The explode of the app
    /// sets it to the explode offset, so a part keeps its cut when it moves.
    pub clip_shift: Vec3,
    /// A number of the caller. `Renderer::pick` gives it back.
    pub id: u32,
}

impl Instance {
    pub fn new(mesh: MeshId, transform: Mat4, color: [f32; 3]) -> Instance {
        Instance {
            mesh,
            transform,
            color,
            alpha: 1.0,
            flags: Flags::NONE,
            clip_shift: Vec3::ZERO,
            id: 0,
        }
    }

    /// The alpha after the ghost flag and the alpha of the frame.
    pub(crate) fn alpha_in(&self, mesh_alpha: f32) -> f32 {
        let a = if self.flags.has(Flags::GHOST) {
            self.alpha.min(GHOST_ALPHA)
        } else {
            self.alpha
        };
        a * mesh_alpha
    }

    pub(crate) fn visible(&self) -> bool {
        !self.flags.has(Flags::HIDDEN) && self.alpha > 0.0
    }

    pub(crate) fn mirrored(&self) -> bool {
        self.transform.determinant() < 0.0
    }
}

/// Bits of `InstanceRaw::flags` that only the shaders know.
pub(crate) const RAW_SELECTED: u32 = 1;
pub(crate) const RAW_HOVER: u32 = 8;
/// The winding is turned: the front faces are the back faces.
pub(crate) const RAW_MIRROR: u32 = 16;
/// A cut face: the back faces have the color of the front faces.
pub(crate) const RAW_CAP: u32 = 32;
/// Transparent: the back faces show in a dark part color.
pub(crate) const RAW_CLEAR: u32 = 64;

/// One instance in the vertex buffer of the instances.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct InstanceRaw {
    model: [[f32; 4]; 4],
    normal: [[f32; 4]; 3],
    color: [f32; 4],
    shift: [f32; 3],
    flags: u32,
}

impl InstanceRaw {
    pub fn new(m: Mat4, color: [f32; 3], alpha: f32, shift: Vec3, flags: u32) -> InstanceRaw {
        let n = Mat3::from_mat4(m);
        let n = if n.determinant().abs() > 1e-20 {
            n.inverse().transpose()
        } else {
            n
        };
        let mirror = if m.determinant() < 0.0 { RAW_MIRROR } else { 0 };
        InstanceRaw {
            model: m.to_cols_array_2d(),
            normal: [
                n.x_axis.extend(0.0).to_array(),
                n.y_axis.extend(0.0).to_array(),
                n.z_axis.extend(0.0).to_array(),
            ],
            color: [color[0], color[1], color[2], alpha],
            shift: shift.to_array(),
            flags: flags | mirror,
        }
    }

    pub fn of(i: &Instance, alpha: f32) -> InstanceRaw {
        let mut f = 0;
        if i.flags.has(Flags::SELECTED) {
            f |= RAW_SELECTED;
        }
        if i.flags.has(Flags::HOVER) {
            f |= RAW_HOVER;
        }
        if alpha < 1.0 {
            f |= RAW_CLEAR;
        }
        InstanceRaw::new(i.transform, i.color, alpha, i.clip_shift, f)
    }
}

pub(crate) const INSTANCE_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<InstanceRaw>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![
        2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4,
        6 => Float32x4, 7 => Float32x4, 8 => Float32x4,
        9 => Float32x4, 10 => Float32x3, 11 => Uint32
    ],
};
