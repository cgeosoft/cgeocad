//! Orientation (feature 2 of `docs/optimize-tab.md`): the rotation that
//! puts a part on the bed.
//!
//! `auto_down` finds the best face for the bed. The method follows the auto
//! orient of Tweaker-3 and OrcaSlicer (see "Prior art" in the design
//! document): the faces of the convex hull are the candidates, and a cost
//! from overhang, bed contact and height selects one. The code is our own.

use super::{Area, Limits};
use crate::mesh::Mesh;
use glam::{DMat3, DQuat, DVec2, DVec3, Mat4, Vec3};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI};

mod hull;
use hull::*;

/// How a part lies on the bed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    /// The model rotation.
    Model,
    /// The best face, found by `auto_down`. The default: a model gives
    /// the parts in their position in use, not in print position.
    Auto,
    /// The user selected a face: this direction of the model points down.
    Face(Vec3),
}

/// The orientation of one part: the choice and quarter turns about z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orientation {
    pub choice: Choice,
    pub quarter_turns: u8,
}

impl Default for Orientation {
    fn default() -> Self {
        Orientation {
            choice: Choice::Auto,
            quarter_turns: 0,
        }
    }
}

/// Points and triangles nearer to the bed than this (mm) touch the bed.
const BED_TOL: f64 = 0.05;
/// A hull face with a smaller area (mm²) is not a candidate, unless no
/// other face is left.
const MIN_FACE_AREA: f64 = 5.0;
/// A contact polygon with a smaller area (mm²) is a point or a line: the
/// part does not stand on it.
const MIN_CONTACT: f64 = 1e-3;
/// The largest number of hull faces that `auto_down` measures. The largest
/// faces go first.
const MAX_CANDIDATES: usize = 64;
/// cos(5 degrees). A triangle with a normal nearer to -z than 5 degrees is
/// flat: on the bed it is contact area, above the bed it is a ceiling.
const FLAT_COS: f64 = 0.996_194_698;
/// cos(0.5 degrees). Hull facets with normals nearer than this join into
/// one face, when their corners are also near the plane (`MERGE_DIST`).
const MERGE_COS: f64 = 0.999_961_923;
/// The largest distance (mm) of a corner from the plane of a hull face.
const MERGE_DIST: f64 = 0.01;
/// cos(1 degree). `face_normal` joins triangles with normals nearer than
/// this, when their corners are also near the plane (`FACE_DIST`).
const FACE_COS: f64 = 0.999_847_695;
/// The largest distance (mm) of a corner from the plane of a picked face.
const FACE_DIST: f64 = 0.01;

// Weights of the cost terms. The terms are normalized: areas by the total
// surface area, the height by the largest size of the bounding box.
const W_OVERHANG: f64 = 1.0;
/// A flat ceiling prints as a bridge, so it counts less than an overhang.
const W_CEILING: f64 = 0.3;
const W_CONTACT: f64 = 1.0;
const W_HEIGHT: f64 = 0.25;
/// Auto keeps the model orientation when its cost is not more than this
/// fraction above the best cost.
const KEEP_MODEL: f64 = 0.05;

/// The direction of the model frame that must point down for the best
/// print. Returns exactly -z when the model orientation is good: its cost
/// is near the best cost and the part stands on its bed face.
pub fn auto_down(mesh: &Mesh, limits: &Limits) -> Vec3 {
    let prep = Prep::new(mesh);
    if prep.total <= 0.0 || prep.size <= 0.0 {
        return Vec3::NEG_Z;
    }
    let com = prep.center_of_mass();
    let sin_over = (limits.overhang_deg as f64).to_radians().sin();

    // The model orientation is a candidate when the part stands on the
    // points at the bottom.
    let model = DVec3::NEG_Z;
    let lowest = prep.pts.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
    let bottom = prep.pts.iter().copied().filter(|p| p.z <= lowest + BED_TOL);
    let (_, model_ok) = support(bottom, model, com);

    // The faces of the convex hull. The part falls over from a face when
    // the center of mass is not above it.
    let faces = hull_faces(&prep, com);
    let stable: Vec<&HullFace> = faces.iter().filter(|f| f.stable).collect();
    let mut cands: Vec<&HullFace> = stable
        .iter()
        .copied()
        .filter(|f| f.area >= MIN_FACE_AREA)
        .collect();
    if cands.is_empty() {
        cands = stable;
    }
    cands.sort_by(|a, b| b.area.total_cmp(&a.area));
    cands.truncate(MAX_CANDIDATES);

    let mut heights = Vec::new();
    let mut best: Option<(f64, DVec3)> = None;
    for f in &cands {
        if model_ok && f.down.dot(model) >= MERGE_COS {
            // This face is the bed face of the model orientation.
            continue;
        }
        let cost = prep.cost(f.down, sin_over, &mut heights);
        if best.is_none_or(|(b, _)| cost < b) {
            best = Some((cost, f.down));
        }
    }
    if model_ok {
        let cost = prep.cost(model, sin_over, &mut heights);
        match best {
            Some((b, _)) if cost > b * (1.0 + KEEP_MODEL) => {}
            _ => return Vec3::NEG_Z,
        }
    }
    best.map_or(Vec3::NEG_Z, |(_, d)| snap(d))
}

/// A rotation that turns `down` to -z. The rotation is the shortest arc,
/// so -z gives the identity, and +z gives a half turn about x.
pub fn rotation_down(down: Vec3) -> Mat4 {
    let d = down.as_dvec3().normalize_or_zero();
    if d == DVec3::ZERO {
        return Mat4::IDENTITY;
    }
    let axis = d.cross(DVec3::NEG_Z);
    let q = if axis.length_squared() < 1e-24 && d.z > 0.0 {
        DQuat::from_xyzw(1.0, 0.0, 0.0, 0.0)
    } else {
        DQuat::from_xyzw(axis.x, axis.y, axis.z, 1.0 - d.z).normalize()
    };
    clean_mat4(DMat3::from_quat(q))
}

/// The matrix that takes `mesh` from the model frame to the print frame.
///
/// 1. `Model` keeps the model rotation. `Auto` turns the direction of
///    `auto_down` down, `Face(d)` turns `d` down. For `Auto` and `Face`,
///    a turn about z then puts the long side of the smallest bounding
///    rectangle of the footprint along the long axis of `area`.
/// 2. The quarter turns about z.
/// 3. The lowest point goes to z = 0 and the footprint center to x = y = 0.
pub fn matrix(mesh: &Mesh, o: &Orientation, area: &Area, limits: &Limits) -> Mat4 {
    let down = match o.choice {
        Choice::Model => None,
        Choice::Auto => Some(auto_down(mesh, limits)),
        Choice::Face(d) => Some(d),
    };
    let mut r = Mat4::IDENTITY;
    if let Some(d) = down {
        r = rotation_down(d);
        let foot: Vec<DVec2> = mesh
            .vertices
            .iter()
            .map(|v| r.transform_point3(*v).as_dvec3().truncate())
            .collect();
        r = rotation_z(long_side_turn(&foot, area.w >= area.d)) * r;
    }
    r = rotation_z(FRAC_PI_2 * (o.quarter_turns % 4) as f64) * r;
    let moved = super::transformed(mesh, r);
    super::rest_on_bed(&moved) * r
}

/// True when `print_mesh` (print frame) fits the print area: the footprint
/// fits `area.w` x `area.d` as it is or turned by 90 degrees, and the
/// height is not more than `area.h`.
pub fn fits(print_mesh: &Mesh, area: &Area) -> bool {
    const EPS: f32 = 1e-3;
    let Some(b) = print_mesh.bounds() else {
        return true;
    };
    let s = b.size();
    let flat = (s.x <= area.w + EPS && s.y <= area.d + EPS)
        || (s.x <= area.d + EPS && s.y <= area.w + EPS);
    flat && s.z <= area.h + EPS
}

/// The outward normal of the flat face that contains triangle `tri`. The
/// face is the connected set of triangles in the same plane (in a small
/// tolerance). The result is their normal, weighted by area, so a click on
/// one triangle of a flat face gives the normal of the face. Returns -z for
/// a triangle that does not exist or has no area.
pub fn face_normal(mesh: &Mesh, tri: usize) -> Vec3 {
    if tri >= mesh.triangles.len() {
        return Vec3::NEG_Z;
    }
    let prep = Prep::new(mesh);
    if prep.areas[tri] <= 0.0 {
        return Vec3::NEG_Z;
    }
    let mut edges: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (i, t) in prep.tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    // The first pass uses the plane of the picked triangle. A thin triangle
    // can have a less accurate normal, so the second pass uses the mean
    // plane of the first pass.
    let n0 = prep.normals[tri];
    let d0 = n0.dot(prep.pts[prep.tris[tri][0]]);
    let first = prep.flat_region(&edges, tri, n0, d0);
    let (n1, c1) = prep.mean_plane(&first);
    let second = prep.flat_region(&edges, tri, n1, n1.dot(c1));
    let (n2, _) = prep.mean_plane(&second);
    snap(n2)
}

/// The mesh data that this module measures, in f64.
struct Prep {
    pub(super) pts: Vec<DVec3>,
    tris: Vec<[usize; 3]>,
    /// Unit normal of each triangle (zero when it has no area).
    normals: Vec<DVec3>,
    areas: Vec<f64>,
    /// Total surface area.
    total: f64,
    /// Largest size of the bounding box.
    size: f64,
}

impl Prep {
    fn new(mesh: &Mesh) -> Prep {
        let pts: Vec<DVec3> = mesh.vertices.iter().map(|v| v.as_dvec3()).collect();
        let tris: Vec<[usize; 3]> = mesh
            .triangles
            .iter()
            .map(|t| t.map(|i| i as usize))
            .collect();
        let mut normals = Vec::with_capacity(tris.len());
        let mut areas = Vec::with_capacity(tris.len());
        for t in &tris {
            let [a, b, c] = t.map(|i| pts[i]);
            let n = (b - a).cross(c - a);
            let len = n.length();
            areas.push(len * 0.5);
            normals.push(if len > 0.0 { n / len } else { DVec3::ZERO });
        }
        let total = areas.iter().sum();
        let size = bounds(&pts).map_or(0.0, |(lo, hi)| (hi - lo).max_element());
        Prep {
            pts,
            tris,
            normals,
            areas,
            total,
            size,
        }
    }

    /// The center of mass of the solid (uniform density). For a mesh with
    /// no volume, the center of its surface.
    fn center_of_mass(&self) -> DVec3 {
        let Some((lo, hi)) = bounds(&self.pts) else {
            return DVec3::ZERO;
        };
        let o = (lo + hi) * 0.5;
        let mut vol = 0.0;
        let mut sum = DVec3::ZERO;
        for t in &self.tris {
            let [a, b, c] = t.map(|i| self.pts[i] - o);
            let det = a.dot(b.cross(c));
            vol += det;
            sum += (a + b + c) * det;
        }
        if vol.abs() > 1e-9 * self.size.powi(3) {
            return o + sum / (4.0 * vol);
        }
        if self.total <= 0.0 {
            return o;
        }
        let mut s = DVec3::ZERO;
        for (i, t) in self.tris.iter().enumerate() {
            let [a, b, c] = t.map(|i| self.pts[i]);
            s += (a + b + c) / 3.0 * self.areas[i];
        }
        s / self.total
    }

    /// The cost of the print with `down` turned to -z. Lower is better.
    /// The value is not negative. `heights` is a buffer.
    fn cost(&self, down: DVec3, sin_over: f64, heights: &mut Vec<f64>) -> f64 {
        let up = -down;
        heights.clear();
        heights.extend(self.pts.iter().map(|p| up.dot(*p)));
        let lo = heights.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mut overhang = 0.0;
        let mut contact = 0.0;
        for (i, t) in self.tris.iter().enumerate() {
            let nz = up.dot(self.normals[i]);
            let top = heights[t[0]].max(heights[t[1]]).max(heights[t[2]]) - lo;
            if top <= BED_TOL {
                if nz < -FLAT_COS {
                    contact += self.areas[i];
                }
            } else if nz < -sin_over {
                let w = if nz < -FLAT_COS { W_CEILING } else { 1.0 };
                overhang += w * self.areas[i];
            }
        }
        W_OVERHANG * overhang / self.total
            + W_CONTACT * (0.5 - contact / self.total).max(0.0)
            + W_HEIGHT * (hi - lo) / self.size
    }

    /// The triangles connected to `seed` (through edges) that lie in the
    /// plane `n · p = d`, with a normal near `n`.
    fn flat_region(
        &self,
        edges: &HashMap<(usize, usize), Vec<usize>>,
        seed: usize,
        n: DVec3,
        d: f64,
    ) -> Vec<usize> {
        let in_plane = |t: usize| {
            self.tris[t]
                .iter()
                .all(|&v| (n.dot(self.pts[v]) - d).abs() <= FACE_DIST)
                && (self.areas[t] <= 0.0 || self.normals[t].dot(n) >= FACE_COS)
        };
        let mut seen = vec![false; self.tris.len()];
        seen[seed] = true;
        let mut out = vec![seed];
        let mut next = 0;
        while next < out.len() {
            let t = self.tris[out[next]];
            next += 1;
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                for &g in &edges[&(a.min(b), a.max(b))] {
                    if !seen[g] && in_plane(g) {
                        seen[g] = true;
                        out.push(g);
                    }
                }
            }
        }
        // A fixed order gives the same sums for each pick on the face.
        out.sort_unstable();
        out
    }

    /// The normal (weighted by area) and the center of the triangles `tris`.
    fn mean_plane(&self, tris: &[usize]) -> (DVec3, DVec3) {
        let mut n = DVec3::ZERO;
        let mut c = DVec3::ZERO;
        let mut area = 0.0;
        for &t in tris {
            let a = self.areas[t];
            n += self.normals[t] * a;
            c += self.tris[t].iter().map(|&v| self.pts[v]).sum::<DVec3>() / 3.0 * a;
            area += a;
        }
        (n.normalize_or_zero(), if area > 0.0 { c / area } else { c })
    }
}

/// The smallest and the largest corner of `pts`.
fn bounds(pts: &[DVec3]) -> Option<(DVec3, DVec3)> {
    let first = *pts.first()?;
    Some(
        pts.iter()
            .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))),
    )
}

/// `d` as a unit f32 vector. Very small components become zero, so that a
/// face normal along an axis gives a clean axis.
fn snap(d: DVec3) -> Vec3 {
    let c = |v: f64| if v.abs() < 1e-9 { 0.0 } else { v };
    let s = DVec3::new(c(d.x), c(d.y), c(d.z)).normalize_or_zero();
    if s == DVec3::ZERO {
        Vec3::NEG_Z
    } else {
        s.as_vec3()
    }
}

/// `m` as a Mat4. Values very near -1, 0 or 1 become exact.
fn clean_mat4(m: DMat3) -> Mat4 {
    let clean = |v: f64| {
        [-1.0, 0.0, 1.0]
            .into_iter()
            .find(|t| (v - t).abs() < 1e-12)
            .unwrap_or(v)
    };
    let cols = m.to_cols_array().map(clean);
    Mat4::from_mat3(DMat3::from_cols_array(&cols).as_mat3())
}

/// A turn by `angle` (radians) about z. Quarter turns are exact.
fn rotation_z(angle: f64) -> Mat4 {
    clean_mat4(DMat3::from_rotation_z(angle))
}

/// The turn about z (radians, more than -90 and not more than 90 degrees)
/// that puts the long side of the smallest bounding rectangle of `pts`
/// along x (`along_x`) or y. The rectangle comes from the edges of the
/// convex hull (rotating calipers). When two rectangles are equal, the
/// smaller turn wins.
fn long_side_turn(pts: &[DVec2], along_x: bool) -> f64 {
    let target = if along_x { 0.0 } else { FRAC_PI_2 };
    let hull = hull2(pts.to_vec());
    match hull.len() {
        0 | 1 => return 0.0,
        2 => {
            let e = hull[1] - hull[0];
            return reduce_turn(target - e.y.atan2(e.x));
        }
        _ => {}
    }
    let mut options: Vec<(f64, f64)> = Vec::new();
    for i in 0..hull.len() {
        let e = (hull[(i + 1) % hull.len()] - hull[i]).normalize_or_zero();
        if e == DVec2::ZERO {
            continue;
        }
        let p = e.perp();
        let (mut lo_e, mut hi_e, mut lo_p, mut hi_p) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for q in &hull {
            let (a, b) = (q.dot(e), q.dot(p));
            lo_e = lo_e.min(a);
            hi_e = hi_e.max(a);
            lo_p = lo_p.min(b);
            hi_p = hi_p.max(b);
        }
        let (len_e, len_p) = (hi_e - lo_e, hi_p - lo_p);
        let area = len_e * len_p;
        let angle = e.y.atan2(e.x);
        if len_e >= len_p * (1.0 - 1e-9) {
            options.push((area, reduce_turn(target - angle)));
        }
        if len_p >= len_e * (1.0 - 1e-9) {
            options.push((area, reduce_turn(target - angle - FRAC_PI_2)));
        }
    }
    let min = options.iter().map(|o| o.0).fold(f64::INFINITY, f64::min);
    options
        .iter()
        .filter(|o| o.0 <= min * (1.0 + 1e-9) + 1e-12)
        .map(|o| o.1)
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        .unwrap_or(0.0)
}

/// `a` (radians) moved into the range (-90, 90] degrees by half turns.
/// Values very near 0 or 90 degrees become exact.
fn reduce_turn(a: f64) -> f64 {
    let mut t = a.rem_euclid(PI);
    if t > FRAC_PI_2 + 1e-12 {
        t -= PI;
    }
    if t.abs() < 1e-12 {
        0.0
    } else if (t - FRAC_PI_2).abs() < 1e-12 {
        FRAC_PI_2
    } else {
        t
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/optimize/orient/shapes.rs"]
pub(super) mod shapes;

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/optimize/orient.rs"]
mod tests;
