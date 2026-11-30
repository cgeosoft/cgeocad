//! The mesh of a step: welded points in `f64`, triangles, normals, neighbors and the refinement.
//!
//! The refinement splits each edge of the region that is longer than the detail length at its middle. The split
//! is a property of the edge, so the two triangles of an edge always agree, and the mesh gets no holes: a closed
//! mesh stays closed. A triangle outside the region that has a split edge gets two triangles.

use crate::math::{V3, add, cross, len, mul, sub, unit};
use cgeocad_plugin_api::Mesh;

/// The mesh that the operations change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    /// The points.
    pub p: Vec<V3>,
    /// The triangles, counterclockwise from outside.
    pub t: Vec<[u32; 3]>,
}

/// The bounds of points: the smallest and the largest value on each axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// The smallest values.
    pub min: V3,
    /// The largest values.
    pub max: V3,
}

impl Bounds {
    /// The bounds of the points, or `None` for no points.
    pub fn of(points: impl IntoIterator<Item = V3>) -> Option<Bounds> {
        let mut it = points.into_iter();
        let first = it.next()?;
        let mut b = Bounds { min: first, max: first };
        for q in it {
            for (k, &x) in q.iter().enumerate() {
                b.min[k] = b.min[k].min(x);
                b.max[k] = b.max[k].max(x);
            }
        }
        Some(b)
    }

    /// The middle.
    pub fn center(&self) -> V3 {
        mul(add(self.min, self.max), 0.5)
    }

    /// The size on each axis.
    pub fn size(&self) -> V3 {
        sub(self.max, self.min)
    }

    /// The largest size.
    pub fn largest(&self) -> f64 {
        let s = self.size();
        s[0].max(s[1]).max(s[2])
    }
}

/// What the refinement did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Refined {
    /// The new triangles.
    pub added: usize,
    /// `true` when the refinement stopped at the limit of triangles.
    pub limited: bool,
}

impl Work {
    /// The mesh of the contract with equal points welded. The order of the points stays.
    pub fn from_api(m: &Mesh) -> Work {
        let n = m.positions.len() / 3;
        let raw: Vec<V3> = (0..n)
            .map(|i| {
                let q = &m.positions[i * 3..i * 3 + 3];
                [f64::from(q[0]), f64::from(q[1]), f64::from(q[2])]
            })
            .collect();
        // Points with the same bits get the number of the first of them.
        let key = |i: u32| {
            let q = &m.positions[i as usize * 3..i as usize * 3 + 3];
            // -0.0 and 0.0 weld together.
            ((q[0] + 0.0).to_bits(), (q[1] + 0.0).to_bits(), (q[2] + 0.0).to_bits())
        };
        let mut order: Vec<u32> = (0..n as u32).collect();
        order.sort_unstable_by_key(|&i| (key(i), i));
        let mut first = vec![0u32; n];
        let mut start = 0;
        while start < order.len() {
            let k = key(order[start]);
            let mut end = start;
            while end < order.len() && key(order[end]) == k {
                // The group is sorted by number, so its first point has the lowest number.
                first[order[end] as usize] = order[start];
                end += 1;
            }
            start = end;
        }
        let mut new_of = vec![u32::MAX; n];
        let mut p = Vec::new();
        for i in 0..n {
            if first[i] as usize == i {
                new_of[i] = p.len() as u32;
                p.push(raw[i]);
            }
        }
        let t = (m.triangles.as_chunks::<3>().0.iter())
            .filter(|c| c.iter().all(|&v| (v as usize) < n))
            .map(|c| {
                let f = |v: u32| new_of[first[v as usize] as usize];
                [f(c[0]), f(c[1]), f(c[2])]
            })
            .filter(|c| c[0] != c[1] && c[1] != c[2] && c[2] != c[0])
            .collect();
        Work { p, t }
    }

    /// The mesh of the contract.
    pub fn to_api(&self) -> Mesh {
        Mesh {
            positions: self.p.iter().flat_map(|q| q.map(|x| x as f32)).collect(),
            triangles: self.t.iter().flatten().copied().collect(),
        }
    }

    /// The three corners of a triangle.
    pub fn corners(&self, i: usize) -> [V3; 3] {
        self.t[i].map(|v| self.p[v as usize])
    }

    /// The middle of a triangle.
    pub fn centroid(&self, i: usize) -> V3 {
        let [a, b, c] = self.corners(i);
        mul(add(add(a, b), c), 1.0 / 3.0)
    }

    /// The normal of each point: the sum of the normals of its triangles, weighted by their area.
    pub fn normals(&self) -> Vec<V3> {
        let mut n = vec![[0.0; 3]; self.p.len()];
        for tri in &self.t {
            let [a, b, c] = tri.map(|v| self.p[v as usize]);
            let f = cross(sub(b, a), sub(c, a));
            for &v in tri {
                n[v as usize] = add(n[v as usize], f);
            }
        }
        n.into_iter().map(unit).collect()
    }

    /// The neighbors of each point, from small to large number.
    pub fn neighbors(&self) -> Neighbors {
        let mut pairs: Vec<(u32, u32)> = Vec::with_capacity(self.t.len() * 6);
        for tri in &self.t {
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                pairs.push((a, b));
                pairs.push((b, a));
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        let mut start = vec![0u32; self.p.len() + 1];
        for &(a, _) in &pairs {
            start[a as usize + 1] += 1;
        }
        for i in 0..self.p.len() {
            start[i + 1] += start[i];
        }
        Neighbors {
            start,
            list: pairs.into_iter().map(|(_, b)| b).collect(),
        }
    }

    /// Splits the edges of the triangles with `region[i]` that are longer than `length`, again and again until
    /// no such edge is left or the mesh has `max_triangles`. The new triangles keep the flag of their triangle.
    pub fn refine(&mut self, region: &mut Vec<bool>, length: f64, max_triangles: usize) -> Refined {
        let mut out = Refined::default();
        if length <= 0.0 || !length.is_finite() {
            return out;
        }
        let limit = length * length;
        for _ in 0..24 {
            let mut edges: Vec<(u32, u32)> = Vec::new();
            for (i, tri) in self.t.iter().enumerate() {
                if !region[i] {
                    continue;
                }
                for k in 0..3 {
                    let (a, b) = (tri[k], tri[(k + 1) % 3]);
                    let d = sub(self.p[a as usize], self.p[b as usize]);
                    if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > limit {
                        edges.push((a.min(b), a.max(b)));
                    }
                }
            }
            edges.sort_unstable();
            edges.dedup();
            if edges.is_empty() {
                break;
            }
            // Each split edge adds two triangles at most (one at each side of it).
            if self.t.len() + 2 * edges.len() > max_triangles {
                out.limited = true;
                break;
            }
            let first_new = self.p.len() as u32;
            for &(a, b) in &edges {
                let m = mul(add(self.p[a as usize], self.p[b as usize]), 0.5);
                self.p.push(m);
            }
            let mid = |a: u32, b: u32| -> Option<u32> {
                edges
                    .binary_search(&(a.min(b), a.max(b)))
                    .ok()
                    .map(|i| first_new + i as u32)
            };
            let before = self.t.len();
            let mut tris = Vec::with_capacity(before + 3 * edges.len());
            let mut flags = Vec::with_capacity(tris.capacity());
            for (i, &tri) in self.t.iter().enumerate() {
                for new in split(&self.p, tri, mid) {
                    tris.push(new);
                    flags.push(region[i]);
                }
            }
            out.added += tris.len() - before;
            self.t = tris;
            *region = flags;
        }
        out
    }
}

/// The neighbors of the points in one list: the neighbors of point `i` are `list[start[i]..start[i + 1]]`.
pub struct Neighbors {
    start: Vec<u32>,
    list: Vec<u32>,
}

impl Neighbors {
    /// The neighbors of point `i`.
    pub fn of(&self, i: usize) -> &[u32] {
        &self.list[self.start[i] as usize..self.start[i + 1] as usize]
    }
}

/// The triangles of one triangle after the split of its edges. `mid` gives the new point of a split edge.
fn split(p: &[V3], tri: [u32; 3], mid: impl Fn(u32, u32) -> Option<u32>) -> Vec<[u32; 3]> {
    let m = [
        mid(tri[0], tri[1]),
        mid(tri[1], tri[2]),
        mid(tri[2], tri[0]),
    ];
    let count = m.iter().filter(|x| x.is_some()).count();
    // Turn the corners so that the split edges come first: (v0, v1), then (v1, v2).
    let turn = match count {
        1 => m.iter().position(Option::is_some).unwrap_or(0),
        2 => (0..3).find(|&k| m[k].is_some() && m[(k + 1) % 3].is_some()).unwrap_or(0),
        _ => 0,
    };
    let v = [tri[turn], tri[(turn + 1) % 3], tri[(turn + 2) % 3]];
    let mm = [m[turn], m[(turn + 1) % 3], m[(turn + 2) % 3]];
    match (count, mm) {
        (1, [Some(a), _, _]) => vec![[v[0], a, v[2]], [a, v[1], v[2]]],
        (2, [Some(a), Some(b), _]) => {
            // The corner at v1, and the rest with its shorter diagonal.
            let d1 = len(sub(p[v[0] as usize], p[b as usize]));
            let d2 = len(sub(p[a as usize], p[v[2] as usize]));
            if d1 <= d2 {
                vec![[a, v[1], b], [v[0], a, b], [v[0], b, v[2]]]
            } else {
                vec![[a, v[1], b], [v[0], a, v[2]], [a, b, v[2]]]
            }
        }
        (3, [Some(a), Some(b), Some(c)]) => {
            vec![[v[0], a, c], [a, v[1], b], [c, b, v[2]], [a, b, c]]
        }
        _ => vec![tri],
    }
}
