//! The region of a step: which triangles it changes, and the weight of each point.
//!
//! - A part region holds the triangles of the object that lie on the surface of a named part, or inside it. The
//!   build of OpenSCAD gives one union, so the triangles of the roof are the triangles on the surface of the roof
//!   part.
//! - A box region holds the triangles with their middle in the box.
//! - The border points of the region (points of triangles outside it too) do not move, so the region stays
//!   joined to the rest of the mesh. The weight of the other points goes from 0 at the border to 1 at the
//!   distance `soft`.

use crate::math::{V3, cross, dot, len, smoothstep, sub};
use crate::mesh::{Bounds, Work};
use std::collections::HashMap;

/// A grid of buckets over points or triangles, for searches near a point.
struct Grid {
    cell: f64,
    buckets: HashMap<(i64, i64, i64), Vec<u32>>,
}

impl Grid {
    fn key(&self, q: V3) -> (i64, i64, i64) {
        let f = |x: f64| (x / self.cell).floor() as i64;
        (f(q[0]), f(q[1]), f(q[2]))
    }

    /// The items in the buckets that touch the box `lo..hi`.
    fn near(&self, lo: V3, hi: V3, mut f: impl FnMut(u32)) {
        let (a, b) = (self.key(lo), self.key(hi));
        for x in a.0..=b.0 {
            for y in a.1..=b.1 {
                for z in a.2..=b.2 {
                    if let Some(list) = self.buckets.get(&(x, y, z)) {
                        list.iter().for_each(|&i| f(i));
                    }
                }
            }
        }
    }
}

/// The mesh of a part in the frame of the object, with a grid of its triangles.
pub struct Part {
    mesh: Work,
    grid: Grid,
    bounds: Bounds,
    tol: f64,
}

impl Part {
    /// A part from its mesh. `None` for a mesh without triangles.
    pub fn new(mesh: Work) -> Option<Part> {
        let bounds = Bounds::of(mesh.p.iter().copied())?;
        if mesh.t.is_empty() {
            return None;
        }
        let tol = 0.01 + 1e-5 * len(bounds.size());
        let cell = (bounds.largest() / (mesh.t.len() as f64).cbrt().max(1.0)).max(tol * 4.0);
        let mut grid = Grid {
            cell,
            buckets: HashMap::new(),
        };
        for i in 0..mesh.t.len() {
            let b = Bounds::of(mesh.corners(i)).unwrap_or(bounds);
            let (lo, hi) = (grid.key(b.min), grid.key(b.max));
            for x in lo.0..=hi.0 {
                for y in lo.1..=hi.1 {
                    for z in lo.2..=hi.2 {
                        grid.buckets.entry((x, y, z)).or_default().push(i as u32);
                    }
                }
            }
        }
        Some(Part {
            mesh,
            grid,
            bounds,
            tol,
        })
    }

    /// `true` when `q` lies on the surface of the part or inside it.
    pub fn holds(&self, q: V3) -> bool {
        let t = self.tol;
        let (lo, hi) = (self.bounds.min, self.bounds.max);
        if (0..3).any(|k| q[k] < lo[k] - t || q[k] > hi[k] + t) {
            return false;
        }
        self.on_surface(q) || self.inside(q)
    }

    fn on_surface(&self, q: V3) -> bool {
        let t = self.tol;
        let mut hit = false;
        self.grid.near([q[0] - t, q[1] - t, q[2] - t], [q[0] + t, q[1] + t, q[2] + t], |i| {
            if !hit && distance_to_triangle(q, self.mesh.corners(i as usize)) <= t {
                hit = true;
            }
        });
        hit
    }

    /// Counts the crossings of a ray from `q` upward. A small odd offset of the ray keeps it off the edges of
    /// the triangles.
    fn inside(&self, q: V3) -> bool {
        let s = self.tol;
        let x = q[0] + s * 0.414_213_562;
        let y = q[1] + s * 0.732_050_808;
        let mut count = 0u32;
        let top = self.bounds.max[2] + self.tol;
        let mut seen: Vec<u32> = Vec::new();
        self.grid.near([x, y, q[2]], [x, y, top], |i| seen.push(i));
        seen.sort_unstable();
        seen.dedup();
        for i in seen {
            let [a, b, c] = self.mesh.corners(i as usize);
            if let Some(z) = vertical_hit(x, y, a, b, c)
                && z > q[2]
            {
                count += 1;
            }
        }
        count % 2 == 1
    }
}

/// The height where the vertical line at `(x, y)` meets the triangle, if it does.
fn vertical_hit(x: f64, y: f64, a: V3, b: V3, c: V3) -> Option<f64> {
    let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if d.abs() < 1e-18 {
        return None;
    }
    let l1 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / d;
    let l2 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / d;
    let l3 = 1.0 - l1 - l2;
    if l1 < 0.0 || l2 < 0.0 || l3 < 0.0 {
        return None;
    }
    Some(l1 * a[2] + l2 * b[2] + l3 * c[2])
}

/// The distance from a point to a triangle.
pub fn distance_to_triangle(q: V3, [a, b, c]: [V3; 3]) -> f64 {
    let n = cross(sub(b, a), sub(c, a));
    let nn = dot(n, n);
    if nn > 0.0 {
        // The foot of the perpendicular, if it is inside the triangle.
        let d = dot(sub(q, a), n) / nn;
        let f = sub(q, [n[0] * d, n[1] * d, n[2] * d]);
        let inside = [(a, b), (b, c), (c, a)]
            .iter()
            .all(|&(u, v)| dot(cross(sub(v, u), sub(f, u)), n) >= 0.0);
        if inside {
            return d.abs() * nn.sqrt();
        }
    }
    segment(q, a, b).min(segment(q, b, c)).min(segment(q, c, a))
}

fn segment(q: V3, a: V3, b: V3) -> f64 {
    let ab = sub(b, a);
    let l = dot(ab, ab);
    let t = if l > 0.0 { (dot(sub(q, a), ab) / l).clamp(0.0, 1.0) } else { 0.0 };
    len(sub(q, [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t]))
}

/// The triangles of `work` that lie on or in one of the parts: all three corners and the middle.
pub fn on_parts(work: &Work, parts: &[Part]) -> Vec<bool> {
    let mut held: Vec<Option<bool>> = vec![None; work.p.len()];
    let mut out = Vec::with_capacity(work.t.len());
    for i in 0..work.t.len() {
        let mut all = true;
        for &v in &work.t[i] {
            let h = *held[v as usize]
                .get_or_insert_with(|| parts.iter().any(|p| p.holds(work.p[v as usize])));
            if !h {
                all = false;
                break;
            }
        }
        let c = work.centroid(i);
        out.push(all && parts.iter().any(|p| p.holds(c)));
    }
    out
}

/// A box of the region: `None` on an axis has no limit there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    /// The smallest and largest value on x, y and z.
    pub axes: [(Option<f64>, Option<f64>); 3],
}

impl Limits {
    /// `true` when the point is in the box.
    pub fn holds(&self, q: V3) -> bool {
        (0..3).all(|k| {
            let (lo, hi) = self.axes[k];
            lo.is_none_or(|l| q[k] >= l) && hi.is_none_or(|h| q[k] <= h)
        })
    }

    /// `true` when the bounds of the triangle touch the box.
    pub fn touches(&self, corners: [V3; 3]) -> bool {
        let Some(b) = Bounds::of(corners) else { return false };
        (0..3).all(|k| {
            let (lo, hi) = self.axes[k];
            lo.is_none_or(|l| b.max[k] >= l) && hi.is_none_or(|h| b.min[k] <= h)
        })
    }

    /// The bounds `b` cut to the box.
    pub fn clip(&self, mut b: Bounds) -> Bounds {
        for k in 0..3 {
            if let Some(l) = self.axes[k].0 {
                b.min[k] = b.min[k].max(l);
            }
            if let Some(h) = self.axes[k].1 {
                b.max[k] = b.max[k].min(h);
            }
        }
        b
    }
}

/// The weight of each point: 0 outside the region and at its border (when `pin`), else from 0 to 1 over `soft`.
pub fn weights(work: &Work, region: &[bool], soft: f64, pin: bool) -> Vec<f64> {
    let n = work.p.len();
    let mut inside = vec![false; n];
    let mut outside = vec![false; n];
    for (i, tri) in work.t.iter().enumerate() {
        for &v in tri {
            if region[i] {
                inside[v as usize] = true;
            } else {
                outside[v as usize] = true;
            }
        }
    }
    let border: Vec<u32> = (0..n as u32)
        .filter(|&v| pin && inside[v as usize] && outside[v as usize])
        .collect();
    let mut w = vec![0.0; n];
    if border.is_empty() || soft <= 0.0 {
        for v in 0..n {
            if inside[v] && !(pin && outside[v]) {
                w[v] = 1.0;
            }
        }
        return w;
    }
    let mut grid = Grid {
        cell: soft,
        buckets: HashMap::new(),
    };
    for &v in &border {
        let k = grid.key(work.p[v as usize]);
        grid.buckets.entry(k).or_default().push(v);
    }
    for v in 0..n {
        if !inside[v] || outside[v] {
            continue;
        }
        let q = work.p[v];
        let mut best = soft;
        grid.near([q[0] - soft, q[1] - soft, q[2] - soft], [q[0] + soft, q[1] + soft, q[2] + soft], |b| {
            best = best.min(len(sub(q, work.p[b as usize])));
        });
        w[v] = smoothstep(best / soft);
    }
    w
}
