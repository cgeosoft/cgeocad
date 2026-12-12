use super::*;

/// True when the closed meshes `a` and `b` share volume. Meshes that only
/// touch (a lid that sits on a box) do not overlap.
///
/// The test: the bounding boxes overlap with a volume. Then either the
/// surfaces cross (an edge of one mesh goes through a triangle of the
/// other, with one mesh made a little smaller so that faces that touch do
/// not count), or a point just inside one mesh is inside the other mesh
/// (one mesh contains the other).
pub fn overlap(a: &Mesh, b: &Mesh) -> bool {
    let (Some(sa), Some(sb)) = (Solid::new(a), Solid::new(b)) else {
        return false;
    };
    let lo = sa.lo.max(sb.lo);
    let hi = sa.hi.min(sb.hi);
    if (hi - lo).min_element() <= TOUCH {
        return false;
    }
    let small = sa.shrunk();
    crosses(&small, &sb, lo, hi)
        || crosses(&sb, &small, lo, hi)
        || points_inside(&sa, &sb, lo, hi)
        || points_inside(&sb, &sa, lo, hi)
}

/// Groups of parts that are joined by overlap, in the order of the first
/// part of each group. Each part is in exactly one group.
pub fn overlap_groups(meshes: &[&Mesh]) -> Vec<Vec<usize>> {
    let n = meshes.len();
    let boxes: Vec<Option<(glam::Vec3, glam::Vec3)>> = meshes
        .iter()
        .map(|m| m.bounds().map(|b| (b.min, b.max)))
        .collect();
    let mut ds = crate::engine::DisjointSet::new(n);
    for i in 0..n {
        for j in i + 1..n {
            let (Some(bi), Some(bj)) = (boxes[i], boxes[j]) else {
                continue;
            };
            let gap = bi.1.min(bj.1) - bi.0.max(bj.0);
            if gap.min_element() as f64 <= TOUCH {
                continue;
            }
            if ds.find(i) != ds.find(j) && overlap(meshes[i], meshes[j]) {
                ds.union(i, j);
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut index: HashMap<usize, usize> = HashMap::new();
    for i in 0..n {
        let r = ds.find(i);
        let g = *index.entry(r).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[g].push(i);
    }
    groups
}

/// A mesh in f64 with its bounding box.
pub(super) struct Solid {
    pub(super) pts: Vec<DVec3>,
    pub(super) tris: Vec<[usize; 3]>,
    pub(super) lo: DVec3,
    pub(super) hi: DVec3,
}

impl Solid {
    pub(super) fn new(mesh: &Mesh) -> Option<Solid> {
        let pts: Vec<DVec3> = mesh.vertices.iter().map(|v| v.as_dvec3()).collect();
        let (lo, hi) = bounds(&pts)?;
        let tris = mesh
            .triangles
            .iter()
            .map(|t| t.map(|i| i as usize))
            .collect();
        Some(Solid { pts, tris, lo, hi })
    }

    pub(super) fn tri(&self, i: usize) -> [DVec3; 3] {
        self.tris[i].map(|v| self.pts[v])
    }

    pub(super) fn tri_box(&self, i: usize) -> (DVec3, DVec3) {
        let [a, b, c] = self.tri(i);
        (a.min(b).min(c), a.max(b).max(c))
    }

    /// The solid with each point moved inside by `SHRINK`, along the mean
    /// normal (weighted by angle) of its triangles.
    pub(super) fn shrunk(&self) -> Solid {
        let mut normals = vec![DVec3::ZERO; self.pts.len()];
        for t in &self.tris {
            let p = t.map(|v| self.pts[v]);
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            for k in 0..3 {
                let u = (p[(k + 1) % 3] - p[k]).normalize_or_zero();
                let w = (p[(k + 2) % 3] - p[k]).normalize_or_zero();
                normals[t[k]] += n * u.dot(w).clamp(-1.0, 1.0).acos();
            }
        }
        let pts: Vec<DVec3> = self
            .pts
            .iter()
            .zip(&normals)
            .map(|(p, n)| *p - n.normalize_or_zero() * SHRINK)
            .collect();
        let (lo, hi) = bounds(&pts).unwrap_or((self.lo, self.hi));
        Solid {
            pts,
            tris: self.tris.clone(),
            lo,
            hi,
        }
    }

    /// True when `p` is inside the solid: an odd number of crossings on at
    /// least two of three rays.
    pub(super) fn contains(&self, rays: &[Rays], p: DVec3) -> bool {
        let mut votes = 0;
        for (k, r) in rays.iter().enumerate() {
            let cell = r.grid.cell_of(DVec3::new(p.dot(r.u), p.dot(r.w), 0.0));
            let mut hits = 0;
            if let Some(cell) = cell {
                let (o, d) = (p.as_vec3(), r.dir.as_vec3());
                for &t in &r.grid.cells[cell] {
                    let tri = self.tri(t as usize).map(|v| v.as_vec3());
                    if ray_triangle(o, d, tri).is_some() {
                        hits += 1;
                    }
                }
            }
            if hits % 2 == 1 {
                votes += 1;
            }
            // Stop when the result is known.
            if votes >= 2 || votes + (rays.len() - k - 1) < 2 {
                break;
            }
        }
        votes >= 2
    }

    /// The ray lookup of `contains`, for three fixed ray directions.
    pub(super) fn rays(&self) -> Vec<Rays> {
        let margin = 1e-6 * (self.hi - self.lo).max_element() + 1e-9;
        [
            DVec3::new(0.267, 0.534, 0.802),
            DVec3::new(-0.625, 0.282, 0.728),
            DVec3::new(0.431, -0.786, 0.444),
        ]
        .map(|d| {
            let dir = d.normalize();
            let (u, w) = dir.any_orthonormal_pair();
            let flat = |p: DVec3| DVec3::new(p.dot(u), p.dot(w), 0.0);
            let boxes: Vec<(DVec3, DVec3)> = (0..self.tris.len())
                .map(|i| {
                    let [a, b, c] = self.tri(i).map(flat);
                    (a.min(b).min(c) - margin, a.max(b).max(c) + margin)
                })
                .collect();
            let (lo, hi) = boxes.iter().fold((DVec3::MAX, DVec3::MIN), |(l, h), b| {
                (l.min(b.0), h.max(b.1))
            });
            let mut grid = Grid::new(lo, hi, boxes.len());
            for (i, b) in boxes.iter().enumerate() {
                grid.insert(b.0, b.1, i as u32);
            }
            Rays { dir, u, w, grid }
        })
        .into()
    }
}

/// The triangles of a solid seen along one ray direction.
pub(super) struct Rays {
    pub(super) dir: DVec3,
    /// Two axes at right angles to `dir`.
    pub(super) u: DVec3,
    pub(super) w: DVec3,
    /// The triangles by their box in (u, w).
    pub(super) grid: Grid,
}

/// A uniform grid of cells over a box. Each cell lists the items whose box
/// touches it.
pub(super) struct Grid {
    pub(super) lo: DVec3,
    pub(super) cell: DVec3,
    pub(super) n: [usize; 3],
    pub(super) cells: Vec<Vec<u32>>,
}

impl Grid {
    /// A grid over `lo..hi` with about `count` cells. An axis with no size
    /// gets one cell.
    pub(super) fn new(lo: DVec3, hi: DVec3, count: usize) -> Grid {
        let size = (hi - lo).max(DVec3::ZERO);
        let tiny = 1e-9 * size.max_element().max(1e-9);
        let used: Vec<f64> = size.to_array().into_iter().filter(|s| *s > tiny).collect();
        let count = count.clamp(1, 1 << 18) as f64;
        let h = if used.is_empty() {
            1.0
        } else {
            (used.iter().product::<f64>() / count).powf(1.0 / used.len() as f64)
        };
        let n = size.to_array().map(|s| {
            if s > tiny {
                (s / h).ceil().clamp(1.0, 256.0) as usize
            } else {
                1
            }
        });
        let cell = DVec3::new(
            size.x.max(tiny) / n[0] as f64,
            size.y.max(tiny) / n[1] as f64,
            size.z.max(tiny) / n[2] as f64,
        );
        Grid {
            lo,
            cell,
            n,
            cells: vec![Vec::new(); n[0] * n[1] * n[2]],
        }
    }

    /// The cell index range on each axis for the box `lo..hi`, clamped to
    /// the grid. None when the box is outside.
    pub(super) fn span(&self, lo: DVec3, hi: DVec3) -> Option<[(usize, usize); 3]> {
        let mut out = [(0, 0); 3];
        for (k, o) in out.iter_mut().enumerate() {
            let a = ((lo[k] - self.lo[k]) / self.cell[k]).floor();
            let b = ((hi[k] - self.lo[k]) / self.cell[k]).floor();
            let top = (self.n[k] - 1) as f64;
            if b < 0.0 || a > top {
                return None;
            }
            *o = (a.max(0.0) as usize, b.min(top) as usize);
        }
        Some(out)
    }

    pub(super) fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.n[1] + y) * self.n[0] + x
    }

    pub(super) fn insert(&mut self, lo: DVec3, hi: DVec3, id: u32) {
        if let Some(s) = self.span(lo, hi) {
            for z in s[2].0..=s[2].1 {
                for y in s[1].0..=s[1].1 {
                    for x in s[0].0..=s[0].1 {
                        let i = self.index(x, y, z);
                        self.cells[i].push(id);
                    }
                }
            }
        }
    }

    /// The cells that touch the box `lo..hi`.
    pub(super) fn cells_in(&self, lo: DVec3, hi: DVec3) -> Vec<usize> {
        let mut out = Vec::new();
        if let Some(s) = self.span(lo, hi) {
            for z in s[2].0..=s[2].1 {
                for y in s[1].0..=s[1].1 {
                    for x in s[0].0..=s[0].1 {
                        out.push(self.index(x, y, z));
                    }
                }
            }
        }
        out
    }

    pub(super) fn cell_of(&self, p: DVec3) -> Option<usize> {
        let s = self.span(p, p)?;
        Some(self.index(s[0].0, s[1].0, s[2].0))
    }
}

/// True when an edge of `a` goes through a triangle of `b`. Only the parts
/// in the box `lo..hi` (the overlap of the two bounding boxes) count.
pub(super) fn crosses(a: &Solid, b: &Solid, lo: DVec3, hi: DVec3) -> bool {
    let (lo, hi) = (lo - TOUCH, hi + TOUCH);
    let hits = |(l, h): (DVec3, DVec3)| l.cmple(hi).all() && h.cmpge(lo).all();
    let ids: Vec<usize> = (0..b.tris.len()).filter(|&i| hits(b.tri_box(i))).collect();
    if ids.is_empty() {
        return false;
    }
    let mut grid = Grid::new(lo, hi, ids.len());
    for &i in &ids {
        let (l, h) = b.tri_box(i);
        grid.insert(l, h, i as u32);
    }
    let mut mark = vec![0u32; b.tris.len()];
    let mut stamp = 0u32;
    for t in &a.tris {
        for k in 0..3 {
            let (i, j) = (t[k], t[(k + 1) % 3]);
            // In a closed mesh each edge is in two triangles: test it once.
            if i > j {
                continue;
            }
            let (p, q) = (a.pts[i], a.pts[j]);
            let (el, eh) = (p.min(q), p.max(q));
            if !hits((el, eh)) {
                continue;
            }
            stamp += 1;
            for cell in grid.cells_in(el, eh) {
                for &id in &grid.cells[cell] {
                    let id = id as usize;
                    if mark[id] == stamp {
                        continue;
                    }
                    mark[id] = stamp;
                    if edge_crosses(p, q, b.tri(id)) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// True when the segment `p`-`q` goes through the triangle: the ends are
/// on different sides of its plane, and the point where it crosses the
/// plane is in the triangle or on its border.
pub(super) fn edge_crosses(p: DVec3, q: DVec3, [a, b, c]: [DVec3; 3]) -> bool {
    let n = (b - a).cross(c - a);
    let dp = n.dot(p - a);
    let dq = n.dot(q - a);
    if dp * dq >= 0.0 {
        return false;
    }
    let x = p + (q - p) * (dp / (dp - dq));
    (b - a).cross(x - a).dot(n) >= 0.0
        && (c - b).cross(x - b).dot(n) >= 0.0
        && (a - c).cross(x - c).dot(n) >= 0.0
}

/// True when a point just inside `a` (the center of a triangle, moved by
/// `DELTA` against its normal) is inside `b`. Only points in the box
/// `lo..hi` count.
pub(super) fn points_inside(a: &Solid, b: &Solid, lo: DVec3, hi: DVec3) -> bool {
    let mut rays: Option<Vec<Rays>> = None;
    for i in 0..a.tris.len() {
        let [p, q, r] = a.tri(i);
        let n = (q - p).cross(r - p);
        let len = n.length();
        if len <= 1e-12 {
            continue;
        }
        let c = (p + q + r) / 3.0 - n / len * DELTA;
        if !(c.cmpge(lo).all() && c.cmple(hi).all()) {
            continue;
        }
        let rays = rays.get_or_insert_with(|| b.rays());
        if b.contains(rays, c) {
            return true;
        }
    }
    false
}

/// The smallest and the largest corner of `pts`.
pub(super) fn bounds(pts: &[DVec3]) -> Option<(DVec3, DVec3)> {
    let first = *pts.first()?;
    Some(
        pts.iter()
            .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))),
    )
}
