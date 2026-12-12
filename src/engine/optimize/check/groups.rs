use super::*;

// ---------------------------------------------------------------- groups

pub(crate) use crate::engine::DisjointSet as Sets;

/// The vertices of a set of triangles, welded: vertices on the same point
/// of the `WELD` grid get one id (the first vertex index).
pub(crate) struct Weld(HashMap<u32, u32>);

impl Weld {
    pub(crate) fn new(mesh: &Mesh, tris: &[u32]) -> Weld {
        let mut by_key: HashMap<[i64; 3], u32> = HashMap::new();
        let mut map = HashMap::new();
        for &t in tris {
            for v in mesh.triangles[t as usize] {
                map.entry(v).or_insert_with(|| {
                    let p = mesh.vertices[v as usize] / WELD;
                    let key = [p.x.round() as i64, p.y.round() as i64, p.z.round() as i64];
                    *by_key.entry(key).or_insert(v)
                });
            }
        }
        Weld(map)
    }

    /// The welded corners of triangle `t`.
    pub(crate) fn tri(&self, mesh: &Mesh, t: u32) -> [u32; 3] {
        mesh.triangles[t as usize].map(|v| self.0[&v])
    }

    /// The welded edges of triangle `t`, in its direction. An edge that the
    /// weld makes zero long is not in the list.
    pub(crate) fn edges(&self, mesh: &Mesh, t: u32) -> impl Iterator<Item = (u32, u32)> {
        let tv = self.tri(mesh, t);
        (0..3)
            .map(move |k| (tv[k], tv[(k + 1) % 3]))
            .filter(|(a, b)| a != b)
    }
}

/// Groups the triangles `tris` that share a vertex (`overhang.py`).
pub(crate) fn vertex_groups(mesh: &Mesh, tris: &[u32]) -> Vec<Vec<u32>> {
    let weld = Weld::new(mesh, tris);
    let mut sets = Sets::new(tris.len());
    let mut first: HashMap<u32, usize> = HashMap::new();
    for (i, &t) in tris.iter().enumerate() {
        for v in weld.tri(mesh, t) {
            match first.get(&v) {
                Some(&j) => sets.join(j, i),
                None => {
                    first.insert(v, i);
                }
            }
        }
    }
    sets.groups(tris)
}

/// Groups the level triangles `tris` that share an edge and lie at the
/// same height.
pub(crate) fn coplanar_groups(mesh: &Mesh, tris: &[u32]) -> Vec<Vec<u32>> {
    let z = |t: u32| {
        let [a, b, c] = mesh.tri(t as usize);
        (a.z + b.z + c.z) / 3.0
    };
    let weld = Weld::new(mesh, tris);
    let mut sets = Sets::new(tris.len());
    let mut first: HashMap<(u32, u32), usize> = HashMap::new();
    for (i, &t) in tris.iter().enumerate() {
        for (a, b) in weld.edges(mesh, t) {
            let e = (a.min(b), a.max(b));
            match first.get(&e) {
                Some(&j) => {
                    if (z(tris[j]) - z(t)).abs() < SAME_Z {
                        sets.join(j, i);
                    }
                }
                None => {
                    first.insert(e, i);
                }
            }
        }
    }
    sets.groups(tris)
}

// ---------------------------------------------------------------- outlines

/// The edges of `tris` that only one triangle of the set uses, with the
/// direction of that triangle. The vertices are welded (`Weld`).
pub(crate) fn outline_edges(mesh: &Mesh, tris: &[u32]) -> Vec<(u32, u32)> {
    let weld = Weld::new(mesh, tris);
    let mut count: HashMap<(u32, u32), u32> = HashMap::new();
    for &t in tris {
        for (a, b) in weld.edges(mesh, t) {
            *count.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut out = Vec::new();
    for &t in tris {
        for (a, b) in weld.edges(mesh, t) {
            if count[&(a.min(b), a.max(b))] == 1 {
                out.push((a, b));
            }
        }
    }
    out
}

/// The total length of the outline of `tris` (mm).
pub(crate) fn outline_length(mesh: &Mesh, tris: &[u32]) -> f32 {
    outline_edges(mesh, tris)
        .iter()
        .map(|&(a, b)| mesh.vertices[a as usize].distance(mesh.vertices[b as usize]))
        .sum()
}

/// The outline of the triangles `tris`: closed loops of vertex indices, in
/// the direction of the triangles. Also returns the vertices where more
/// than one loop meets (pinch points).
pub(crate) fn outline_loops(mesh: &Mesh, tris: &[u32]) -> (Vec<Vec<u32>>, HashSet<u32>) {
    let edges = outline_edges(mesh, tris);
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(a, b) in &edges {
        next.entry(a).or_default().push(b);
    }
    let pinch: HashSet<u32> = next
        .iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(k, _)| *k)
        .collect();
    let mut starts: Vec<u32> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut loops = Vec::new();
    for s in starts {
        while let Some(b) = next.get_mut(&s).and_then(Vec::pop) {
            let mut lp = vec![s];
            let mut cur = b;
            let mut closed = false;
            for _ in 0..=edges.len() {
                if cur == s {
                    closed = true;
                    break;
                }
                lp.push(cur);
                match next.get_mut(&cur).and_then(Vec::pop) {
                    Some(n) => cur = n,
                    None => break,
                }
            }
            if closed && lp.len() >= 3 {
                loops.push(lp);
            }
        }
    }
    (loops, pinch)
}

/// The turn of the outline at `v` (from `a`, to `b`) in degrees, seen
/// from above. `None` for an edge shorter than 1e-6 mm.
pub(crate) fn turn_deg(a: Vec2, v: Vec2, b: Vec2) -> Option<f32> {
    let (u, w) = (v - a, b - v);
    let (lu, lw) = (u.length(), w.length());
    if lu < 1e-6 || lw < 1e-6 {
        return None;
    }
    Some((u.dot(w) / (lu * lw)).clamp(-1.0, 1.0).acos().to_degrees())
}

/// True for a turn of an outline on an arc.
pub(crate) fn is_arc(deg: f32) -> bool {
    deg > ARC_MIN && deg < ARC_MAX
}

/// The number of points of the closed loop `pts` that are on an arc.
pub(crate) fn arc_points(pts: &[Vec2]) -> usize {
    let n = pts.len();
    if n < 3 {
        return 0;
    }
    (0..n)
        .filter(|&i| turn_deg(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]).is_some_and(is_arc))
        .count()
}

/// The number of outline points of the triangles `tris` that are on an
/// arc. Pinch points do not count (`overhang.py`). A point counts only when
/// the point before or after it is also on an arc: one small turn is a
/// corner, not a round outline. For example, a bridge that ends at a curved
/// wall can touch the curve on one short segment.
pub(crate) fn group_arcs(mesh: &Mesh, tris: &[u32]) -> usize {
    let (loops, pinch) = outline_loops(mesh, tris);
    let xy = |v: u32| mesh.vertices[v as usize].truncate();
    let mut n = 0;
    for lp in &loops {
        let m = lp.len();
        let on: Vec<bool> = (0..m)
            .map(|i| {
                !pinch.contains(&lp[i])
                    && turn_deg(xy(lp[(i + m - 1) % m]), xy(lp[i]), xy(lp[(i + 1) % m]))
                        .is_some_and(is_arc)
            })
            .collect();
        n += (0..m)
            .filter(|&i| on[i] && (on[(i + m - 1) % m] || on[(i + 1) % m]))
            .count();
    }
    n
}

// ---------------------------------------------------------------- 2D

/// True when `p` is inside the loops (even-odd rule).
pub(crate) fn inside(p: Vec2, loops: &[Vec<Vec2>]) -> bool {
    loops.iter().filter(|l| inside_loop(p, l)).count() % 2 == 1
}

/// True when `p` is inside the closed loop `l`.
pub(crate) fn inside_loop(p: Vec2, l: &[Vec2]) -> bool {
    let mut c = false;
    let n = l.len();
    for i in 0..n {
        let (a, b) = (l[(i + n - 1) % n], l[i]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            c = !c;
        }
    }
    c
}

/// The distance from `p` to the segment `a`-`b`.
pub(crate) fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let d = b - a;
    let ll = d.length_squared();
    let s = if ll == 0.0 {
        0.0
    } else {
        ((p - a).dot(d) / ll).clamp(0.0, 1.0)
    };
    p.distance(a + d * s)
}

/// The distance from `p` to the closed loop `l`.
pub(crate) fn loop_dist(p: Vec2, l: &[Vec2]) -> f32 {
    let n = l.len();
    (0..n)
        .map(|i| seg_dist(p, l[(i + n - 1) % n], l[i]))
        .fold(f32::MAX, f32::min)
}

/// True when the segments `a`-`b` and `c`-`d` cross or touch.
pub(crate) fn segs_cross(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let o = |p: Vec2, q: Vec2, r: Vec2| (q - p).perp_dot(r - p);
    let (d1, d2) = (o(c, d, a), o(c, d, b));
    let (d3, d4) = (o(a, b, c), o(a, b, d));
    (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0)
}

/// The distance between the segments `a`-`b` and `c`-`d`.
pub(crate) fn seg_seg_dist(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> f32 {
    if segs_cross(a, b, c, d) {
        return 0.0;
    }
    seg_dist(a, c, d)
        .min(seg_dist(b, c, d))
        .min(seg_dist(c, a, b))
        .min(seg_dist(d, a, b))
}

/// The smallest and the largest point of `pts`.
pub(crate) fn bbox(pts: &[Vec2]) -> (Vec2, Vec2) {
    pts.iter().fold(
        (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}

/// The convex hull of `pts`, counter clockwise.
pub(crate) fn hull(pts: &[Vec2]) -> Vec<Vec2> {
    let mut p: Vec<Vec2> = pts.to_vec();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup_by(|a, b| a.distance(*b) < 1e-6);
    if p.len() < 3 {
        return p;
    }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
    let mut h: Vec<Vec2> = Vec::with_capacity(p.len() * 2);
    // The lower hull from left to right, then the upper hull from right to
    // left. The upper hull does not remove points of the lower hull: two
    // points with the largest x (a straight edge on the right) stay.
    let mut floor = 2;
    for (k, &q) in p.iter().chain(p.iter().rev().skip(1)).enumerate() {
        if k == p.len() {
            floor = h.len() + 1;
        }
        while h.len() >= floor && cross(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
            h.pop();
        }
        h.push(q);
    }
    h.pop();
    h
}

/// A rectangle: center `c`, unit axis `u`, and half sizes along `u` and
/// along `u.perp()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub c: Vec2,
    pub u: Vec2,
    pub half: Vec2,
}

impl Rect {
    /// An axis-aligned rectangle from `lo` to `hi`.
    pub fn aligned(lo: Vec2, hi: Vec2) -> Rect {
        Rect {
            c: (lo + hi) * 0.5,
            u: Vec2::X,
            half: (hi - lo) * 0.5,
        }
    }

    pub fn v(&self) -> Vec2 {
        self.u.perp()
    }

    /// The corners, counter clockwise.
    pub fn corners(&self) -> Vec<Vec2> {
        let (u, v) = (self.u * self.half.x, self.v() * self.half.y);
        vec![
            self.c - u - v,
            self.c + u - v,
            self.c + u + v,
            self.c - u + v,
        ]
    }

    /// The short side.
    pub fn width(&self) -> f32 {
        2.0 * self.half.min_element()
    }

    /// The long side.
    pub fn length(&self) -> f32 {
        2.0 * self.half.max_element()
    }

    pub fn area(&self) -> f32 {
        4.0 * self.half.x * self.half.y
    }

    /// True when `p` is in the rectangle or on its edge.
    pub fn contains(&self, p: Vec2) -> bool {
        let d = p - self.c;
        d.dot(self.u).abs() <= self.half.x + 1e-5 && d.dot(self.v()).abs() <= self.half.y + 1e-5
    }

    /// The distance from the rectangle to the closed loop `l` (0 when they
    /// touch or overlap).
    pub fn dist_to_loop(&self, l: &[Vec2]) -> f32 {
        let k = self.corners();
        let n = l.len();
        let mut best = f32::MAX;
        for i in 0..n {
            let (a, b) = (l[(i + n - 1) % n], l[i]);
            if self.contains(a) || self.contains(b) {
                return 0.0;
            }
            for j in 0..4 {
                best = best.min(seg_seg_dist(a, b, k[j], k[(j + 1) % 4]));
            }
        }
        best
    }
}

/// The bounding rectangle of `pts` with the smallest area (rotating
/// calipers on the convex hull). When the axis-aligned box is less than 1 %
/// larger, it is the result, so that a circle gets a square along x and y.
pub fn min_rect(pts: &[Vec2]) -> Option<Rect> {
    if pts.is_empty() {
        return None;
    }
    let (lo, hi) = bbox(pts);
    let aligned = Rect::aligned(lo, hi);
    let h = hull(pts);
    if h.len() < 3 {
        return Some(aligned);
    }
    let mut best = aligned;
    let mut best_area = f32::MAX;
    for i in 0..h.len() {
        let e = h[(i + 1) % h.len()] - h[i];
        if e.length() < 1e-6 {
            continue;
        }
        let u = e.normalize();
        let v = u.perp();
        let (mut ulo, mut uhi, mut vlo, mut vhi) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in &h {
            let (a, b) = (p.dot(u), p.dot(v));
            ulo = ulo.min(a);
            uhi = uhi.max(a);
            vlo = vlo.min(b);
            vhi = vhi.max(b);
        }
        let area = (uhi - ulo) * (vhi - vlo);
        if area < best_area {
            best_area = area;
            best = Rect {
                c: u * (ulo + uhi) * 0.5 + v * (vlo + vhi) * 0.5,
                u,
                half: Vec2::new((uhi - ulo) * 0.5, (vhi - vlo) * 0.5),
            };
        }
    }
    if aligned.area() <= best_area * 1.01 + 1e-6 {
        return Some(aligned);
    }
    Some(best)
}
