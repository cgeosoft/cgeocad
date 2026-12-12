use super::*;
use crate::engine::DisjointSet as Sets;

/// An edge of the mesh between two faces of a possible round surface.
pub(super) struct Line {
    pub(super) tris: [u32; 2],
    /// One end of the edge.
    pub(super) v: u32,
    pub(super) dir: Vec3,
}

/// A flat face of the mesh: triangles that touch and are coplanar.
pub(super) struct Patch {
    pub(super) tris: Vec<u32>,
    pub(super) normal: Vec3,
    pub(super) area: f32,
}

/// One group of faces with a circle fit, before the groups of the same
/// hole join.
pub(super) struct Piece {
    pub(super) center: Vec2,
    pub(super) r: f32,
    pub(super) t0: f32,
    pub(super) t1: f32,
    /// Face area that points to the center, and away from it.
    pub(super) inward: f32,
    pub(super) outward: f32,
    /// The faces on the circle, as absolute 2D segments.
    pub(super) segments: Vec<(Vec2, Vec2)>,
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

pub(super) fn rounds_with(mesh: &Mesh, lean: Lean) -> Vec<Round> {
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
            flat.union(ta as usize, tb as usize);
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
    let mut index: HashMap<usize, u32> = HashMap::new();
    for (t, slot) in patch_of.iter_mut().enumerate() {
        let root = flat.find(t);
        let p = *index.entry(root).or_insert_with(|| {
            patches.push(Patch {
                tris: Vec::new(),
                normal: normals[root],
                area: 0.0,
            });
            (patches.len() - 1) as u32
        });
        *slot = p;
        patches[p as usize].tris.push(t as u32);
        patches[p as usize].area += crate::optimize::tri_area(mesh, t);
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
        let mut local: HashMap<u32, usize> = HashMap::new();
        for &i in &members {
            for t in lines[i].tris {
                let next = local.len();
                local.entry(patch_of[t as usize]).or_insert(next);
            }
        }
        let mut sets = Sets::new(local.len());
        let local_of = |i: usize| lines[i].tris.map(|t| local[&patch_of[t as usize]]);
        for &i in &members {
            let [a, b] = local_of(i);
            sets.union(a, b);
        }
        let mut comps: HashMap<usize, Vec<usize>> = HashMap::new();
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
                    join.union(i, j);
                }
            }
        }
        let mut merged: Vec<Option<Piece>> = Vec::new();
        merged.resize_with(parts.len(), || None);
        for (i, p) in parts.into_iter().enumerate() {
            let root = join.find(i);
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
pub(super) fn group_directions(dirs: &[Vec3], max_deg: f32) -> Vec<usize> {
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
pub(super) fn fit_tol(r: f32) -> f32 {
    0.002 * r + 0.003
}

/// Fits a circle to `pts`. When some points are not on one circle (for
/// example the corners of a slot that joins a hole), it keeps the circle
/// through three of the points that has the most points on it. At least
/// 70 % of the points must be on the circle. Returns the center and the
/// radius.
pub(super) fn fit_robust(pts: &[Vec2]) -> Option<(Vec2, f32)> {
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
pub(super) fn fit_circle(pts: &[Vec2]) -> Option<(Vec2, f32)> {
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
