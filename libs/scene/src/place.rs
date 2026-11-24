//! Fixed places of objects, their matrices, snap helpers and bounds.
//!
//! A place moves an object by `at` (mm) and turns it by `turn` (degrees):
//! first about x, then about y, then about z, all about the fixed axes of
//! the project. This is the order of `rotate([x, y, z])` in OpenSCAD. The
//! turn is done first, then the move.
//!
//! Matrices are 4 x 4 in column order: element `[c * 4 + r]` is row `r` of
//! column `c`. This is the order of glTF, OpenGL and `glam`.

/// The place of an object.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    /// The move in mm.
    pub at: [f64; 3],
    /// The turn in degrees about x, then y, then z.
    pub turn: [f64; 3],
}

/// A 4 x 4 matrix in column order.
pub type Mat4 = [f64; 16];

/// The matrix that does nothing.
pub const IDENTITY: Mat4 = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

impl Place {
    /// A place with this move and no turn.
    pub fn at(at: [f64; 3]) -> Self {
        Self { at, turn: [0.0; 3] }
    }

    /// Returns true when the place moves and turns nothing.
    pub fn is_origin(&self) -> bool {
        self.at == [0.0; 3] && self.turn == [0.0; 3]
    }

    /// The rotation part as a 3 x 3 matrix in rows: `r[row][col]`.
    pub fn rotation(&self) -> [[f64; 3]; 3] {
        let [a, b, c] = self.turn.map(f64::to_radians);
        let (sa, ca) = a.sin_cos();
        let (sb, cb) = b.sin_cos();
        let (sc, cc) = c.sin_cos();
        // Rz(c) * Ry(b) * Rx(a).
        [
            [cc * cb, cc * sb * sa - sc * ca, cc * sb * ca + sc * sa],
            [sc * cb, sc * sb * sa + cc * ca, sc * sb * ca - cc * sa],
            [-sb, cb * sa, cb * ca],
        ]
    }

    /// The matrix of the place, in f64.
    pub fn matrix(&self) -> Mat4 {
        let r = self.rotation();
        let mut m = IDENTITY;
        for (col, row) in (0..3).flat_map(|c| (0..3).map(move |r| (c, r))) {
            m[col * 4 + row] = r[row][col];
        }
        m[12] = self.at[0];
        m[13] = self.at[1];
        m[14] = self.at[2];
        m
    }

    /// The matrix of the place, in f32.
    pub fn matrix_f32(&self) -> [f32; 16] {
        self.matrix().map(|v| v as f32)
    }

    /// The place of a matrix of a move and a turn. A scale in the matrix
    /// is removed. The angles are in -180 to 180 degrees, and the y angle
    /// is in -90 to 90 degrees. When the y angle is 90 or -90 degrees, the
    /// z angle is 0.
    pub fn from_matrix(m: &Mat4) -> Self {
        let col = |c: usize| [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]];
        let len = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let cols = [col(0), col(1), col(2)].map(|v| {
            let l = len(v);
            if l > 0.0 { v.map(|x| x / l) } else { v }
        });
        // r(row, col).
        let r = |row: usize, c: usize| cols[c][row];
        let sb = (-r(2, 0)).clamp(-1.0, 1.0);
        let b = sb.asin();
        let (a, c) = if b.cos().abs() > 1e-9 {
            (r(2, 1).atan2(r(2, 2)), r(1, 0).atan2(r(0, 0)))
        } else {
            ((r(0, 1) * sb).atan2(r(1, 1)), 0.0)
        };
        let clean = |v: f64| {
            let v = (v * 1e9).round() / 1e9;
            if v == 0.0 { 0.0 } else { v }
        };
        Self {
            at: [m[12], m[13], m[14]].map(clean),
            turn: [a, b, c].map(|x| clean(normalize_angle(x.to_degrees()))),
        }
    }

    /// The point `p` (mm) moved by the place.
    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        transform_point(&self.matrix(), p)
    }

    /// The place with `at` snapped to `step` mm and `turn` to `angle`
    /// degrees. A step of 0 or less does not snap.
    pub fn snapped(&self, step: f64, angle: f64) -> Self {
        Self {
            at: snap_vec(self.at, step),
            turn: self.turn.map(|t| normalize_angle(snap(t, angle))),
        }
    }
}

/// `value` rounded to the nearest multiple of `step`. A step of 0 or less
/// gives `value`.
pub fn snap(value: f64, step: f64) -> f64 {
    if step > 0.0 && step.is_finite() {
        let v = (value / step).round() * step;
        if v == 0.0 { 0.0 } else { v }
    } else {
        value
    }
}

/// Each coordinate of `v` snapped to `step` (a grid).
pub fn snap_vec(v: [f64; 3], step: f64) -> [f64; 3] {
    v.map(|x| snap(x, step))
}

/// An angle in degrees in the range above -180 and up to 180.
pub fn normalize_angle(deg: f64) -> f64 {
    let mut a = deg % 360.0;
    if a > 180.0 {
        a -= 360.0;
    } else if a <= -180.0 {
        a += 360.0;
    }
    if a == 0.0 { 0.0 } else { a }
}

/// The product `a * b` of two matrices. `b` is applied first.
pub fn multiply(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    out
}

/// The point `p` moved by the matrix `m`.
pub fn transform_point(m: &Mat4, p: [f64; 3]) -> [f64; 3] {
    let mut out = [0.0; 3];
    for (r, o) in out.iter_mut().enumerate() {
        *o = m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r];
    }
    out
}

/// The bounds (lowest and highest corner) of the box `min`..`max` after the
/// matrix `m`, aligned to the axes.
pub fn transformed_bounds(min: [f64; 3], max: [f64; 3], m: &Mat4) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for i in 0..8 {
        let corner = [0, 1, 2].map(|a| if i & (1 << a) == 0 { min[a] } else { max[a] });
        let p = transform_point(m, corner);
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    (lo, hi)
}
