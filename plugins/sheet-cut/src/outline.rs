//! The outline of a sheet part: the section of its mesh at half thickness
//! (decision P19).

use serde::Serialize;
use std::collections::BTreeMap;

/// A triangle mesh: `positions` has x, y, z for each vertex, `triangles`
/// has three vertex numbers for each triangle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    /// Vertex positions, three values for each vertex.
    pub positions: Vec<f32>,
    /// Vertex numbers, three for each triangle.
    pub triangles: Vec<u32>,
}

/// The frame of the sheet: a 4 x 4 matrix in column order that changes
/// local values of the part to values of the mesh. In the local frame, x
/// and y are in the face of the sheet and z goes from 0 to the thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// The 16 values in column order.
    pub matrix: [f64; 16],
}

impl Frame {
    /// The frame with no change.
    pub fn identity() -> Frame {
        let mut m = [0.0; 16];
        m[0] = 1.0;
        m[5] = 1.0;
        m[10] = 1.0;
        m[15] = 1.0;
        Frame { matrix: m }
    }

    /// A frame from 16 values in column order (the `matrix` of a fact).
    pub fn from_columns(values: &[f32]) -> Option<Frame> {
        if values.len() != 16 {
            return None;
        }
        let mut m = [0.0; 16];
        for (d, s) in m.iter_mut().zip(values) {
            *d = *s as f64;
        }
        Some(Frame { matrix: m })
    }

    /// The inverse of the affine part, as rows of A^-1 and the translation.
    fn inverse(&self) -> Option<([[f64; 3]; 3], [f64; 3])> {
        let m = &self.matrix;
        // a[r][c] = column c, row r.
        let a = [[m[0], m[4], m[8]], [m[1], m[5], m[9]], [m[2], m[6], m[10]]];
        let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
            - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
            + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
        if det.abs() < 1e-12 {
            return None;
        }
        let i = 1.0 / det;
        let inv = [
            [
                (a[1][1] * a[2][2] - a[1][2] * a[2][1]) * i,
                (a[0][2] * a[2][1] - a[0][1] * a[2][2]) * i,
                (a[0][1] * a[1][2] - a[0][2] * a[1][1]) * i,
            ],
            [
                (a[1][2] * a[2][0] - a[1][0] * a[2][2]) * i,
                (a[0][0] * a[2][2] - a[0][2] * a[2][0]) * i,
                (a[0][2] * a[1][0] - a[0][0] * a[1][2]) * i,
            ],
            [
                (a[1][0] * a[2][1] - a[1][1] * a[2][0]) * i,
                (a[0][1] * a[2][0] - a[0][0] * a[2][1]) * i,
                (a[0][0] * a[1][1] - a[0][1] * a[1][0]) * i,
            ],
        ];
        Some((inv, [m[12], m[13], m[14]]))
    }
}

/// A hole in the outline.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Hole {
    /// A round hole: the loop is a regular polygon.
    Circle {
        /// The center, in mm.
        center: [f64; 2],
        /// The radius, in mm.
        radius: f64,
    },
    /// A hole of another shape, clockwise.
    Loop {
        /// The corners, in mm.
        points: Vec<[f64; 2]>,
    },
}

/// The section of a part at half thickness, in the local frame.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Outline {
    /// The outer loop, counterclockwise.
    pub outer: Vec<[f64; 2]>,
    /// The holes inside the outer loop.
    pub holes: Vec<Hole>,
    /// The smallest x and y of the outer loop.
    pub min: [f64; 2],
    /// The size of the outer loop along x and y.
    pub size: [f64; 2],
}

fn area(p: &[[f64; 2]]) -> f64 {
    let n = p.len();
    (0..n)
        .map(|i| p[i][0] * p[(i + 1) % n][1] - p[(i + 1) % n][0] * p[i][1])
        .sum::<f64>()
        / 2.0
}

fn inside(pt: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a[1] > pt[1]) != (b[1] > pt[1])
            && pt[0] < (b[0] - a[0]) * (pt[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
    }
    c
}

/// Removes points that are on the line of their neighbours or too near.
fn simplify(mut p: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let mut changed = true;
    while changed && p.len() > 3 {
        changed = false;
        let n = p.len();
        for i in 0..n {
            let a = p[(i + n - 1) % n];
            let b = p[i];
            let c = p[(i + 1) % n];
            let (ux, uy, vx, vy) = (b[0] - a[0], b[1] - a[1], c[0] - b[0], c[1] - b[1]);
            let cross = ux * vy - uy * vx;
            let l = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
            let near = (ux * ux + uy * uy) < 1e-12;
            if near || (cross.abs() <= 1e-9 * l.max(1e-12) && ux * vx + uy * vy > 0.0) {
                p.remove(i);
                changed = true;
                break;
            }
        }
    }
    p
}

/// A regular polygon within the tolerance becomes a circle.
fn circle(p: &[[f64; 2]]) -> Option<([f64; 2], f64)> {
    let n = p.len();
    if n < 6 {
        return None;
    }
    let cx = p.iter().map(|q| q[0]).sum::<f64>() / n as f64;
    let cy = p.iter().map(|q| q[1]).sum::<f64>() / n as f64;
    let d: Vec<f64> = p
        .iter()
        .map(|q| ((q[0] - cx).powi(2) + (q[1] - cy).powi(2)).sqrt())
        .collect();
    let r = d.iter().sum::<f64>() / n as f64;
    let tol = (0.01 * r).max(0.02);
    if d.iter().any(|x| (x - r).abs() > tol) {
        return None;
    }
    let e: Vec<f64> = (0..n)
        .map(|i| {
            ((p[(i + 1) % n][0] - p[i][0]).powi(2) + (p[(i + 1) % n][1] - p[i][1]).powi(2)).sqrt()
        })
        .collect();
    let (lo, hi) = e.iter().fold((f64::INFINITY, 0.0f64), |(lo, hi), &x| {
        (lo.min(x), hi.max(x))
    });
    if lo <= 0.0 || hi / lo > 1.25 {
        return None;
    }
    Some(([cx, cy], r))
}

/// The section of `mesh` at half `thickness` in the local frame of
/// `frame`. The largest loop is the outer loop. The other loops inside it
/// are holes. A hole that is a regular polygon (6 or more corners, radius
/// within 1 % or 0.02 mm) is a circle. Gives an error text when the frame
/// cannot be inverted or the section has no loop.
pub fn outline(mesh: &Mesh, frame: &Frame, thickness: f64) -> Result<Outline, String> {
    let (inv, t) = frame
        .inverse()
        .ok_or("the frame of the part cannot be inverted")?;
    let n = mesh.positions.len() / 3;
    // Local values, with equal positions joined.
    let mut ids: BTreeMap<(i64, i64, i64), u32> = BTreeMap::new();
    let mut local: Vec<[f64; 3]> = Vec::new();
    let mut map: Vec<u32> = Vec::with_capacity(n);
    for i in 0..n {
        let w = [
            mesh.positions[3 * i] as f64 - t[0],
            mesh.positions[3 * i + 1] as f64 - t[1],
            mesh.positions[3 * i + 2] as f64 - t[2],
        ];
        let l = [
            inv[0][0] * w[0] + inv[0][1] * w[1] + inv[0][2] * w[2],
            inv[1][0] * w[0] + inv[1][1] * w[1] + inv[1][2] * w[2],
            inv[2][0] * w[0] + inv[2][1] * w[1] + inv[2][2] * w[2],
        ];
        let key = (
            (l[0] * 1e4).round() as i64,
            (l[1] * 1e4).round() as i64,
            (l[2] * 1e4).round() as i64,
        );
        let id = *ids.entry(key).or_insert_with(|| {
            local.push(l);
            local.len() as u32 - 1
        });
        map.push(id);
    }
    let h = thickness / 2.0;
    let mut points: BTreeMap<(u32, u32), [f64; 2]> = BTreeMap::new();
    let mut links: BTreeMap<(u32, u32), Vec<(u32, u32)>> = BTreeMap::new();
    for tri in mesh.triangles.as_chunks::<3>().0 {
        let v: Vec<u32> = tri
            .iter()
            .filter_map(|&i| map.get(i as usize).copied())
            .collect();
        if v.len() != 3 || v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
            continue;
        }
        let mut hits = Vec::new();
        for (a, b) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
            let (a, b) = (a.min(b), a.max(b));
            let (pa, pb) = (local[a as usize], local[b as usize]);
            let (da, db) = (pa[2] - h, pb[2] - h);
            if (da >= 0.0) != (db >= 0.0) {
                let s = da / (da - db);
                points
                    .entry((a, b))
                    .or_insert([pa[0] + s * (pb[0] - pa[0]), pa[1] + s * (pb[1] - pa[1])]);
                hits.push((a, b));
            }
        }
        if hits.len() == 2 && hits[0] != hits[1] {
            links.entry(hits[0]).or_default().push(hits[1]);
            links.entry(hits[1]).or_default().push(hits[0]);
        }
    }
    let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut seen: BTreeMap<(u32, u32), bool> = BTreeMap::new();
    for &start in links.keys() {
        if seen.contains_key(&start) {
            continue;
        }
        let mut lp = vec![points[&start]];
        seen.insert(start, true);
        let mut prev = start;
        let mut cur = match links[&start].first() {
            Some(&c) => c,
            None => continue,
        };
        let mut closed = false;
        while !seen.contains_key(&cur) {
            seen.insert(cur, true);
            lp.push(points[&cur]);
            let next = links[&cur].iter().copied().find(|&x| x != prev);
            prev = cur;
            match next {
                Some(x) if x == start => {
                    closed = true;
                    break;
                }
                Some(x) => cur = x,
                None => break,
            }
        }
        if !closed && links[&cur].contains(&start) {
            closed = true;
        }
        if closed && lp.len() >= 3 {
            loops.push(simplify(lp));
        }
    }
    loops.retain(|l| l.len() >= 3 && area(l).abs() > 1e-9);
    let big = (0..loops.len())
        .max_by(|&a, &b| area(&loops[a]).abs().total_cmp(&area(&loops[b]).abs()))
        .ok_or("the section at half thickness has no closed loop")?;
    let mut outer = loops.swap_remove(big);
    if area(&outer) < 0.0 {
        outer.reverse();
    }
    let mut holes = Vec::new();
    for mut l in loops {
        if !inside(l[0], &outer) {
            continue;
        }
        if area(&l) > 0.0 {
            l.reverse();
        }
        holes.push(match circle(&l) {
            Some((center, radius)) => Hole::Circle { center, radius },
            None => Hole::Loop { points: l },
        });
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in &outer {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    Ok(Outline {
        outer,
        holes,
        min: lo,
        size: [hi[0] - lo[0], hi[1] - lo[1]],
    })
}
