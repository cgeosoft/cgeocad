//! Bridges (feature 4 of `docs/optimize-tab.md`).
//!
//! A ceiling (a flat face that points down, above the first layer) prints
//! as a bridge. A bridge must start on straight edges. This module finds the
//! ceilings of a part in print frame and returns the fixes: a square last
//! layer under a round ceiling, a sacrificial layer or a stepped bridge
//! under a hole that goes on above the ceiling, a cone at the end of a
//! blind hole that goes up.
//!
//! The cases:
//!
//! - a. A round ceiling over a cavity: the last layer under the ceiling
//!   gets the rectangle that holds the round outline (a square for a
//!   circle). The rectangle must keep `min_wall` to the other faces.
//! - b. A round hole that goes on above the ceiling: sacrificial layers
//!   close it, or a stepped bridge (a slot, then a square) starts it.
//! - c. A round ceiling with no hole (a blind hole that goes up): a 45
//!   degree cone, when the material above holds it. Else case a.
//! - d. A ceiling wider than the bridge limit: no fix, a note.
//!
//! A ceiling only needs a fix when its outline has arcs: the same test as
//! the Check (`check::arc_points`).

use crate::assembly::ray_triangle;
use crate::mesh::Mesh;
use crate::optimize::check::{self, Rect};
use crate::optimize::fixes::{HoleAbove, Plan, Settings};
use crate::optimize::{Layers, Limits, loop_area, scad, section, tri_area};
use glam::{Vec2, Vec3};

/// A face is a ceiling when its normal is within about 1 degree of -z.
const CEILING_NZ: f32 = check::LEVEL_NZ;
/// The overlap of a cut or an add into the faces next to it (mm), so that
/// OpenSCAD leaves no thin skin.
const EPS: f32 = 0.01;

mod ceilings;
use ceilings::*;
#[allow(unused_imports)]
pub use ceilings::{Ceiling, ceilings, circle, holding_rect};

/// The distance from `o` straight up to the first face of `mesh`.
fn up_hit(mesh: &Mesh, o: Vec3) -> Option<f32> {
    let mut best: Option<f32> = None;
    for i in 0..mesh.triangles.len() {
        let t = mesh.tri(i);
        let lo = t[0].min(t[1]).min(t[2]);
        let hi = t[0].max(t[1]).max(t[2]);
        if o.x < lo.x || o.x > hi.x || o.y < lo.y || o.y > hi.y || hi.z < o.z {
            continue;
        }
        if let Some(d) = ray_triangle(o, Vec3::Z, t)
            && d > 1e-6
            && best.is_none_or(|b| d < b)
        {
            best = Some(d);
        }
    }
    best
}

/// The free height above `z` at the point `p` of a hole: to the face that
/// ends the hole, or to the top of the part.
fn hole_length(mesh: &Mesh, p: Vec2, z: f32, top: f32) -> f32 {
    let z0 = z + 1e-3;
    up_hit(mesh, p.extend(z0)).map_or(top - z, |t| z0 + t - z)
}

/// True when a 45 degree cone of radius `r` on the ceiling at `z`, center
/// `c`, keeps `wall` to the faces above it. Rays go up from the center and
/// from two rings of points.
fn cone_fits(mesh: &Mesh, c: Vec2, r: f32, z: f32, wall: f32) -> bool {
    let ok =
        |p: Vec2, need: f32| up_hit(mesh, p.extend(z + 1e-3)).is_some_and(|t| t + 1e-3 >= need);
    if !ok(c, r + wall) {
        return false;
    }
    for k in [0.5f32, 0.9] {
        for i in 0..8 {
            let a = std::f32::consts::TAU * i as f32 / 8.0;
            let p = c + Vec2::new(a.cos(), a.sin()) * r * k;
            if !ok(p, r * (1.0 - k) + wall) {
                return false;
            }
        }
    }
    true
}

/// The first crossing of the ray from `p` along `dir` with the closed loop
/// `l`.
fn ray_2d(p: Vec2, dir: Vec2, l: &[Vec2]) -> Option<f32> {
    let n = l.len();
    let mut best: Option<f32> = None;
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        let e = b - a;
        let den = dir.perp_dot(e);
        if den.abs() < 1e-12 {
            continue;
        }
        let w = a - p;
        let t = w.perp_dot(e) / den;
        let s = w.perp_dot(dir) / den;
        if t >= 0.0 && (0.0..=1.0).contains(&s) && best.is_none_or(|b| t < b) {
            best = Some(t);
        }
    }
    best
}

/// The corners of the cut for the rectangle `r`, with `d` added to its
/// half sizes. A rectangle that holds a round loop touches its corner
/// lines, and a slot ends on the outline of the space under the ceiling. A
/// face of a cut through these lines is not exactly on them: OpenSCAD then
/// leaves triangles with no width, and a move of the part on the plate can
/// open their edges. The cut keeps `CLEAR` from them.
fn cut_corners(r: &Rect, d: Vec2) -> Vec<Vec2> {
    Rect {
        half: r.half + d,
        ..*r
    }
    .corners()
}

/// The statement that cuts the prism of `poly` from `z0`, `h` high.
fn prism(poly: Vec<Vec2>, z0: f32, h: f32) -> String {
    format!(
        "translate([0, 0, {}]) linear_extrude(height = {}) {}",
        scad::num(z0),
        scad::num(h),
        scad::polygon(&[poly])
    )
}

/// The statement that cuts the prism of `poly` from `top` down, `h` high.
/// The top is the literal value `top`, so that a sacrificial layer that
/// starts at the same value is exactly coplanar with it. A sum of two
/// values can be different in the last bit (-1 + 1.2 is not 0.2), and
/// OpenSCAD then can leave a sheet with no thickness.
fn prism_down(poly: Vec<Vec2>, top: f32, h: f32) -> String {
    format!(
        "translate([0, 0, {}]) mirror([0, 0, 1]) linear_extrude(height = {}) {}",
        scad::exact(top),
        scad::num(h),
        scad::polygon(&[poly])
    )
}

/// The cone cut at the end of a blind hole: the hole outline `l` (center
/// `c`, radius `r`) at the ceiling `z`, to a point above it at 45 degrees.
/// The cut starts `EPS` below the ceiling and `EPS` smaller than the hole.
/// It does not touch the wall of the hole: it only goes through the
/// ceiling face, which keeps a ring of `2 EPS` (a step, not a bridge).
/// A cone that is exactly the hole outline at `z` goes through the edges
/// where the wall meets the ceiling. OpenSCAD then leaves triangles with
/// no width and edges with four faces.
fn cone(l: &[Vec2], c: Vec2, r: f32, z: f32) -> String {
    let base = r - EPS;
    let k = base / r;
    let pts: Vec<Vec2> = l.iter().map(|p| (*p - c) * k).collect();
    format!(
        "translate({}) linear_extrude(height = {}, scale = 0) {}",
        scad::v3(c.extend(z - EPS)),
        scad::num(base),
        scad::polygon(&[pts])
    )
}

/// A round hole in a ceiling that goes on above it.
struct Hole<'a> {
    outline: &'a [Vec2],
    /// The rectangle that holds the hole.
    rect: Rect,
}

/// Finds the bridged ceilings of `mesh` (print frame) and returns the fixes.
pub fn plan(mesh: &Mesh, s: &Settings, layers: Layers, limits: &Limits) -> Plan {
    let mut plan = Plan::default();
    let Some(b) = mesh.bounds() else {
        return plan;
    };
    let mut z_min = b.min.z + layers.first;
    if s.chamfer {
        let n = layers.count_to(s.chamfer_mm);
        if n > 0 {
            z_min = z_min.max(b.min.z + layers.top(n - 1));
        }
    }
    // A thin flat strip is a step, not a bridge (as in the Check).
    let step = 1.5 * layers.first.max(layers.height);
    for c in ceilings(mesh, z_min) {
        if c.strip_width() <= step {
            continue;
        }
        if fix(mesh, &c, s, layers, limits, b.max.z, &mut plan) {
            plan.fixed += 1;
        }
    }
    plan
}

/// Adds the fixes of the ceiling `c` to `plan`. Returns true when it
/// changes the part. `top` is the top of the part.
fn fix(
    mesh: &Mesh,
    c: &Ceiling,
    s: &Settings,
    layers: Layers,
    limits: &Limits,
    top: f32,
    plan: &mut Plan,
) -> bool {
    let h = layers.height;
    let round_outer = check::arc_points(&c.outer) > 0;
    let round_holes: Vec<&Vec<Vec2>> = c
        .holes
        .iter()
        .filter(|l| check::arc_points(l) > 0)
        .collect();
    if !round_outer && round_holes.is_empty() {
        return false;
    }
    let at = c.place();
    // A round loop in the ceiling with air above it is a hole that goes
    // on. With material above it, it is a post under the ceiling.
    let above = section(mesh, c.z + 0.5 * h);
    let holes: Vec<Hole> = round_holes
        .into_iter()
        .filter_map(|l| {
            let rect = holding_rect(l)?;
            (check::inside_loop(rect.c, l) && !check::inside(rect.c, &above))
                .then_some(Hole { outline: l, rect })
        })
        .collect();
    if !round_outer && holes.is_empty() {
        return false;
    }

    // c. A blind hole that goes up: a cone, when it fits.
    if round_outer
        && c.holes.is_empty()
        && let Some((cc, r)) = circle(&c.outer)
        && cone_fits(mesh, cc, r, c.z, limits.min_wall)
    {
        plan.cuts.push(cone(&c.outer, cc, r, c.z));
        return true;
    }

    // d. Too wide for a bridge: no fix.
    let span = check::min_rect(&c.outer).map_or(0.0, |r| r.width());
    if span > limits.bridge_mm {
        plan.skipped.push(format!(
            "Bridge at {at}: {span:.1} mm, longer than {} mm. No fix.",
            scad::num(limits.bridge_mm)
        ));
        return false;
    }

    let mut changed = false;
    // The ceiling height after the cut of case a, and the outline of the
    // space under the ceiling.
    let mut ceiling = c.z;
    let mut bound = c.outer.clone();

    // a. The last layer under a round outline gets straight edges.
    if round_outer && let Some(r) = holding_rect(&c.outer) {
        let below = section(mesh, c.z - 0.5 * h);
        match fits(&r, &below, c.inner_point(mesh), limits.min_wall) {
            Ok(()) => {
                bound = cut_corners(&r, Vec2::splat(CLEAR));
                plan.cuts
                    .push(prism_down(bound.clone(), c.z + EPS, h + EPS));
                ceiling = c.z + EPS;
                changed = true;
            }
            // An overhang of the outer shape: the Check lists it.
            Err(Misfit::Open) => {}
            Err(why) => plan.skipped.push(format!(
                "Bridge at {at}: no straight last layer, {}.",
                why.text(limits.min_wall)
            )),
        }
    }

    // b. Holes that go on above the ceiling.
    for hole in &holes {
        let p = hole.rect.c;
        let len = hole_length(mesh, p, ceiling, top);
        match s.hole_above {
            HoleAbove::Sacrificial => {
                if s.sacrificial_layers == 0 {
                    continue;
                }
                let thick = s.sacrificial_layers as f32 * h;
                if len < thick + h - 1e-3 {
                    plan.skipped.push(format!(
                        "Hole at {at}: {len:.2} mm above the bridge, too short for {} sacrificial layers.",
                        s.sacrificial_layers
                    ));
                    continue;
                }
                // The layers start exactly in the plane of the ceiling,
                // or of the cut of case a.
                plan.adds.push(format!(
                    "translate([0, 0, {}]) linear_extrude(height = {}) offset(delta = {}) {}",
                    scad::exact(ceiling),
                    scad::num(thick),
                    scad::num(EPS),
                    scad::polygon(&[hole.outline.to_vec()])
                ));
                changed = true;
            }
            HoleAbove::Stepped => {
                if len < 3.0 * h - 1e-3 {
                    plan.skipped.push(format!(
                        "Hole at {at}: {len:.2} mm above the bridge, too short for a stepped bridge."
                    ));
                    continue;
                }
                match stepped(mesh, c.z, h, hole, &bound, limits.min_wall) {
                    Ok((slot, square)) => {
                        // The slot ends just inside the space under the
                        // ceiling. Its sides are `CLEAR` out from the sides
                        // of the square.
                        let slot = cut_corners(&slot, Vec2::new(-CLEAR, 2.0 * CLEAR));
                        plan.cuts.push(prism(slot, c.z - EPS, h + EPS));
                        let square = cut_corners(&square, Vec2::splat(CLEAR));
                        plan.cuts.push(prism(square, c.z + h - EPS, h + EPS));
                        changed = true;
                    }
                    Err(why) => plan
                        .skipped
                        .push(format!("Hole at {at}: no stepped bridge, {why}.")),
                }
            }
        }
    }
    changed
}

/// The two layers of a stepped bridge over `hole` in the ceiling at `z`:
/// a slot as wide as the hole across the space `bound` under the ceiling,
/// then the square that holds the hole. The slot goes along the axis of
/// the shorter crossing.
fn stepped(
    mesh: &Mesh,
    z: f32,
    h: f32,
    hole: &Hole,
    bound: &[Vec2],
    wall: f32,
) -> Result<(Rect, Rect), String> {
    let sq = hole.rect;
    let mut best: Option<(f32, Rect)> = None;
    for (axis, across) in [(sq.u, sq.half.y), (sq.v(), sq.half.x)] {
        let (Some(t1), Some(t2)) = (ray_2d(sq.c, axis, bound), ray_2d(sq.c, -axis, bound)) else {
            continue;
        };
        let slot = Rect {
            c: sq.c + axis * (t1 - t2) * 0.5,
            u: axis,
            half: Vec2::new((t1 + t2) * 0.5, across),
        };
        if best.is_none_or(|(l, _)| t1 + t2 < l) {
            best = Some((t1 + t2, slot));
        }
    }
    let Some((_, slot)) = best else {
        return Err("the hole is not in the space under the bridge".into());
    };
    fits(&slot, &section(mesh, z + 0.5 * h), sq.c, wall).map_err(|m| m.text(wall))?;
    fits(&sq, &section(mesh, z + 1.5 * h), sq.c, wall).map_err(|m| m.text(wall))?;
    Ok((slot, sq))
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../../suite/inline/src/optimize/bridges.rs"]
mod tests;
