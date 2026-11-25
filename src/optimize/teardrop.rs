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

use super::fixes::Plan;
use super::{Layers, Limits, scad};
use crate::assembly::ray_triangle;
use crate::mesh::Mesh;
use glam::{Mat4, Vec2, Vec3};
use std::collections::HashMap;
use std::f32::consts::SQRT_2;

/// The largest angle between a hole axis and the bed plane, in degrees.
const MAX_TILT_DEG: f32 = 10.0;
/// The smallest and the largest hole diameter that gets a point, in mm.
pub(super) const MIN_D: f32 = 1.0;
pub(super) const MAX_D: f32 = 40.0;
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
pub(super) const OVERLAP: f32 = 0.02;
/// The positions along the hole for the wall check, as parts of its length.
const RAY_AT: [f32; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];

/// Which round surfaces `rounds_with` finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lean {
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
pub(super) fn hits(mesh: &Mesh, origin: Vec3, dir: Vec3) -> Vec<f32> {
    let mut t: Vec<f32> = (0..mesh.triangles.len())
        .filter_map(|i| ray_triangle(origin, dir, mesh.tri(i)))
        .filter(|&t| t > 1e-4)
        .collect();
    t.sort_by(f32::total_cmp);
    t.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    t
}

/// A simple union-find.
struct Sets(Vec<u32>);

impl Sets {
    fn new(n: usize) -> Sets {
        Sets((0..n as u32).collect())
    }

    fn find(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            let up = self.0[self.0[i as usize] as usize];
            self.0[i as usize] = up;
            i = up;
        }
        i
    }

    fn union(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a.max(b) as usize] = a.min(b);
        }
    }
}

/// An edge of the mesh between two faces of a possible round surface.
struct Line {
    tris: [u32; 2],
    /// One end of the edge.
    v: u32,
    dir: Vec3,
}

/// A flat face of the mesh: triangles that touch and are coplanar.
struct Patch {
    tris: Vec<u32>,
    normal: Vec3,
    area: f32,
}

/// One group of faces with a circle fit, before the groups of the same
/// hole join.
struct Piece {
    center: Vec2,
    r: f32,
    t0: f32,
    t1: f32,
    /// Face area that points to the center, and away from it.
    inward: f32,
    outward: f32,
    /// The faces on the circle, as absolute 2D segments.
    segments: Vec<(Vec2, Vec2)>,
}

/// Finds the round surfaces (holes and pins) of `mesh` with an axis near
/// the bed plane.
pub fn rounds(mesh: &Mesh) -> Vec<Round> {
    rounds_with(mesh, Lean::Flat)
}

/// Finds the round surfaces (holes and pins) of `mesh` with an axis near
/// the z axis. The axis points up.
pub fn upright_rounds(mesh: &Mesh) -> Vec<Round> {
    rounds_with(mesh, Lean::Upright)
}

fn rounds_with(mesh: &Mesh, lean: Lean) -> Vec<Round> {
    let n = mesh.triangles.len();
    let normals: Vec<Vec3> = (0..n).map(|i| mesh.normal(i)).collect();

    // Edge (low vertex, high vertex) -> the first two triangles on it and
    // the number of triangles on it.
    let mut edges: HashMap<(u32, u32), (u32, u32, u32)> = HashMap::with_capacity(n * 3 / 2);
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let e = edges
                .entry((a.min(b), a.max(b)))
                .or_insert((i as u32, u32::MAX, 0));
            if e.2 == 1 {
                e.1 = i as u32;
            }
            e.2 += 1;
        }
    }
    // Only edges with two faces, in a fixed order.
    let mut pairs: Vec<((u32, u32), (u32, u32))> = edges
        .into_iter()
        .filter(|e| e.1.2 == 2)
        .map(|(k, e)| (k, (e.0, e.1)))
        .collect();
    pairs.sort_unstable();

    let cos_turn = MAX_TURN_DEG.to_radians().cos();
    let max_dz = (MAX_TILT_DEG + 0.5).to_radians().sin();
    let min_dz = (MAX_TILT_DEG + 0.5).to_radians().cos();
    let mut flat = Sets::new(n);
    let mut lines = Vec::new();
    for (key, (ta, tb)) in pairs {
        let (na, nb) = (normals[ta as usize], normals[tb as usize]);
        if na == Vec3::ZERO || nb == Vec3::ZERO {
            continue;
        }
        let cos = na.dot(nb);
        if cos > COPLANAR {
            flat.union(ta, tb);
            continue;
        }
        if cos < cos_turn {
            continue;
        }
        let e = mesh.vertices[key.1 as usize] - mesh.vertices[key.0 as usize];
        let len = e.length();
        let dz = (e.z / len.max(1e-9)).abs();
        let off = match lean {
            Lean::Flat => dz > max_dz,
            Lean::Upright => dz < min_dz,
        };
        if len < 1e-3 || off {
            continue;
        }
        lines.push(Line {
            tris: [ta, tb],
            v: key.0,
            dir: e / len,
        });
    }

    // The flat patches.
    let mut patch_of = vec![u32::MAX; n];
    let mut patches: Vec<Patch> = Vec::new();
    let mut index: HashMap<u32, u32> = HashMap::new();
    for t in 0..n as u32 {
        let root = flat.find(t);
        let p = *index.entry(root).or_insert_with(|| {
            patches.push(Patch {
                tris: Vec::new(),
                normal: normals[root as usize],
                area: 0.0,
            });
            (patches.len() - 1) as u32
        });
        patch_of[t as usize] = p;
        patches[p as usize].tris.push(t);
        patches[p as usize].area += super::tri_area(mesh, t as usize);
    }

    let dirs: Vec<Vec3> = lines.iter().map(|l| l.dir).collect();
    let group = group_directions(&dirs, SAME_DIR_DEG);
    let mut by_group: Vec<Vec<usize>> = Vec::new();
    for (i, &g) in group.iter().enumerate() {
        if g >= by_group.len() {
            by_group.resize(g + 1, Vec::new());
        }
        by_group[g].push(i);
    }

    let mut out = Vec::new();
    for members in by_group {
        if members.len() < MIN_CORNERS {
            continue;
        }
        let rep = lines[members[0]].dir;
        let sum: Vec3 = members
            .iter()
            .map(|&i| {
                let d = lines[i].dir;
                if d.dot(rep) < 0.0 { -d } else { d }
            })
            .sum();
        let axis = sum.normalize();
        let tilt = MAX_TILT_DEG.to_radians();
        let (axis, up) = match lean {
            Lean::Flat if axis.z.abs() > tilt.sin() => continue,
            Lean::Flat => (axis, (Vec3::Z - axis * axis.z).normalize()),
            Lean::Upright if axis.z.abs() < tilt.cos() => continue,
            Lean::Upright => {
                let axis = if axis.z < 0.0 { -axis } else { axis };
                (axis, (Vec3::Y - axis * axis.y).normalize())
            }
        };
        let side = up.cross(axis);
        let to2d = |p: Vec3| Vec2::new(p.dot(side), p.dot(up));

        // Join the patches over the lines of this direction. `local` gives
        // the patches on these lines the numbers 0, 1, 2 and so on.
        let mut local: HashMap<u32, u32> = HashMap::new();
        for &i in &members {
            for t in lines[i].tris {
                let next = local.len() as u32;
                local.entry(patch_of[t as usize]).or_insert(next);
            }
        }
        let mut sets = Sets::new(local.len());
        let local_of = |i: usize| lines[i].tris.map(|t| local[&patch_of[t as usize]]);
        for &i in &members {
            let [a, b] = local_of(i);
            sets.union(a, b);
        }
        let mut comps: HashMap<u32, Vec<usize>> = HashMap::new();
        for &i in &members {
            let root = sets.find(local_of(i)[0]);
            comps.entry(root).or_default().push(i);
        }
        let mut comps: Vec<Vec<usize>> = comps.into_values().collect();
        comps.sort_unstable();

        let mut parts: Vec<Piece> = Vec::new();
        for comp in comps {
            let mut points: Vec<Vec2> = Vec::new();
            for &i in &comp {
                let p = to2d(mesh.vertices[lines[i].v as usize]);
                if points.iter().all(|q| q.distance(p) > 1e-4) {
                    points.push(p);
                }
            }
            if points.len() < MIN_CORNERS {
                continue;
            }
            let Some((center, r)) = fit_robust(&points) else {
                continue;
            };
            let tol = fit_tol(r);
            let mut ids: Vec<u32> = comp
                .iter()
                .flat_map(|&i| lines[i].tris.map(|t| patch_of[t as usize]))
                .collect();
            ids.sort_unstable();
            ids.dedup();
            let mut part = Piece {
                center,
                r,
                t0: f32::MAX,
                t1: f32::MIN,
                inward: 0.0,
                outward: 0.0,
                segments: Vec::new(),
            };
            for id in ids {
                let patch = &patches[id as usize];
                let n2 = to2d(patch.normal);
                if n2.length() < 0.5 {
                    continue;
                }
                // The patch is a line in the plane: find its two ends.
                let along = n2.perp().normalize();
                let (mut lo, mut hi) = ((f32::MAX, Vec2::ZERO), (f32::MIN, Vec2::ZERO));
                let (mut t0, mut t1) = (f32::MAX, f32::MIN);
                for &t in &patch.tris {
                    for v in mesh.tri(t as usize) {
                        let p = to2d(v);
                        let s = p.dot(along);
                        if s < lo.0 {
                            lo = (s, p);
                        }
                        if s > hi.0 {
                            hi = (s, p);
                        }
                        let ax = v.dot(axis);
                        t0 = t0.min(ax);
                        t1 = t1.max(ax);
                    }
                }
                let on = |p: Vec2| (p.distance(center) - r).abs() <= tol;
                if !on(lo.1) || !on(hi.1) || lo.1.distance(hi.1) < 1e-4 {
                    continue;
                }
                let mid = (lo.1 + hi.1) * 0.5;
                if n2.dot(center - mid) > 0.0 {
                    part.inward += patch.area;
                } else {
                    part.outward += patch.area;
                }
                part.segments.push((lo.1, hi.1));
                part.t0 = part.t0.min(t0);
                part.t1 = part.t1.max(t1);
            }
            if !part.segments.is_empty() {
                parts.push(part);
            }
        }

        // Groups on the same circle with overlapping extents are one
        // surface (for example a hole that a slot cuts in two).
        let mut join = Sets::new(parts.len());
        for i in 0..parts.len() {
            for j in i + 1..parts.len() {
                let (a, b) = (&parts[i], &parts[j]);
                let tol = 2.0 * fit_tol(a.r.max(b.r));
                if a.center.distance(b.center) <= tol
                    && (a.r - b.r).abs() <= tol
                    && a.t0 <= b.t1 + 0.05
                    && b.t0 <= a.t1 + 0.05
                {
                    join.union(i as u32, j as u32);
                }
            }
        }
        let mut merged: Vec<Option<Piece>> = Vec::new();
        merged.resize_with(parts.len(), || None);
        for (i, p) in parts.into_iter().enumerate() {
            let root = join.find(i as u32) as usize;
            match &mut merged[root] {
                None => merged[root] = Some(p),
                Some(m) => {
                    m.t0 = m.t0.min(p.t0);
                    m.t1 = m.t1.max(p.t1);
                    m.inward += p.inward;
                    m.outward += p.outward;
                    m.segments.extend(p.segments);
                }
            }
        }
        for p in merged.into_iter().flatten() {
            let total = p.inward + p.outward;
            let hole = if p.inward >= 0.9 * total {
                true
            } else if p.outward >= 0.9 * total {
                false
            } else {
                // Faces in both directions: not a plain hole or pin.
                continue;
            };
            out.push(Round {
                axis,
                up,
                side,
                center: p.center,
                r: p.r,
                t0: p.t0,
                t1: p.t1,
                hole,
                segments: p
                    .segments
                    .iter()
                    .map(|&(a, b)| (a - p.center, b - p.center))
                    .collect(),
            });
        }
    }
    out.sort_by(|a, b| {
        let (pa, pb) = (a.at(a.t0), b.at(b.t0));
        (pa.z, pa.x, pa.y, a.r)
            .partial_cmp(&(pb.z, pb.x, pb.y, b.r))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// Groups unit vectors by direction. A vector and its opposite have the
/// same direction. Returns the group number of each vector.
fn group_directions(dirs: &[Vec3], max_deg: f32) -> Vec<usize> {
    // The bins are larger than the angle, so a match is in a bin next to
    // the bin of the vector.
    const BIN: f32 = 0.01;
    let cos = max_deg.to_radians().cos();
    let key = |v: Vec3| (v / BIN).floor().as_ivec3().to_array();
    let mut bins: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    let mut reps: Vec<Vec3> = Vec::new();
    let mut out = Vec::with_capacity(dirs.len());
    for &d in dirs {
        let k = key(d);
        let mut found = None;
        'search: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = bins.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else {
                        continue;
                    };
                    if let Some(&g) = list.iter().find(|&&g| reps[g].dot(d).abs() >= cos) {
                        found = Some(g);
                        break 'search;
                    }
                }
            }
        }
        let g = found.unwrap_or_else(|| {
            reps.push(d);
            reps.len() - 1
        });
        for kk in [k, key(-d)] {
            let list = bins.entry(kk).or_default();
            if !list.contains(&g) {
                list.push(g);
            }
        }
        out.push(g);
    }
    out
}

/// The largest distance (mm) of a corner line from the fitted circle.
fn fit_tol(r: f32) -> f32 {
    0.002 * r + 0.003
}

/// Fits a circle to `pts`. When some points are not on one circle (for
/// example the corners of a slot that joins a hole), it keeps the circle
/// through three of the points that has the most points on it. At least
/// 70 % of the points must be on the circle. Returns the center and the
/// radius.
fn fit_robust(pts: &[Vec2]) -> Option<(Vec2, f32)> {
    let on = |c: Vec2, r: f32| -> Vec<Vec2> {
        let tol = fit_tol(r);
        pts.iter()
            .copied()
            .filter(|p| (p.distance(c) - r).abs() <= tol)
            .collect()
    };
    let n = pts.len();
    if let Some((c, r)) = fit_circle(pts)
        && on(c, r).len() == n
    {
        return Some((c, r));
    }
    let need = MIN_CORNERS.max((n * 7).div_ceil(10));
    let mut best: Vec<Vec2> = Vec::new();
    let mut tries = 0;
    'search: for step in 1..n.div_ceil(3).max(2) {
        for i in 0..n {
            let (j, k) = ((i + step) % n, (i + 2 * step) % n);
            if j == i || k == i || k == j {
                continue;
            }
            tries += 1;
            if tries > 600 {
                break 'search;
            }
            if let Some((c, r)) = fit_circle(&[pts[i], pts[j], pts[k]]) {
                let set = on(c, r);
                if set.len() > best.len() {
                    best = set;
                }
            }
        }
    }
    if best.len() < need {
        return None;
    }
    let (c, r) = fit_circle(&best)?;
    let tol = fit_tol(r);
    best.iter()
        .all(|p| (p.distance(c) - r).abs() <= tol)
        .then_some((c, r))
}

/// The least squares circle through `pts` (the Kasa method): the center
/// and the radius.
fn fit_circle(pts: &[Vec2]) -> Option<(Vec2, f32)> {
    if pts.len() < 3 {
        return None;
    }
    let n = pts.len() as f64;
    let (mx, my) = pts.iter().fold((0.0, 0.0), |(x, y), p| {
        (x + p.x as f64 / n, y + p.y as f64 / n)
    });
    // Sums for the normal equations of x² + y² + D x + E y + F = 0.
    let (mut sxx, mut sxy, mut syy, mut sx, mut sy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut sxz, mut syz, mut sz) = (0.0, 0.0, 0.0);
    for p in pts {
        let (x, y) = (p.x as f64 - mx, p.y as f64 - my);
        let z = x * x + y * y;
        sxx += x * x;
        sxy += x * y;
        syy += y * y;
        sx += x;
        sy += y;
        sxz += x * z;
        syz += y * z;
        sz += z;
    }
    let a = [[sxx, sxy, sx], [sxy, syy, sy], [sx, sy, n]];
    let b = [-sxz, -syz, -sz];
    let det = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d0 = det(a);
    if d0.abs() < 1e-12 {
        return None;
    }
    // Cramer's rule.
    let col = |k: usize| {
        let mut m = a;
        for (row, v) in m.iter_mut().zip(b) {
            row[k] = v;
        }
        det(m) / d0
    };
    let (dd, ee, ff) = (col(0), col(1), col(2));
    let (cx, cy) = (-dd / 2.0, -ee / 2.0);
    let r2 = cx * cx + cy * cy - ff;
    if r2 <= 0.0 || !r2.is_finite() {
        return None;
    }
    Some((
        Vec2::new((cx + mx) as f32, (cy + my) as f32),
        r2.sqrt() as f32,
    ))
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/optimize/teardrop.rs"]
mod tests;

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/optimize/teardrop/openscad_tests.rs"]
mod openscad_tests;
