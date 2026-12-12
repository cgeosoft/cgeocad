//! Hole size (feature 10 of `docs/optimize-tab.md`).
//!
//! A round hole with its axis perpendicular to the bed prints smaller than
//! its diameter in the model. OpenSCAD makes the hole as a prism with its
//! corners on the circle, so the flat faces are inside the circle. The
//! printer also makes holes smaller.
//!
//! This module finds these holes in a part in print frame and cuts each
//! one again: the flat faces go out to the circle of the model, plus half
//! of the value **Add to diameter**.

use super::{Plan, Settings};
use crate::mesh::Mesh;
use crate::optimize::teardrop::{self, MAX_D, MIN_D, OVERLAP, Round, hits};
use crate::optimize::{Limits, scad};
use glam::Vec2;

/// The faces of a hole go all around the circle when no two faces that
/// are next to each other are more than this apart (degrees). A hole has
/// five faces or more, so a full hole has at most 72 degrees.
const MAX_GAP_DEG: f32 = 80.0;
/// A hole with this number of faces can be a pocket for a nut.
const NUT_FACES: usize = 6;
/// A hole shorter than this (mm) is not changed.
const MIN_LEN: f32 = 0.1;
/// The end of a hole is closed when a face is this near (mm) behind it.
const END_TOL: f32 = 0.02;
/// A cut stops this far (mm) before a closed end. A cut that stops at the
/// end face is not exactly in its plane: the axis is a fit to the faces,
/// and the numbers in the `.scad` file have 5 decimals. OpenSCAD then
/// keeps a step of no height there, a band of triangles with no width.
/// The last 0.01 mm of the hole keeps its old size, much less than a
/// layer.
const END_GAP: f32 = 0.01;
/// The positions along the hole for the wall check, as parts of its length.
const RAY_AT: [f32; 3] = [0.21, 0.52, 0.79];
/// The largest number of directions for the wall check.
const RAY_DIRS: usize = 8;

/// Finds the vertical round holes of `mesh` (print frame) and returns the
/// cuts that make them larger.
pub fn plan(mesh: &Mesh, s: &Settings, limits: &Limits) -> Plan {
    let mut plan = Plan::default();
    for h in teardrop::upright_rounds(mesh) {
        let d = h.diameter();
        let keep = h.hole
            && (MIN_D * 0.99..=MAX_D * 1.01).contains(&d)
            && h.t1 - h.t0 >= MIN_LEN
            // The pin holes of a split: the clearance of the split sets
            // their fit.
            && !(s.hole_keep > 0.0 && (d - s.hole_keep).abs() < 0.02);
        if !keep {
            continue;
        }
        let Some(poly) = outline(&h, s.hole_add) else {
            continue;
        };
        if poly.len() == NUT_FACES && s.hole_add <= 0.0 {
            // Nothing to change.
            continue;
        }
        if thin(mesh, &h, &poly, limits.min_wall) {
            plan.skipped.push(format!(
                "Hole d {:.1} mm at x {:.1}, y {:.1}: wall too thin",
                d,
                h.at(h.t0).x,
                h.at(h.t0).y
            ));
            continue;
        }
        plan.cuts.push(cut(mesh, &h, &poly));
        plan.fixed += 1;
    }
    plan
}

/// The new outline of hole `h` around its center: each flat face is at the
/// radius of the hole plus `add / 2` from the axis. `None` when the faces
/// do not go all around the circle.
///
/// A hole with six faces can be a pocket for a nut, where the distance
/// between the flat faces is the size in the model. Its faces only move
/// out by `add / 2`.
pub fn outline(h: &Round, add: f32) -> Option<Vec<Vec2>> {
    let angles = h.face_angles();
    let n = angles.len();
    if n < 3 {
        return None;
    }
    let model = if n == NUT_FACES {
        h.r * (std::f32::consts::PI / n as f32).cos()
    } else {
        h.r
    };
    let flat = model + add.max(0.0) * 0.5;
    let mut poly = Vec::with_capacity(n);
    for k in 0..n {
        let gap = (angles[(k + 1) % n] - angles[k]).rem_euclid(360.0);
        if gap > MAX_GAP_DEG {
            return None;
        }
        // The corner between two faces is on the line in the middle of
        // their directions.
        let at = (angles[k] + gap * 0.5).to_radians();
        let r = flat / (gap * 0.5).to_radians().cos();
        poly.push(Vec2::new(at.cos(), at.sin()) * r);
    }
    Some(poly)
}

/// True when the end of hole `h` at `t` is closed: the floor of a blind
/// hole, or the ceiling of a counterbore with a smaller hole in it. `sign`
/// is the direction along the axis that goes out of the hole there.
///
/// The rays go along the axis near the wall of the hole, so that a smaller
/// hole in the middle of the end face does not make the end open. The end
/// is closed when one half of the rays or more find a face there.
fn closed(mesh: &Mesh, h: &Round, t: f32, sign: f32) -> bool {
    let back = MIN_LEN * 0.5;
    let found = (0..RAY_DIRS)
        .filter(|&k| {
            // Not in the direction of `side` or `up`: a ray there can go
            // along an edge of the end face.
            let a = (k as f32 + 0.37) * std::f32::consts::TAU / RAY_DIRS as f32;
            let out = (h.side * a.cos() + h.up * a.sin()) * (0.85 * h.r);
            hits(mesh, h.at(t - sign * back) + out, h.axis * sign)
                .first()
                .is_some_and(|&d| d <= back + END_TOL)
        })
        .count();
    2 * found >= RAY_DIRS
}

/// The OpenSCAD statement that cuts hole `h` to the outline `poly`. The
/// cut goes `OVERLAP` past an open end. It stops `END_GAP` before a closed
/// end, so that a blind hole does not get deeper.
fn cut(mesh: &Mesh, h: &Round, poly: &[Vec2]) -> String {
    let past = |t: f32, sign: f32| {
        if closed(mesh, h, t, sign) {
            -END_GAP
        } else {
            OVERLAP
        }
    };
    let t0 = h.t0 - past(h.t0, -1.0);
    let t1 = h.t1 + past(h.t1, 1.0);
    format!(
        "{} linear_extrude(height = {}) {}",
        scad::multmatrix(h.frame(t0)),
        scad::num(t1 - t0),
        scad::polygon(&[poly.to_vec()])
    )
}

/// True when the wall around the new outline `poly` of hole `h` is thinner
/// than `min_wall` at some place, or when the outline breaks through it.
///
/// The rays go from the axis out through the corners of the new outline.
/// The first face on a ray is the wall of the hole, and the second is the
/// other side of that wall.
fn thin(mesh: &Mesh, h: &Round, poly: &[Vec2], min_wall: f32) -> bool {
    let step = poly.len().div_ceil(RAY_DIRS).max(1);
    for f in RAY_AT {
        let on_axis = h.at(h.t0 + (h.t1 - h.t0) * f);
        for v in poly.iter().step_by(step) {
            let corner = v.length();
            let dir = (h.side * v.x + h.up * v.y) / corner;
            let hs = hits(mesh, on_axis, dir);
            let Some(&wall) = hs.first() else {
                continue;
            };
            if wall > corner + 1e-3 {
                // The hole is open to the side here: no wall to check.
                continue;
            }
            // No second face: the mesh is open there. Do not cut.
            if hs.get(1).is_none_or(|&end| end - corner < min_wall) {
                return true;
            }
        }
    }
    false
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/optimize/holes.rs"]
mod tests;
