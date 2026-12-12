//! Teardrop holes (feature 3 of `docs/optimize-tab.md`).
//!
//! A round hole with its axis parallel to the bed has a ceiling in the air
//! at its top. This module finds these holes in a part in print frame and
//! cuts a 45 degree point up at the top of each one.
//!
//! How CgeoCAD finds a round surface: OpenSCAD makes it as a prism of flat
//! faces. The edges between these faces (the corner lines) are parallel to
//! the axis. CgeoCAD collects the corner lines near the bed plane, sorts them
//! by direction, joins the faces that they connect, and fits a circle to
//! the corner lines of each group, in the plane perpendicular to the axis.
//! When the faces point to the center, the surface is a hole. When they
//! point away from the center, it is a pin.

use crate::assembly::ray_triangle;
use crate::mesh::Mesh;
use crate::optimize::fixes::Plan;
use crate::optimize::{Layers, Limits, scad};
use glam::{Mat4, Vec2, Vec3};
use std::collections::HashMap;
use std::f32::consts::SQRT_2;

mod detect;
#[cfg(all(test, feature = "suite"))]
use detect::*;
#[allow(unused_imports)]
pub use detect::{rounds, upright_rounds};

/// The largest angle between a hole axis and the bed plane, in degrees.
const MAX_TILT_DEG: f32 = 10.0;
/// The smallest and the largest hole diameter that gets a point, in mm.
pub(crate) const MIN_D: f32 = 1.0;
pub(crate) const MAX_D: f32 = 40.0;
/// Two faces that turn more than this (degrees) at their edge are not on a
/// round surface. A square has 90 degrees, a pentagon 72 degrees.
const MAX_TURN_DEG: f32 = 80.0;
/// Corner lines closer than this in direction (degrees) are parallel.
const SAME_DIR_DEG: f32 = 0.5;
/// A round surface has at least this number of corner lines on its circle.
const MIN_CORNERS: usize = 5;
/// Two faces with normals closer than this (cosine) are coplanar.
const COPLANAR: f32 = 1.0 - 1e-6;
/// The cut goes this far past each end of the hole, in mm.
pub(crate) const OVERLAP: f32 = 0.02;
/// The positions along the hole for the wall check, as parts of its length.
const RAY_AT: [f32; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];

/// Which round surfaces `rounds_with` finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lean {
    /// The axis is near the bed plane.
    Flat,
    /// The axis is near the z axis.
    Upright,
}

/// A round surface with its axis near the bed plane or near the z axis: a
/// hole or a pin.
#[derive(Clone, Debug)]
pub struct Round {
    /// The direction of the axis (unit vector).
    pub axis: Vec3,
    /// "Up" in the plane perpendicular to the axis: +Z projected on that
    /// plane (unit vector). For an axis near the z axis: +Y projected on
    /// that plane.
    pub up: Vec3,
    /// `up` x `axis`. (side, up, axis) is a right-handed frame.
    pub side: Vec3,
    /// The center of the circle in the plane: (p . side, p . up).
    pub center: Vec2,
    /// The radius of the circle through the corner lines, in mm.
    pub r: f32,
    /// The extent along the axis: p . axis goes from `t0` to `t1`.
    pub t0: f32,
    pub t1: f32,
    /// True for a hole (the faces point to the center), false for a pin.
    pub hole: bool,
    /// The faces on the circle as 2D segments, relative to the center.
    segments: Vec<(Vec2, Vec2)>,
}

impl Round {
    /// The point on the axis at `t`.
    pub fn at(&self, t: f32) -> Vec3 {
        self.side * self.center.x + self.up * self.center.y + self.axis * t
    }

    pub fn diameter(&self) -> f32 {
        2.0 * self.r
    }

    /// The z of the axis at the middle of the extent.
    pub fn z(&self) -> f32 {
        self.at((self.t0 + self.t1) * 0.5).z
    }

    /// The highest z of the top line of the circle.
    pub fn top_z(&self) -> f32 {
        let lift = self.up * self.r;
        (self.at(self.t0) + lift).z.max((self.at(self.t1) + lift).z)
    }

    /// True when the faces cover the top of the circle: all angles from 45
    /// to 135 degrees (90 degrees is straight up).
    pub fn covers_top(&self) -> bool {
        let arcs: Vec<(f32, f32)> = self
            .segments
            .iter()
            .map(|&(a, b)| {
                let (ta, tb) = (angle_deg(a), angle_deg(b));
                let span = (tb - ta).rem_euclid(360.0);
                if span > 180.0 {
                    (tb, 360.0 - span)
                } else {
                    (ta, span)
                }
            })
            .collect();
        // One degree of tolerance at each end.
        (0..=88).all(|k| {
            let t = 46.0 + k as f32;
            arcs.iter()
                .any(|&(start, span)| (t - start).rem_euclid(360.0) <= span + 1e-3)
        })
    }

    /// True when the top is already a point: a corner straight up, with an
    /// angle of 90 degrees or less.
    pub fn pointed(&self) -> bool {
        let Some(top) = self
            .segments
            .iter()
            .flat_map(|&(a, b)| [a, b])
            .max_by(|p, q| p.y.total_cmp(&q.y))
        else {
            return false;
        };
        if top.x.abs() > 0.1 * self.r || top.y < 0.5 * self.r {
            return false;
        }
        let eps = 1e-3 + 1e-3 * self.r;
        let (mut left, mut right): (Option<Vec2>, Option<Vec2>) = (None, None);
        for &(a, b) in &self.segments {
            for (p, q) in [(a, b), (b, a)] {
                if p.distance(top) > eps || q.distance(top) <= eps {
                    continue;
                }
                let w = (q - p).normalize();
                if w.y > -1e-3 {
                    // A flat top, not a point.
                    return false;
                }
                // The most open face on each side makes the corner.
                let side = if w.x < 0.0 { &mut left } else { &mut right };
                if side.is_none_or(|s| w.y > s.y) {
                    *side = Some(w);
                }
            }
        }
        match (left, right) {
            (Some(l), Some(r)) => l.dot(r).clamp(-1.0, 1.0).acos().to_degrees() <= 90.5,
            _ => false,
        }
    }

    /// The directions from the center to the flat faces, in degrees from
    /// `side` to `up`, sorted, with no doubles.
    pub fn face_angles(&self) -> Vec<f32> {
        let mut a: Vec<f32> = self
            .segments
            .iter()
            .map(|&(p, q)| {
                let n = (q - p).perp();
                angle_deg(if n.dot(p + q) < 0.0 { -n } else { n })
            })
            .collect();
        a.sort_by(f32::total_cmp);
        a.dedup_by(|b, a| (*b - *a).abs() < 0.5);
        if a.len() > 1 && (a[0] + 360.0 - a[a.len() - 1]) < 0.5 {
            a.pop();
        }
        a
    }

    /// The matrix from the local frame of the cut (x = side, y = up,
    /// z = axis, origin at the center of the circle at `t`) to the part.
    pub fn frame(&self, t: f32) -> Mat4 {
        Mat4::from_cols(
            self.side.extend(0.0),
            self.up.extend(0.0),
            self.axis.extend(0.0),
            self.at(t).extend(1.0),
        )
    }
}

/// The angle of `p` in degrees, 0 to 360.
fn angle_deg(p: Vec2) -> f32 {
    p.y.atan2(p.x).to_degrees().rem_euclid(360.0)
}

/// Finds the horizontal round holes of `mesh` (print frame) and returns the
/// cuts that make them teardrops.
pub fn plan(mesh: &Mesh, layers: Layers, limits: &Limits) -> Plan {
    let mut plan = Plan::default();
    for h in rounds(mesh) {
        let d = h.diameter();
        let keep = h.hole
            && (MIN_D * 0.99..=MAX_D * 1.01).contains(&d)
            && h.top_z() > layers.first
            && h.covers_top()
            && !h.pointed();
        if !keep {
            continue;
        }
        let note = |why: &str| format!("Hole d {:.1} mm at z {:.1}: {why}", d, h.z());
        match above(mesh, &h, limits.min_wall) {
            Above::Ok => {
                plan.cuts.push(cut(&h));
                plan.fixed += 1;
            }
            Above::Thin => plan.skipped.push(note("wall above too thin")),
            Above::Breaks => plan.skipped.push(note("point breaks into the space above")),
            Above::Open => {}
        }
    }
    plan
}

/// The OpenSCAD statement that cuts the point of hole `h`: a prism along
/// the hole with the section (0, 0), (r/√2, r/√2), (0, r√2), (-r/√2, r/√2)
/// around the center, `OVERLAP` longer at each end.
pub fn cut(h: &Round) -> String {
    let a = h.r / SQRT_2;
    let kite = vec![
        Vec2::ZERO,
        Vec2::new(a, a),
        Vec2::new(0.0, 2.0 * a),
        Vec2::new(-a, a),
    ];
    let len = h.t1 - h.t0 + 2.0 * OVERLAP;
    format!(
        "{} linear_extrude(height = {}) {}",
        scad::multmatrix(h.frame(h.t0 - OVERLAP)),
        scad::num(len),
        scad::polygon(&[kite])
    )
}

/// The result of the wall check above a hole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Above {
    /// The wall above the point is thick enough.
    Ok,
    /// The wall above the point is thinner than the minimum wall.
    Thin,
    /// The point goes into a cavity or through the wall above.
    Breaks,
    /// No ray found a ceiling at the top of the circle.
    Open,
}

/// Casts rays straight up (along `h.up`) from points on the axis and
/// measures the material above the tip of the point (r√2 above the axis).
fn above(mesh: &Mesh, h: &Round, min_wall: f32) -> Above {
    let tip = h.r * SQRT_2;
    // A small step to the side, so that a ray does not go along the corner
    // line at the top of a polygon (it can miss both faces there).
    let step = h.side * (0.01 * h.r + 0.003);
    let (mut ok, mut thin) = (false, false);
    for f in RAY_AT {
        let hits = hits(mesh, h.at(h.t0 + (h.t1 - h.t0) * f) + step, h.up);
        // The first hit is the ceiling of the hole, the second is the end
        // of the material above it.
        let (Some(&ceiling), Some(&end)) = (hits.first(), hits.get(1)) else {
            continue;
        };
        if ceiling > h.r * 1.05 {
            // No ceiling at the top of the circle here.
            continue;
        }
        if end < tip + 1e-3 {
            return Above::Breaks;
        }
        if end - tip < min_wall {
            thin = true;
        } else {
            ok = true;
        }
    }
    if thin {
        Above::Thin
    } else if ok {
        Above::Ok
    } else {
        Above::Open
    }
}

/// The distances along a ray to the faces of `mesh`, sorted, with no
/// doubles (a ray through an edge hits two triangles).
pub(crate) fn hits(mesh: &Mesh, origin: Vec3, dir: Vec3) -> Vec<f32> {
    let mut t: Vec<f32> = (0..mesh.triangles.len())
        .filter_map(|i| ray_triangle(origin, dir, mesh.tri(i)))
        .filter(|&t| t > 1e-4)
        .collect();
    t.sort_by(f32::total_cmp);
    t.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    t
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../../suite/inline/src/optimize/teardrop.rs"]
mod tests;

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../../suite/inline/src/optimize/teardrop/openscad_tests.rs"]
mod openscad_tests;
