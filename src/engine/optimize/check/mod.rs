//! The Check card (port of `overhang.py` from scad-models): the problems
//! that stay in a part in print frame after the fixes.
//!
//! The check looks at three things:
//!
//! - Down-facing regions above the bed that are steeper than the overhang
//!   limit. A flat region is a bridge. A bridge is a problem when it is
//!   longer than the bridge limit or when its outline has arcs. A sloped
//!   region is an overhang.
//! - Walls that are thinner than the line width.
//! - Small bed islands (see `brim.rs`).
//! - The fit in the print area.
//!
//! This module also has the outline and 2D helpers that `bridges.rs` and
//! `brim.rs` use.

use super::{Area, Layers, Limits, brim, tri_area};
use crate::assembly::ray_triangle;
use crate::mesh::{Bounds, Mesh};
use glam::{Vec2, Vec3};
use std::collections::{HashMap, HashSet};

mod groups;
pub use groups::*;

/// The kind of a problem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Down-facing faces steeper than the overhang limit, not a bridge.
    Overhang,
    /// A bridge longer than the bridge limit.
    LongBridge,
    /// A wall thinner than one printed line.
    ThinWall,
    /// A bridge with a round outline (an arc in the air).
    Arc,
    /// A small bed island without a brim.
    SmallIsland,
    /// The part does not fit the print area.
    TooLarge,
}

impl Kind {
    /// The order in the Check card: the largest problem first.
    fn rank(self) -> u8 {
        match self {
            Kind::TooLarge => 0,
            Kind::LongBridge => 1,
            Kind::Overhang => 2,
            Kind::ThinWall => 3,
            Kind::Arc => 4,
            Kind::SmallIsland => 5,
        }
    }
}

/// One problem of a part.
#[derive(Clone, Debug)]
pub struct Issue {
    pub kind: Kind,
    /// The triangles of the place, for the 3D view.
    pub tris: Vec<u32>,
    /// Area of the place in mm² (0 when it does not apply).
    pub area: f32,
    /// Short text for the Check card.
    pub text: String,
}

/// Regions smaller than this (mm²) are mesh slivers. The check does not
/// list them (`overhang.py`).
pub const SLIVER_MM2: f32 = 0.5;
/// A bed island thinner than this (mm) is a mesh sliver: no printer makes
/// a line so thin.
const SLIVER_MM: f32 = 0.1;
/// A face with a normal z below this is flat in the check: within about
/// 8 degrees of horizontal (`overhang.py`).
const FLAT_NZ: f32 = -0.99;
/// A face with a normal z below this is level: within about 1 degree of
/// horizontal. Bed chamfer steps and bridged ceilings are level.
pub(crate) const LEVEL_NZ: f32 = -0.99985;
/// A down-facing face must be this far above the lowest point (mm).
const ABOVE_BED: f32 = 0.05;
/// Two flat faces are coplanar when their heights are this near (mm).
const SAME_Z: f32 = 1e-3;
/// Vertices on the same point of a grid of this size (mm) are one vertex
/// in an outline (`overhang.py`). Gaps and slivers of a boolean result then
/// do not make outline points.
const WELD: f32 = 1e-3;
/// An outline point is on an arc when the outline turns by more than
/// `ARC_MIN` and less than `ARC_MAX` degrees there (`overhang.py`).
const ARC_MIN: f32 = 0.5;
const ARC_MAX: f32 = 40.0;
/// A face with a normal z between `-WALL_NZ` and `WALL_NZ` is a wall face
/// in the thin wall check: within 30 degrees of vertical.
const WALL_NZ: f32 = 0.5;
/// The two faces of a wall have opposite normals within about 25 degrees:
/// the dot product of the normals is below this. The sharp edge of a
/// chamfer or a wedge fails this test.
const WALL_OPPOSITE: f32 = -0.906;
/// A wall must be thinner than the line width by this (mm) to be thin, so
/// that a wall of one line width is not a problem.
const WALL_TOL: f32 = 0.01;
/// The largest number of cells of the wall grid on x and on y.
const WALL_GRID: usize = 128;

/// The problems of `mesh` (print frame).
pub fn run(mesh: &Mesh, layers: Layers, limits: &Limits, area: &Area) -> Vec<Issue> {
    let Some(b) = mesh.bounds() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(i) = too_large(mesh, &b, area) {
        out.push(i);
    }
    small_islands(mesh, layers, &mut out);
    thin_walls(mesh, layers, &mut out);
    down_regions(mesh, layers, limits, b.min.z, &mut out);
    out.sort_by(|a, b| {
        a.kind
            .rank()
            .cmp(&b.kind.rank())
            .then(b.area.total_cmp(&a.area))
    });
    out
}

/// A `TooLarge` issue when the part does not fit `area` in the 0 or the
/// 90 degree turn, or is higher than the area. The place is all triangles.
fn too_large(mesh: &Mesh, b: &Bounds, area: &Area) -> Option<Issue> {
    let s = b.size();
    let tol = 1e-3;
    let fits_bed = (s.x <= area.w + tol && s.y <= area.d + tol)
        || (s.y <= area.w + tol && s.x <= area.d + tol);
    let fits_height = s.z <= area.h + tol;
    if fits_bed && fits_height {
        return None;
    }
    let why = if !fits_bed && !fits_height {
        "too large and too high"
    } else if !fits_bed {
        "too large"
    } else {
        "too high"
    };
    Some(Issue {
        kind: Kind::TooLarge,
        tris: (0..mesh.triangles.len() as u32).collect(),
        area: 0.0,
        text: format!(
            "Part {:.1} x {:.1} x {:.1} mm is {why} for the print area {:.0} x {:.0} x {:.0} mm",
            s.x, s.y, s.z, area.w, area.d, area.h
        ),
    })
}

/// A `SmallIsland` issue for each small bed island. An island smaller
/// than `SLIVER_MM2` or thinner than `SLIVER_MM` is a mesh sliver, for
/// example the tip of a cusp that the bed chamfer keeps: it is not listed.
fn small_islands(mesh: &Mesh, layers: Layers, out: &mut Vec<Issue>) {
    let islands = brim::islands(mesh, layers);
    let listed = |i: &brim::Island| i.small() && i.area >= SLIVER_MM2 && i.width >= SLIVER_MM;
    if !islands.iter().any(listed) {
        return;
    }
    let z = brim::island_z(mesh, layers);
    let owner = island_triangles(mesh, &islands, z);
    for (k, isl) in islands.iter().enumerate() {
        if !listed(isl) {
            continue;
        }
        let c = isl.center();
        out.push(Issue {
            kind: Kind::SmallIsland,
            tris: owner
                .iter()
                .filter(|(_, o)| *o == k)
                .map(|(t, _)| *t)
                .collect(),
            area: isl.area,
            text: format!(
                "Small bed island {:.1} mm², {:.1} mm wide, at x {:.1}, y {:.1}",
                isl.area, isl.width, c.x, c.y
            ),
        });
    }
}

/// A grid on x and y with the triangles of a mesh, for rays that go only a
/// short distance.
struct WallGrid {
    min: Vec2,
    cell: f32,
    nx: usize,
    ny: usize,
    cells: Vec<Vec<u32>>,
}

impl WallGrid {
    /// A grid with cells that are not smaller than `reach`.
    fn new(mesh: &Mesh, b: &Bounds, reach: f32) -> WallGrid {
        let size = b.size();
        let cell = (size.x.max(size.y) / WALL_GRID as f32).max(reach).max(1e-3);
        let nx = (size.x / cell) as usize + 1;
        let ny = (size.y / cell) as usize + 1;
        let mut g = WallGrid {
            min: Vec2::new(b.min.x, b.min.y),
            cell,
            nx,
            ny,
            cells: vec![Vec::new(); nx * ny],
        };
        for t in 0..mesh.triangles.len() {
            let [a, b, c] = mesh.tri(t);
            let lo = a.min(b).min(c);
            let hi = a.max(b).max(c);
            let (x0, y0) = g.index(Vec2::new(lo.x, lo.y));
            let (x1, y1) = g.index(Vec2::new(hi.x, hi.y));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    g.cells[y * nx + x].push(t as u32);
                }
            }
        }
        g
    }

    /// The cell of the point `p`. A point out of the grid gets the nearest
    /// cell.
    fn index(&self, p: Vec2) -> (usize, usize) {
        let q = (p - self.min) / self.cell;
        (
            (q.x.max(0.0) as usize).min(self.nx - 1),
            (q.y.max(0.0) as usize).min(self.ny - 1),
        )
    }

    /// The triangles in the cells that the box from `a` to `b` touches. A
    /// triangle can be in the list more than one time.
    fn near(&self, a: Vec2, b: Vec2) -> impl Iterator<Item = u32> + '_ {
        let (x0, y0) = self.index(a.min(b));
        let (x1, y1) = self.index(a.max(b));
        (y0..=y1)
            .flat_map(move |y| (x0..=x1).map(move |x| y * self.nx + x))
            .flat_map(|i| self.cells[i].iter().copied())
    }
}

/// A `ThinWall` issue for each wall that is thinner than the line width
/// (feature 12 of `docs/optimize-tab.md`).
///
/// A ray goes from the center of each wall face into the part. The wall is
/// thin there when the ray comes out of the part before one line width, at
/// a face that is almost parallel to the first face. A wall thinner than
/// `SLIVER_MM` is a mesh sliver, for example the tip of a cusp that the bed
/// chamfer keeps: it is not listed.
fn thin_walls(mesh: &Mesh, layers: Layers, out: &mut Vec<Issue>) {
    let Some(b) = mesh.bounds() else {
        return;
    };
    let limit = layers.line_width - WALL_TOL;
    if limit <= SLIVER_MM {
        return;
    }
    let grid = WallGrid::new(mesh, &b, layers.line_width);
    // The thin faces, with the thickness and the face on the other side.
    let mut thin: Vec<(u32, f32, u32)> = Vec::new();
    for t in 0..mesh.triangles.len() {
        let n = mesh.normal(t);
        if n.z.abs() > WALL_NZ || n.length_squared() < 0.5 {
            continue;
        }
        let [p, q, r] = mesh.tri(t);
        let origin = (p + q + r) / 3.0;
        let end = origin - n * layers.line_width;
        let hit = grid
            .near(Vec2::new(origin.x, origin.y), Vec2::new(end.x, end.y))
            .filter(|&o| o as usize != t)
            .filter_map(|o| ray_triangle(origin, -n, mesh.tri(o as usize)).map(|d| (d, o)))
            .filter(|(d, _)| *d > 1e-4)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((d, o)) = hit
            && d >= SLIVER_MM
            && d < limit
            && mesh.normal(o as usize).dot(n) < WALL_OPPOSITE
        {
            thin.push((t as u32, d, o));
        }
    }
    if thin.is_empty() {
        return;
    }
    // One place: thin faces that share a vertex, and the two sides of a
    // wall.
    let tris: Vec<u32> = thin.iter().map(|x| x.0).collect();
    let weld = Weld::new(mesh, &tris);
    let mut sets = Sets::new(tris.len());
    let mut first: HashMap<u32, usize> = HashMap::new();
    let at: HashMap<u32, usize> = tris.iter().enumerate().map(|(i, &t)| (t, i)).collect();
    for (i, &(t, _, o)) in thin.iter().enumerate() {
        for v in weld.tri(mesh, t) {
            match first.get(&v) {
                Some(&j) => sets.join(j, i),
                None => {
                    first.insert(v, i);
                }
            }
        }
        if let Some(&j) = at.get(&o) {
            sets.join(j, i);
        }
    }
    let thickness: HashMap<u32, f32> = thin.iter().map(|x| (x.0, x.1)).collect();
    for g in sets.groups(&tris) {
        let area: f32 = g.iter().map(|&t| tri_area(mesh, t as usize)).sum();
        if area < SLIVER_MM2 {
            continue;
        }
        let d = g.iter().map(|t| thickness[t]).fold(f32::MAX, f32::min);
        let pts = g.iter().flat_map(|&t| mesh.tri(t as usize));
        let (lo, hi) = pts.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let s = hi - lo;
        out.push(Issue {
            kind: Kind::ThinWall,
            tris: g,
            area,
            text: format!(
                "Thin wall {d:.2} mm, {:.1} x {:.1} mm, at z {:.2} to {:.2}",
                s.x.max(s.y),
                s.z,
                lo.z,
                hi.z
            ),
        });
    }
}

/// The triangles that cut the plane `z` or lie on the bed, with the index
/// of the island that each one belongs to.
fn island_triangles(mesh: &Mesh, islands: &[brim::Island], z: f32) -> Vec<(u32, usize)> {
    let boxes: Vec<(Vec2, Vec2)> = islands.iter().map(|i| bbox(&i.outer)).collect();
    let loops: Vec<Vec<Vec<Vec2>>> = islands.iter().map(brim::Island::loops).collect();
    let mut out = Vec::new();
    for ti in 0..mesh.triangles.len() {
        let [a, b, c] = mesh.tri(ti);
        let lo = a.z.min(b.z).min(c.z);
        let hi = a.z.max(b.z).max(c.z);
        if !(lo < z && hi >= z) && hi > z {
            continue;
        }
        // A point of the triangle at the height z (or its center on the bed).
        let p = if hi >= z && lo < z {
            let mut pts = Vec::new();
            for (p, q) in [(a, b), (b, c), (c, a)] {
                if (p.z < z) != (q.z < z) {
                    let t = (z - p.z) / (q.z - p.z);
                    pts.push(p.truncate() + (q.truncate() - p.truncate()) * t);
                }
            }
            if pts.len() < 2 {
                continue;
            }
            (pts[0] + pts[1]) * 0.5
        } else {
            ((a + b + c) / 3.0).truncate()
        };
        let mut best = (f32::MAX, usize::MAX);
        for (k, l) in loops.iter().enumerate() {
            let (lo, hi) = boxes[k];
            if p.x < lo.x - 0.1 || p.y < lo.y - 0.1 || p.x > hi.x + 0.1 || p.y > hi.y + 0.1 {
                continue;
            }
            let d = if inside(p, l) {
                0.0
            } else {
                l.iter().map(|l| loop_dist(p, l)).fold(f32::MAX, f32::min)
            };
            if d < best.0 {
                best = (d, k);
            }
        }
        if best.0 < 0.05 {
            out.push((ti as u32, best.1));
        }
    }
    out
}

/// The down-facing regions: `LongBridge`, `Arc` and `Overhang` issues.
fn down_regions(mesh: &Mesh, layers: Layers, limits: &Limits, zmin: f32, out: &mut Vec<Issue>) {
    // A face steeper than the limit: the normal is nearer to -z than
    // sin(limit). Faces at exactly the limit (45 degree teardrops) stay out.
    // Small slivers stay in: they close the gaps in the outline of a flat
    // region. Only triangles without a normal go out.
    let nz_max = -limits.overhang_deg.to_radians().sin() - 1e-4;
    let down: Vec<u32> = (0..mesh.triangles.len())
        .filter(|&i| {
            let [a, b, c] = mesh.tri(i);
            mesh.normal(i).z < nz_max && a.z.min(b.z).min(c.z) > zmin + ABOVE_BED
        })
        .map(|i| i as u32)
        .collect();
    // Thin level regions are steps: the steps of the bed chamfer, or a
    // stair that is not steeper than 45 degrees. They are not problems.
    let level: Vec<u32> = down
        .iter()
        .copied()
        .filter(|&t| mesh.normal(t as usize).z < LEVEL_NZ)
        .collect();
    // The bottom of a sheet with no thickness is no overhang.
    let sheet = sheet_bottoms(mesh, &level);
    let level: Vec<u32> = level.into_iter().filter(|t| !sheet.contains(t)).collect();
    let step_w = 1.5 * layers.first.max(layers.height);
    let mut steps = HashSet::new();
    for g in coplanar_groups(mesh, &level) {
        let a: f32 = g.iter().map(|&t| tri_area(mesh, t as usize)).sum();
        let p = outline_length(mesh, &g);
        if p > 0.0 && 2.0 * a / p <= step_w {
            steps.extend(g);
        }
    }
    let rest: Vec<u32> = down
        .into_iter()
        .filter(|t| !steps.contains(t) && !sheet.contains(t))
        .collect();
    for g in vertex_groups(mesh, &rest) {
        let area: f32 = g.iter().map(|&t| tri_area(mesh, t as usize)).sum();
        if area < SLIVER_MM2 {
            continue;
        }
        let zs = g.iter().flat_map(|&t| mesh.tri(t as usize)).map(|v| v.z);
        let (zlo, zhi) = zs.fold((f32::MAX, f32::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)));
        let flat = g.iter().all(|&t| mesh.normal(t as usize).z < FLAT_NZ);
        if flat {
            let pts: Vec<Vec2> = g
                .iter()
                .flat_map(|&t| mesh.tri(t as usize))
                .map(|v| v.truncate())
                .collect();
            let span = min_rect(&pts).map_or(0.0, |r| r.width());
            let arcs = group_arcs(mesh, &g);
            let z = (zlo + zhi) * 0.5;
            if span > limits.bridge_mm {
                let more = if arcs > 0 {
                    format!(", {arcs} arc points")
                } else {
                    String::new()
                };
                out.push(Issue {
                    kind: Kind::LongBridge,
                    tris: g,
                    area,
                    text: format!(
                        "Bridge {span:.1} mm, longer than {:.0} mm, at z {z:.2}{more}",
                        limits.bridge_mm
                    ),
                });
            } else if arcs > 0 {
                out.push(Issue {
                    kind: Kind::Arc,
                    tris: g,
                    area,
                    text: format!(
                        "Bridge with a round outline ({arcs} arc points), {area:.1} mm² at z {z:.2}"
                    ),
                });
            }
        } else {
            let steep = g
                .iter()
                .map(|&t| {
                    (-mesh.normal(t as usize).z)
                        .clamp(-1.0, 1.0)
                        .asin()
                        .to_degrees()
                })
                .fold(0.0, f32::max);
            out.push(Issue {
                kind: Kind::Overhang,
                tris: g,
                area,
                text: format!(
                    "Overhang {area:.1} mm², up to {steep:.0} degrees, at z {zlo:.2} to {zhi:.2}"
                ),
            });
        }
    }
}

/// The level down-facing triangles of `tris` that lie on a level up-facing
/// triangle at the same height: the bottom of a sheet with no thickness.
/// Two boolean cuts that only touch leave such a sheet, for example the
/// layers of `bed_cut()` in scad-models, where -1 + 1.2 is not exactly 0.2.
pub(crate) fn sheet_bottoms(mesh: &Mesh, tris: &[u32]) -> HashSet<u32> {
    let mean_z = |i: usize| {
        let [a, b, c] = mesh.tri(i);
        (a.z + b.z + c.z) / 3.0
    };
    let key = |z: f32| (z / SAME_Z).round() as i64;
    let mut ups: HashMap<i64, Vec<usize>> = HashMap::new();
    for i in 0..mesh.triangles.len() {
        if mesh.normal(i).z > -LEVEL_NZ {
            ups.entry(key(mean_z(i))).or_default().push(i);
        }
    }
    let mut out = HashSet::new();
    for &t in tris {
        let z = mean_z(t as usize);
        let [a, b, c] = mesh.tri(t as usize);
        let p = ((a + b + c) / 3.0).truncate();
        let k = key(z);
        let on_up = (k - 1..=k + 1)
            .filter_map(|k| ups.get(&k))
            .flatten()
            .any(|&u| {
                let [a, b, c] = mesh.tri(u);
                (mean_z(u) - z).abs() < SAME_Z
                    && in_triangle(p, a.truncate(), b.truncate(), c.truncate())
            });
        if on_up {
            out.insert(t);
        }
    }
    out
}

/// True when `p` is in the triangle `a`, `b`, `c` or on its edge.
fn in_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let d = [
        (b - a).perp_dot(p - a),
        (c - b).perp_dot(p - b),
        (a - c).perp_dot(p - c),
    ];
    !(d.iter().any(|&x| x < 0.0) && d.iter().any(|&x| x > 0.0))
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/optimize/check/test_util.rs"]
pub(crate) mod test_util;

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/optimize/check.rs"]
mod tests;
