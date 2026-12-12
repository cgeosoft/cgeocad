use super::overlap::bounds;
use super::*;

/// Values of a part that do not change when the part moves or turns. A
/// part and its mirror image have different values (`hand`), unless the
/// part is the same as its mirror image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Signature {
    /// Volume in mm³.
    pub volume: f64,
    /// Surface area in mm².
    pub area: f64,
    /// The principal moments of inertia (density 1), smallest first.
    pub moments: [f64; 3],
    /// The size along each principal axis, in the order of `moments`. When
    /// two moments are equal, their axes are not unique: then both values
    /// are the diameter about the third axis (two times the largest
    /// distance from it). When all three are equal, all values are the
    /// diameter about the center of mass.
    pub extents: [f64; 3],
    /// Two values that change sign in the mirror image: v1 v2 v3 and T123,
    /// with T the third moments in the right-handed principal frame (in
    /// units of the radius of gyration) and v_i = T_ijj. Both are 0 for a
    /// part that is the same as its mirror image, and when two moments are
    /// equal.
    pub hand: [f64; 2],
}

/// The signature of `mesh`, a closed solid.
pub fn signature(mesh: &Mesh) -> Signature {
    let pts: Vec<DVec3> = mesh.vertices.iter().map(|v| v.as_dvec3()).collect();
    let tris: Vec<[usize; 3]> = mesh
        .triangles
        .iter()
        .map(|t| t.map(|i| i as usize))
        .collect();
    let mut sig = Signature {
        volume: 0.0,
        area: 0.0,
        moments: [0.0; 3],
        extents: [0.0; 3],
        hand: [0.0; 2],
    };
    let Some((lo, hi)) = bounds(&pts) else {
        return sig;
    };

    // Volume, center of mass and area. Each triangle makes a tetrahedron
    // with the origin; `det` is 6 times its signed volume.
    let o = (lo + hi) * 0.5;
    let mut dets = 0.0;
    let mut first = DVec3::ZERO;
    for t in &tris {
        let [a, b, c] = t.map(|i| pts[i] - o);
        let det = a.dot(b.cross(c));
        dets += det;
        first += (a + b + c) * det;
        sig.area += (b - a).cross(c - a).length() * 0.5;
    }
    let size = (hi - lo).max_element();
    if dets.abs() <= 1e-9 * size.powi(3) {
        // Not a solid.
        let mut e = (hi - lo).to_array();
        e.sort_by(f64::total_cmp);
        sig.extents = e;
        return sig;
    }
    let com = o + first / (4.0 * dets);
    sig.volume = dets.abs() / 6.0;

    // Second moments about the center of mass, per unit volume. For a
    // tetrahedron (0, a, b, c): ∫ x_i x_j dV = det / 120 (S_i S_j + Q_ij),
    // with S = a + b + c and Q = aaᵀ + bbᵀ + ccᵀ.
    let mut cov = [[0.0; 3]; 3];
    for t in &tris {
        let [a, b, c] = t.map(|i| (pts[i] - com).to_array());
        let det = DVec3::from(a).dot(DVec3::from(b).cross(DVec3::from(c)));
        for (i, row) in cov.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                let s = (a[i] + b[i] + c[i]) * (a[j] + b[j] + c[j]);
                *v += det * (s + a[i] * a[j] + b[i] * b[j] + c[i] * c[j]);
            }
        }
    }
    for v in cov.iter_mut().flatten() {
        *v /= 20.0 * dets;
    }
    let (mu, axes) = eigen(cov);
    let tr = mu[0] + mu[1] + mu[2];
    sig.moments = mu.map(|m| sig.volume * (tr - m));
    let eq01 = mu[0] - mu[1] <= DEGEN * tr;
    let eq12 = mu[1] - mu[2] <= DEGEN * tr;

    // The coordinates in the principal frame (right-handed).
    let e = [axes[0], axes[1], axes[0].cross(axes[1])];
    let ys: Vec<DVec3> = pts
        .iter()
        .map(|p| {
            let d = *p - com;
            DVec3::new(d.dot(e[0]), d.dot(e[1]), d.dot(e[2]))
        })
        .collect();
    let range = |k: usize| {
        let (l, h) = ys
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), y| (l.min(y[k]), h.max(y[k])));
        h - l
    };
    let diameter = |f: fn(DVec3) -> f64| 2.0 * ys.iter().map(|y| f(*y)).fold(0.0, f64::max);
    sig.extents = match (eq01, eq12) {
        (true, true) => [diameter(|y| y.length()); 3],
        (true, false) => {
            let r = diameter(|y| y.truncate().length());
            [r, r, range(2)]
        }
        (false, true) => {
            let r = diameter(|y| (y.y * y.y + y.z * y.z).sqrt());
            [range(0), r, r]
        }
        (false, false) => [range(0), range(1), range(2)],
    };
    if !(eq01 || eq12) {
        sig.hand = handedness(&ys, &tris, tr.sqrt());
    }
    sig
}

/// The handedness values of `Signature::hand`. `ys` are the points in the
/// principal frame, `r` is the radius of gyration.
pub(super) fn handedness(ys: &[DVec3], tris: &[[usize; 3]], r: f64) -> [f64; 2] {
    // For a tetrahedron (0, a, b, c):
    // ∫ x_i x_j x_k dV = det / 120 (S_i S_j S_k + S_i Q_jk + S_j Q_ik
    //                    + S_k Q_ij + 2 R_ijk),
    // with R = Σ over a, b, c of p_i p_j p_k.
    let mut m = [[[0.0; 3]; 3]; 3];
    let mut dets = 0.0;
    for t in tris {
        let p = t.map(|i| ys[i] / r);
        let det = p[0].dot(p[1].cross(p[2]));
        dets += det;
        let p = p.map(|v| v.to_array());
        let s: [f64; 3] = std::array::from_fn(|i| p[0][i] + p[1][i] + p[2][i]);
        let q = |i: usize, j: usize| p.iter().map(|v| v[i] * v[j]).sum::<f64>();
        let rr = |i: usize, j: usize, k: usize| p.iter().map(|v| v[i] * v[j] * v[k]).sum::<f64>();
        for (i, mi) in m.iter_mut().enumerate() {
            for (j, mij) in mi.iter_mut().enumerate() {
                for (k, v) in mij.iter_mut().enumerate() {
                    let sum = s[i] * s[j] * s[k]
                        + s[i] * q(j, k)
                        + s[j] * q(i, k)
                        + s[k] * q(i, j)
                        + 2.0 * rr(i, j, k);
                    *v += det * sum;
                }
            }
        }
    }
    // Per unit volume: the volume is dets / 6.
    let t = |i: usize, j: usize, k: usize| m[i][j][k] / (20.0 * dets);
    let v: [f64; 3] = std::array::from_fn(|a| t(a, 0, 0) + t(a, 1, 1) + t(a, 2, 2));
    [v[0] * v[1] * v[2], t(0, 1, 2)]
}

/// Eigenvalues (largest first) and unit eigenvectors of the symmetric
/// matrix `m` (Jacobi method).
pub(super) fn eigen(m: [[f64; 3]; 3]) -> ([f64; 3], [DVec3; 3]) {
    let mut a = m;
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let off = a[0][1] * a[0][1] + a[0][2] * a[0][2] + a[1][2] * a[1][2];
        let diag = a[0][0] * a[0][0] + a[1][1] * a[1][1] + a[2][2] * a[2][2];
        if off <= 1e-30 * diag || off == 0.0 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in a.iter_mut() {
                let (x, y) = (row[p], row[q]);
                row[p] = c * x - s * y;
                row[q] = s * x + c * y;
            }
            let (rp, rq) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| c * rp[k] - s * rq[k]);
            a[q] = std::array::from_fn(|k| s * rp[k] + c * rq[k]);
            for row in v.iter_mut() {
                let (x, y) = (row[p], row[q]);
                row[p] = c * x - s * y;
                row[q] = s * x + c * y;
            }
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by(|&i, &j| a[j][j].total_cmp(&a[i][i]));
    (
        order.map(|i| a[i][i]),
        order.map(|i| DVec3::new(v[0][i], v[1][i], v[2][i]).normalize()),
    )
}

/// True when `a` and `b` are the same part: all values agree in a relative
/// tolerance of 0.5 percent plus a small absolute tolerance.
pub fn same(a: &Signature, b: &Signature) -> bool {
    let close = |x: f64, y: f64, abs: f64| (x - y).abs() <= REL * x.abs().max(y.abs()) + abs;
    let m_abs = 1e-6 * a.moments[2].max(b.moments[2]);
    close(a.volume, b.volume, 1e-3)
        && close(a.area, b.area, 1e-3)
        && (0..3).all(|k| close(a.moments[k], b.moments[k], m_abs))
        && (0..3).all(|k| close(a.extents[k], b.extents[k], 0.01))
        && (0..2).all(|k| close(a.hand[k], b.hand[k], HAND_ABS))
}

/// Groups of the same parts, in the order of the first part of each group.
/// A part joins the first group whose first part is the same.
pub fn group_same(sigs: &[Signature]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, s) in sigs.iter().enumerate() {
        match groups.iter_mut().find(|g| same(&sigs[g[0]], s)) {
            Some(g) => g.push(i),
            None => groups.push(vec![i]),
        }
    }
    groups
}
