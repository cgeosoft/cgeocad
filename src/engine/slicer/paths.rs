use super::*;

/// Moves a loop `d` to its left (into the material). Returns None when the
/// loop disappears or flips.
pub(crate) fn offset(p: &[Vec2], d: f32) -> Option<Vec<Vec2>> {
    let n = p.len();
    let left = |a: Vec2, b: Vec2| (b - a).normalize_or_zero().perp();
    let out: Vec<Vec2> = (0..n)
        .map(|i| {
            let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
            let (n1, n2) = (left(a, b), left(b, c));
            let m = (n1 + n2).normalize_or_zero();
            let cos = m.dot(n1).max(0.3);
            b + m * (d / cos)
        })
        .collect();
    let (a0, a1) = (area(p), area(&out));
    // Inward offset shrinks outer loops (a > 0) and grows holes (a < 0).
    let shrank = a1.abs() < a0.abs();
    if a0.signum() != a1.signum() || shrank != (a0 > 0.0) || a1.abs() < d * d {
        return None;
    }
    // Reject loops that turned inside out at a narrow part.
    let back = out
        .iter()
        .zip(p)
        .filter(|(o, q)| (**o - **q).length() > d * 3.5)
        .count();
    if back * 4 > n {
        return None;
    }
    Some(out)
}

/// One layer before infill: outline loops, wall paths, region inside the walls.
pub(super) type LayerGeo = (Vec<Vec<Vec2>>, Vec<Path>, Vec<Vec<Vec2>>);

/// Runs `f` for 0..n on all cores and keeps the order.
pub(super) fn par_map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(16);
    let chunk = n.div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let f = &f;
        let handles: Vec<_> = (0..n)
            .step_by(chunk)
            .map(|start| {
                scope.spawn(move || (start..(start + chunk).min(n)).map(f).collect::<Vec<_>>())
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect()
    })
}

/// Wall loops, and the region inside the walls that gets infill.
pub(super) fn walls(loops: &[Vec<Vec2>], s: &Settings) -> (Vec<Path>, Vec<Vec<Vec2>>) {
    let lw = s.line_width;
    let mut paths = Vec::new();
    let mut inner: Vec<Vec<Vec2>> = loops.to_vec();
    for w in 0..s.walls {
        let d = lw * (w as f32 + 0.5);
        let mut next = Vec::new();
        for lp in loops {
            if let Some(o) = offset(lp, d) {
                let kind = if w == 0 {
                    Kind::OuterWall
                } else {
                    Kind::InnerWall
                };
                paths.push(Path {
                    kind,
                    pts: o,
                    closed: true,
                });
            }
            if let Some(o) = offset(lp, d + lw * 0.5) {
                next.push(o);
            }
        }
        inner = next;
    }
    (paths, inner)
}

/// Loops turned by an angle, with the y range of each loop.
pub(super) struct Shape {
    pub(super) loops: Vec<(Vec<Vec2>, f32, f32)>,
}

impl Shape {
    pub(super) fn new(loops: &[Vec<Vec2>], rot: Vec2) -> Shape {
        Shape {
            loops: loops
                .iter()
                .map(|l| {
                    let r: Vec<Vec2> = l.iter().map(|p| rot.rotate(*p)).collect();
                    let (lo, hi) = r.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| {
                        (lo.min(p.y), hi.max(p.y))
                    });
                    (r, lo, hi)
                })
                .collect(),
        }
    }

    pub(super) fn y_range(&self) -> (f32, f32) {
        self.loops.iter().fold((f32::MAX, f32::MIN), |(lo, hi), l| {
            (lo.min(l.1), hi.max(l.2))
        })
    }

    /// Inside intervals on the line at `y`, sorted. It counts windings, so a
    /// hole offset that crosses an outer offset in a thin wall adds no material.
    pub(super) fn scan(&self, y: f32) -> Vec<(f32, f32)> {
        let mut xs: Vec<(f32, i32)> = Vec::new();
        for (lp, lo, hi) in &self.loops {
            if y < *lo || y > *hi {
                continue;
            }
            let n = lp.len();
            for i in 0..n {
                let (a, b) = (lp[i], lp[(i + 1) % n]);
                if (a.y <= y) != (b.y <= y) {
                    let x = a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x);
                    // Material is on the left, so a downward edge enters it.
                    xs.push((x, if a.y > y { 1 } else { -1 }));
                }
            }
        }
        xs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out = Vec::new();
        let (mut winding, mut start) = (0, 0.0);
        for (x, step) in xs {
            let before = winding;
            winding += step;
            if before <= 0 && winding > 0 {
                start = x;
            } else if before > 0 && winding <= 0 && x > start {
                out.push((start, x));
            }
        }
        out
    }
}

pub(super) fn intersect(a: &[(f32, f32)], b: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        let (lo, hi) = (a[i].0.max(b[j].0), a[i].1.min(b[j].1));
        if hi > lo {
            out.push((lo, hi));
        }
        if a[i].1 < b[j].1 { i += 1 } else { j += 1 }
    }
    out
}

pub(super) fn subtract(a: &[(f32, f32)], b: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for &(mut lo, hi) in a {
        for &(blo, bhi) in b {
            if bhi <= lo || blo >= hi {
                continue;
            }
            if blo > lo {
                out.push((lo, blo));
            }
            lo = lo.max(bhi);
        }
        if hi > lo {
            out.push((lo, hi));
        }
    }
    out
}

/// Sparse infill and top/bottom skin for layer `li`. A spot is skin when one
/// of the `solid_layers` layers above or below has no material there.
pub(super) fn infill(geo: &[LayerGeo], li: usize, s: &Settings) -> Vec<Path> {
    let inner = &geo[li].2;
    if inner.is_empty() {
        return Vec::new();
    }
    let lw = s.line_width;
    let angle = if li.is_multiple_of(2) { 45f32 } else { -45f32 }.to_radians();
    let (rot, back) = (Vec2::from_angle(-angle), Vec2::from_angle(angle));
    let cur = Shape::new(inner, rot);

    // The neighbour layers; a missing one (past the model) means no material.
    let k = s.solid_layers as usize;
    let mut open = false;
    let mut near = Vec::new();
    for d in 1..=k {
        for j in [li.checked_sub(d), Some(li + d).filter(|&j| j < geo.len())] {
            match j {
                Some(j) => near.push(Shape::new(&geo[j].0, rot)),
                None => open = true,
            }
        }
    }
    // Intervals at `y` that have material in all neighbour layers.
    let core = |y: f32, cur: &[(f32, f32)]| -> Vec<(f32, f32)> {
        if open {
            return Vec::new();
        }
        near.iter()
            .fold(cur.to_vec(), |acc, sh| intersect(&acc, &sh.scan(y)))
    };

    let mut paths = Vec::new();
    let mut emit = |kind: Kind, y: f32, (a, b): (f32, f32)| {
        if b - a > lw * 0.3 {
            paths.push(Path {
                kind,
                pts: vec![back.rotate(Vec2::new(a, y)), back.rotate(Vec2::new(b, y))],
                closed: false,
            });
        }
    };
    let (ymin, ymax) = cur.y_range();
    // Lines sit on fixed grids so they line up from layer to layer.
    let mut y = (ymin / lw).ceil() * lw;
    while y <= ymax {
        let c = cur.scan(y);
        for iv in subtract(&c, &core(y, &c)) {
            emit(Kind::Solid, y, iv);
        }
        y += lw;
    }
    if s.infill > 0.0 {
        let spacing = lw / s.infill.clamp(0.01, 1.0);
        let mut y = (ymin / spacing).ceil() * spacing;
        while y <= ymax {
            let c = cur.scan(y);
            for iv in core(y, &c) {
                emit(Kind::Infill, y, iv);
            }
            y += spacing;
        }
    }
    paths
}
