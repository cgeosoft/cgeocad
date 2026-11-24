//! Picking on the CPU: first the bounds of each instance, then its
//! triangles, with the matrix of the instance.

use crate::camera::Ray;
use crate::instance::Instance;
use crate::mesh::GpuMesh;
use glam::{Vec3, Vec4};

/// The nearest instance on a ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The index in the list of `Renderer::set_instances`.
    pub index: usize,
    /// `Instance::id`.
    pub id: u32,
    /// The point in world space.
    pub point: Vec3,
    /// The distance along the ray, in units of `Ray::dir`.
    pub t: f32,
}

/// The parameter where the ray enters the box, if it hits it.
fn hit_box(o: Vec3, d: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let inv = d.recip();
    let t0 = (min - o) * inv;
    let t1 = (max - o) * inv;
    let lo = t0.min(t1);
    let hi = t0.max(t1);
    // NaN (0 times infinity) must not break the test.
    let near = lo.x.max(lo.y).max(lo.z);
    let far = hi.x.min(hi.y).min(hi.z);
    let near = if near.is_nan() { 0.0 } else { near };
    (far >= near.max(0.0)).then_some(near.max(0.0))
}

/// Moeller-Trumbore. Both sides of the triangle hit.
fn hit_triangle(o: Vec3, d: Vec3, t: &[Vec3; 3]) -> Option<f32> {
    let e1 = t[1] - t[0];
    let e2 = t[2] - t[0];
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - t[0];
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 0.0).then_some(t)
}

fn kept(planes: &[Vec4], p: Vec3) -> bool {
    planes.iter().all(|c| c.truncate().dot(p) + c.w >= 0.0)
}

/// The nearest hit of `ray` on the visible instances. The section `planes`
/// (world space, see `Instance::clip_shift`) remove the hits on the cut
/// side.
pub(crate) fn pick<'a>(
    ray: Ray,
    instances: &[Instance],
    mesh: impl Fn(&Instance) -> Option<&'a GpuMesh>,
    planes: &[Vec4],
) -> Option<Hit> {
    let mut best: Option<Hit> = None;
    for (index, inst) in instances.iter().enumerate() {
        if !inst.visible() {
            continue;
        }
        let Some(m) = mesh(inst) else { continue };
        let inv = inst.transform.inverse();
        // In model space, the same parameter t is the same point.
        let o = inv.transform_point3(ray.origin);
        let d = inv.transform_vector3(ray.dir);
        let Some(enter) = hit_box(o, d, m.min, m.max) else {
            continue;
        };
        if best.is_some_and(|b| b.t < enter) {
            continue;
        }
        for tri in &m.tris {
            let Some(t) = hit_triangle(o, d, tri) else {
                continue;
            };
            if best.is_some_and(|b| b.t <= t) {
                continue;
            }
            let point = ray.at(t);
            if !kept(planes, point - inst.clip_shift) {
                continue;
            }
            best = Some(Hit {
                index,
                id: inst.id,
                point,
                t,
            });
        }
    }
    best
}
