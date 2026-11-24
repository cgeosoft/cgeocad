//! The cut faces (caps) of the section. For each plane and each group of
//! opaque instances with the same look, the clipped faces count into the
//! stencil (front faces +1, back faces -1). The plane then shows in the
//! group color where the count is not 0. This is the method of 0.8, in the
//! own depth and stencil texture.

use crate::instance::Instance;
use crate::mesh::MeshVertex;
use glam::{Mat4, Vec3, Vec4};
use std::cmp::Ordering;
use std::collections::HashMap;

/// The cut faces have the part color times this factor.
pub(crate) const CAP_SHADE: f32 = 0.8;

/// Where the box `min..max` is from plane `c`: `Less` when the plane
/// removes all of it, `Greater` when the plane keeps all of it, `Equal`
/// when the plane cuts it.
pub(crate) fn plane_side(c: Vec4, min: Vec3, max: Vec3) -> Ordering {
    let n = c.truncate();
    let up = n.cmpge(Vec3::ZERO);
    let far = Vec3::select(up, max, min);
    let near = Vec3::select(up, min, max);
    if n.dot(far) + c.w < 0.0 {
        Ordering::Less
    } else if n.dot(near) + c.w >= 0.0 {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// The plane `c` for the points `p - shift`, as a plane for `p`.
pub(crate) fn shifted(c: Vec4, shift: Vec3) -> Vec4 {
    c.truncate().extend(c.w - c.truncate().dot(shift))
}

/// The world bounds of the box `min..max` under the matrix `m`.
pub(crate) fn world_bounds(m: Mat4, min: Vec3, max: Vec3) -> (Vec3, Vec3) {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for i in 0..8 {
        let c = Vec3::new(
            if i & 1 == 0 { min.x } else { max.x },
            if i & 2 == 0 { min.y } else { max.y },
            if i & 4 == 0 { min.z } else { max.z },
        );
        let p = m.transform_point3(c);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

/// A rectangle on plane `c` that covers the cut of the box `min..max`, as
/// two triangles. The normal points out of the kept side. Same as 0.8.
pub(crate) fn cap_quad(c: Vec4, min: Vec3, max: Vec3, out: &mut Vec<MeshVertex>) {
    let len = c.truncate().length().max(1e-12);
    let (n, w) = (c.truncate() / len, c.w / len);
    let center = (min + max) * 0.5;
    let half = (max - min) * 0.5;
    let p = center - n * (n.dot(center) + w);
    let (u, v) = n.any_orthonormal_pair();
    let margin = 1e-3 + half.max_element() * 0.01;
    let hu = u.abs().dot(half) + margin;
    let hv = v.abs().dot(half) + margin;
    let corners = [
        p - u * hu - v * hv,
        p + u * hu - v * hv,
        p + u * hu + v * hv,
        p - u * hu + v * hv,
    ];
    for k in [0, 1, 2, 0, 2, 3] {
        out.push(MeshVertex {
            pos: corners[k].to_array(),
            nrm: (-n).to_array(),
        });
    }
}

/// One cap: plane `plane` through the instances `members` (slots in the
/// instance buffer) with one look.
pub(crate) struct CapGroup {
    pub plane: usize,
    pub members: Vec<u32>,
    pub min: Vec3,
    pub max: Vec3,
    pub inst: Instance,
}

/// An opaque instance in the frame: its slot, the instance and its world
/// bounds.
pub(crate) struct Placed<'a> {
    pub slot: u32,
    pub inst: &'a Instance,
    pub min: Vec3,
    pub max: Vec3,
}

/// The caps of the opaque instances. A cap holds the instances that the
/// plane cuts and that the other planes do not remove completely.
pub(crate) fn groups(placed: &[Placed], planes: &[Vec4]) -> Vec<CapGroup> {
    let mut out: Vec<CapGroup> = Vec::new();
    let mut index: HashMap<[u32; 9], usize> = HashMap::new();
    for p in placed {
        let s = p.inst.clip_shift;
        for (j, &c) in planes.iter().enumerate() {
            let cut = plane_side(shifted(c, s), p.min, p.max) == Ordering::Equal;
            let removed = (planes.iter().enumerate())
                .any(|(k, o)| k != j && plane_side(shifted(*o, s), p.min, p.max) == Ordering::Less);
            if !cut || removed {
                continue;
            }
            let col = p.inst.color.map(f32::to_bits);
            let key = [
                j as u32,
                col[0],
                col[1],
                col[2],
                p.inst.flags.0,
                p.inst.mirrored() as u32,
                s.x.to_bits(),
                s.y.to_bits(),
                s.z.to_bits(),
            ];
            let g = *index.entry(key).or_insert_with(|| {
                out.push(CapGroup {
                    plane: j,
                    members: Vec::new(),
                    min: p.min,
                    max: p.max,
                    inst: *p.inst,
                });
                out.len() - 1
            });
            let g = &mut out[g];
            g.members.push(p.slot);
            g.min = g.min.min(p.min);
            g.max = g.max.max(p.max);
        }
    }
    out
}

/// The pixel rectangle (x, y, w, h) that the box covers on a target of
/// `size`, or the whole target when a corner is behind the eye.
pub(crate) fn screen_rect(view_proj: Mat4, min: Vec3, max: Vec3, size: (u32, u32)) -> [u32; 4] {
    let full = [0, 0, size.0, size.1];
    let (mut lo, mut hi) = (glam::Vec2::splat(f32::MAX), glam::Vec2::splat(f32::MIN));
    for i in 0..8 {
        let c = Vec3::new(
            if i & 1 == 0 { min.x } else { max.x },
            if i & 2 == 0 { min.y } else { max.y },
            if i & 4 == 0 { min.z } else { max.z },
        );
        let p = view_proj * c.extend(1.0);
        if p.w <= 1e-6 {
            return full;
        }
        let ndc = p.truncate().truncate() / p.w;
        lo = lo.min(ndc);
        hi = hi.max(ndc);
    }
    let (w, h) = (size.0 as f32, size.1 as f32);
    let x0 = ((lo.x * 0.5 + 0.5) * w - 2.0).floor().clamp(0.0, w);
    let x1 = ((hi.x * 0.5 + 0.5) * w + 2.0).ceil().clamp(0.0, w);
    let y0 = ((0.5 - hi.y * 0.5) * h - 2.0).floor().clamp(0.0, h);
    let y1 = ((0.5 - lo.y * 0.5) * h + 2.0).ceil().clamp(0.0, h);
    [x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32]
}
