use super::*;

/// The rotation from the joint frame of cuts across `axis` to the model
/// frame, for a part with bounding box size `size`. Also returns the model
/// axis of local x. The determinant is 1.
pub(super) fn rotation(axis: usize, size: Vec3) -> (Mat4, usize) {
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let along = if size[b] > size[a] { b } else { a };
    let x = Vec3::AXES[along];
    let y = Vec3::AXES[axis];
    let m = Mat4::from_cols(
        x.extend(0.0),
        y.extend(0.0),
        x.cross(y).extend(0.0),
        Vec4::W,
    );
    (m, along)
}

/// From local (x, y, z) to section coordinates (x, z, y): the cut axis
/// becomes z, so that `section()` cuts across it.
pub(super) const SWAP_YZ: Mat4 = Mat4::from_cols(Vec4::X, Vec4::Z, Vec4::Y, Vec4::W);

/// The part in section coordinates for cuts across one axis. A section at
/// `at` has its points in local x and local z.
pub(super) struct Frame {
    /// The model axis of local x.
    pub(super) along: usize,
    pub(super) sec: Mesh,
    pub(super) b: Bounds,
}

impl Frame {
    pub(super) fn new(mesh: &Mesh, axis: usize) -> Frame {
        let (m, along) = rotation(axis, bounds_or_zero(mesh).size());
        // The rotation has only 0, 1 and -1, so the transpose is the exact
        // inverse.
        let sec = transformed(mesh, SWAP_YZ * m.transpose());
        let b = bounds_or_zero(&sec);
        Frame { along, sec, b }
    }

    pub(super) fn section(&self, at: f32) -> Vec<Vec<Vec2>> {
        section(&self.sec, at)
    }
}

/// One connected region of a section: the outer loop first, then its holes.
pub(super) struct Region {
    pub(super) loops: Vec<Vec<Vec2>>,
    pub(super) area: f32,
    pub(super) perimeter: f32,
    pub(super) lo: Vec2,
    pub(super) hi: Vec2,
}

pub(super) fn perimeter(p: &[Vec2]) -> f32 {
    (0..p.len())
        .map(|i| p[i].distance(p[(i + 1) % p.len()]))
        .sum()
}

/// Sorts the section loops into regions. A hole goes to the smallest outer
/// loop around it.
pub(super) fn regions(loops: &[Vec<Vec2>]) -> Vec<Region> {
    let mut regs: Vec<Region> = loops
        .iter()
        .filter(|l| loop_area(l) > 0.0)
        .map(|l| {
            let lo = l.iter().fold(Vec2::INFINITY, |a, p| a.min(*p));
            let hi = l.iter().fold(Vec2::NEG_INFINITY, |a, p| a.max(*p));
            Region {
                loops: vec![l.clone()],
                area: loop_area(l),
                perimeter: perimeter(l),
                lo,
                hi,
            }
        })
        .collect();
    for h in loops.iter().filter(|l| loop_area(l) < 0.0) {
        let owner = regs
            .iter_mut()
            .filter(|r| inside(h[0], &r.loops[..1]))
            .min_by(|a, b| a.area.total_cmp(&b.area));
        if let Some(r) = owner {
            r.area += loop_area(h);
            r.perimeter += perimeter(h);
            r.loops.push(h.clone());
        }
    }
    regs
}

/// Even-odd test: true when `p` is inside the loops.
pub(super) fn inside(p: Vec2, loops: &[Vec<Vec2>]) -> bool {
    let mut c = false;
    for lp in loops {
        for i in 0..lp.len() {
            let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
            if (a.y > p.y) != (b.y > p.y) {
                let x = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
                if p.x < x {
                    c = !c;
                }
            }
        }
    }
    c
}

/// The distance from `p` to the nearest edge of the loops.
pub(super) fn dist(p: Vec2, loops: &[Vec<Vec2>]) -> f32 {
    let mut d = f32::INFINITY;
    for lp in loops {
        for i in 0..lp.len() {
            let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
            d = d.min(p.distance(a + ab * t));
        }
    }
    d
}

/// The values of a section that the cut cost uses.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Summary {
    pub(super) area: f32,
    pub(super) regions: usize,
    pub(super) holes: usize,
    /// Regions with a small area.
    pub(super) small: usize,
    /// Regions that are thin walls.
    pub(super) thin: usize,
}

pub(super) fn summarize(loops: &[Vec<Vec2>]) -> Summary {
    let regs = regions(loops);
    let total: f32 = regs.iter().map(|r| r.area).sum();
    let mut s = Summary {
        area: total,
        regions: regs.len(),
        holes: regs.iter().map(|r| r.loops.len() - 1).sum(),
        ..Summary::default()
    };
    for r in &regs {
        if r.area < SMALL_AREA.max(0.02 * total) {
            s.small += 1;
        } else if 2.0 * r.area / r.perimeter.max(1e-6) < THIN {
            s.thin += 1;
        }
    }
    s
}

// --- Cut search ------------------------------------------------------------

/// Bounds of the part in slabs of `STEP` along the cut axis, in a sparse
/// table, for fast size tests of the pieces. An entry is
/// [min x, min y, -max x, -max y] of the section coordinates, so that two
/// entries merge with `min`.
pub(super) struct Profile {
    /// Position of grid line 0: a multiple of `STEP`.
    pub(super) z0: f32,
    /// Level k has the merge of 2^k bins from each bin.
    pub(super) table: Vec<Vec<[f32; 4]>>,
}

pub(super) fn merge(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

/// The part of `poly` where `f` is not negative.
pub(super) fn clip_half(poly: &[Vec3], f: impl Fn(Vec3) -> f32) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for i in 0..poly.len() {
        let (u, w) = (poly[i], poly[(i + 1) % poly.len()]);
        let (fu, fw) = (f(u), f(w));
        if fu >= 0.0 {
            out.push(u);
        }
        if (fu >= 0.0) != (fw >= 0.0) {
            out.push(u + (w - u) * (fu / (fu - fw)));
        }
    }
    out
}

impl Profile {
    pub(super) fn new(fr: &Frame) -> Profile {
        let z0 = (fr.b.min.z / STEP).floor() * STEP;
        let n = (((fr.b.max.z - z0) / STEP).ceil() as usize).max(1);
        let mut bins = vec![[f32::INFINITY; 4]; n];
        let bin = |z: f32| (((z - z0) / STEP).floor().max(0.0) as usize).min(n - 1);
        let add = |e: &mut [f32; 4], p: Vec3| {
            *e = merge(*e, [p.x, p.y, -p.x, -p.y]);
        };
        for i in 0..fr.sec.triangles.len() {
            let t = fr.sec.tri(i);
            let lo = t[0].z.min(t[1].z).min(t[2].z);
            let hi = t[0].z.max(t[1].z).max(t[2].z);
            let (i0, i1) = (bin(lo), bin(hi));
            if i0 == i1 {
                t.iter().for_each(|p| add(&mut bins[i0], *p));
                continue;
            }
            for (k, e) in bins.iter_mut().enumerate().take(i1 + 1).skip(i0) {
                let a = z0 + k as f32 * STEP;
                let b = a + STEP;
                let p = clip_half(&t, |v| v.z - a);
                let p = clip_half(&p, |v| b - v.z);
                p.iter().for_each(|p| add(e, *p));
            }
        }
        let mut table = vec![bins];
        let mut w = 1;
        while 2 * w <= n {
            let prev = table.last().unwrap();
            let next = (0..=n - 2 * w)
                .map(|i| merge(prev[i], prev[i + w]))
                .collect();
            table.push(next);
            w *= 2;
        }
        Profile { z0, table }
    }

    /// The size in section x and y of the part between `lo` and `hi` on the
    /// cut axis, or `None` when there is no material.
    pub(super) fn cross(&self, lo: f32, hi: f32) -> Option<Vec2> {
        let n = self.table[0].len();
        let l = (((lo - self.z0) / STEP + 1e-3).floor().max(0.0) as usize).min(n - 1);
        let r = (((hi - self.z0) / STEP - 1e-3).ceil().max(0.0) as usize).clamp(l + 1, n);
        let k = (r - l).ilog2() as usize;
        let e = merge(self.table[k][l], self.table[k][r - (1 << k)]);
        (e[0] <= -e[2]).then(|| Vec2::new(-e[2] - e[0], -e[3] - e[1]))
    }
}

/// The cut search along one axis.
pub(super) struct Search {
    pub(super) fr: Frame,
    pub(super) prof: Profile,
    /// Section summaries by grid index.
    pub(super) cache: HashMap<i64, Summary>,
    /// Grid steps on each side that the "near a change" cost looks at.
    pub(super) near: i64,
}

impl Search {
    pub(super) fn new(mesh: &Mesh, axis: usize) -> Search {
        let fr = Frame::new(mesh, axis);
        let prof = Profile::new(&fr);
        Search {
            fr,
            prof,
            cache: HashMap::new(),
            near: (NEAR / STEP).ceil() as i64,
        }
    }

    pub(super) fn pos(&self, g: i64) -> f32 {
        self.prof.z0 + g as f32 * STEP
    }

    /// The first grid index after `z`.
    pub(super) fn next_grid(&self, z: f32) -> i64 {
        ((z - self.prof.z0) / STEP + 1e-3).floor() as i64 + 1
    }

    pub(super) fn summary(&mut self, g: i64) -> Summary {
        if let Some(s) = self.cache.get(&g) {
            return *s;
        }
        let s = summarize(&self.fr.section(self.pos(g)));
        self.cache.insert(g, s);
        s
    }

    /// True when the piece between `lo` and `hi`, longer by `room`, fits.
    pub(super) fn piece_fits(&self, lo: f32, hi: f32, room: f32, area: &Area) -> bool {
        let (lo, hi) = (lo.max(self.fr.b.min.z), hi.min(self.fr.b.max.z));
        match self.prof.cross(lo, hi) {
            Some(c) => fits_size(Vec3::new(hi - lo + room, c.x, c.y), area),
            None => true,
        }
    }

    /// The smallest number of pieces when the cuts can go anywhere on the
    /// grid. Each piece takes the longest length that fits. `None` when a
    /// thin slab of the part does not fit.
    pub(super) fn min_pieces(&self, area: &Area, room: f32) -> Option<usize> {
        let (lo, hi) = (self.fr.b.min.z, self.fr.b.max.z);
        let mut start = lo;
        for n in 1.. {
            if self.piece_fits(start, hi, 0.0, area) {
                return Some(n);
            }
            let mut end = None;
            let mut g = self.next_grid(start);
            while self.pos(g) < hi && self.piece_fits(start, self.pos(g), room, area) {
                end = Some(self.pos(g));
                g += 1;
            }
            start = end?;
        }
        None
    }

    /// The cost of a cut at grid index `g`. `amax` is the largest section
    /// area near the cut.
    pub(super) fn cost(&mut self, g: i64, amax: f32) -> f32 {
        let s = self.summary(g);
        let mut c = 1.0 - s.area / amax;
        c += 0.5 * s.regions.saturating_sub(1) as f32;
        c += 0.2 * s.holes as f32;
        c += 0.5 * (s.small + s.thin) as f32;
        let mut near = 0.0f32;
        for d in 1..=self.near {
            for h in [g - d, g + d] {
                let t = self.summary(h);
                let mut x = (t.area - s.area).abs() / amax;
                if t.regions != s.regions || t.holes != s.holes {
                    x += 0.25;
                }
                near = near.max(x);
            }
        }
        c + 0.5 * near.min(1.0)
    }

    /// The best cut positions for `n` pieces, or `None` when no positions in
    /// the windows make pieces that fit.
    pub(super) fn best(
        &mut self,
        n: usize,
        area: &Area,
        room: f32,
        min_len: f32,
    ) -> Option<Vec<f32>> {
        let (lo, hi) = (self.fr.b.min.z, self.fr.b.max.z);
        let plen = (hi - lo) / n as f32;
        let win = (WINDOW * plen).max(STEP);
        // For each cut: (grid index, cost) of each candidate.
        let mut layers: Vec<Vec<(i64, f32)>> = Vec::with_capacity(n - 1);
        for j in 1..n {
            let ideal = lo + plen * j as f32;
            let g0 = ((ideal - win - self.prof.z0) / STEP).ceil() as i64;
            let g1 = ((ideal + win - self.prof.z0) / STEP).floor() as i64;
            let gs: Vec<i64> = (g0..=g1)
                .filter(|&g| {
                    let p = self.pos(g);
                    p > lo + min_len && p < hi - min_len
                })
                .collect();
            let (&first, &last) = (gs.first()?, gs.last()?);
            let mut amax = 0.0f32;
            for g in first - self.near..=last + self.near {
                amax = amax.max(self.summary(g).area);
            }
            if amax <= 0.0 {
                amax = 1.0;
            }
            let layer = gs
                .iter()
                .map(|&g| {
                    let len = 0.5 * (self.pos(g) - ideal).abs() / win;
                    (g, self.cost(g, amax) + len)
                })
                .collect();
            layers.push(layer);
        }
        // Dynamic programming over the cuts: (total cost, index in the
        // layer before).
        let mut totals: Vec<Vec<(f32, usize)>> = Vec::with_capacity(layers.len());
        for (j, layer) in layers.iter().enumerate() {
            let row = layer
                .iter()
                .map(|&(g, c)| {
                    let p = self.pos(g);
                    if j == 0 {
                        let ok = self.piece_fits(lo, p, room, area);
                        return (if ok { c } else { f32::INFINITY }, usize::MAX);
                    }
                    let mut best = (f32::INFINITY, usize::MAX);
                    for (k, &(gp, _)) in layers[j - 1].iter().enumerate() {
                        let t = totals[j - 1][k].0;
                        let q = self.pos(gp);
                        if t + c < best.0 && q + min_len <= p && self.piece_fits(q, p, room, area) {
                            best = (t + c, k);
                        }
                    }
                    best
                })
                .collect();
            totals.push(row);
        }
        let last = layers.len() - 1;
        let (mut k, _) = layers[last]
            .iter()
            .enumerate()
            .filter(|(_, (g, _))| self.piece_fits(self.pos(*g), hi, 0.0, area))
            .map(|(k, _)| (k, totals[last][k].0))
            .filter(|(_, t)| t.is_finite())
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let mut ats = vec![0.0; layers.len()];
        for j in (0..layers.len()).rev() {
            ats[j] = self.pos(layers[j][k].0);
            k = totals[j][k].1;
        }
        Some(ats)
    }
}
