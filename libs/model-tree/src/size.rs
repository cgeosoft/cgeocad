//! Matrices and the size of a fact.

use crate::{Built, Model};

/// A 4x4 matrix in row order, as OpenSCAD writes `multmatrix`.
pub(crate) type Mat = [f64; 16];

pub(crate) const IDENTITY: Mat = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

pub(crate) fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut m = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            m[r * 4 + c] = (0..4).map(|k| a[r * 4 + k] * b[k * 4 + c]).sum();
        }
    }
    m
}

/// Row order to column order, or back.
pub(crate) fn column_order(m: &Mat) -> [f64; 16] {
    let mut t = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            t[c * 4 + r] = m[r * 4 + c];
        }
    }
    t
}

/// The inverse of an affine matrix in row order. `None` when the matrix
/// has no inverse.
fn inverse(m: &Mat) -> Option<Mat> {
    let a = |r: usize, c: usize| m[r * 4 + c];
    let det = a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1))
        - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0))
        + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
    if det.abs() < 1e-300 {
        return None;
    }
    let mut r = IDENTITY;
    for i in 0..3 {
        for j in 0..3 {
            // The cofactor of (j, i), divided by the determinant.
            let (r0, r1) = match j {
                0 => (1, 2),
                1 => (0, 2),
                _ => (0, 1),
            };
            let (c0, c1) = match i {
                0 => (1, 2),
                1 => (0, 2),
                _ => (0, 1),
            };
            let minor = a(r0, c0) * a(r1, c1) - a(r0, c1) * a(r1, c0);
            let sign = if (i + j) % 2 == 0 { 1.0 } else { -1.0 };
            r[i * 4 + j] = sign * minor / det;
        }
    }
    for i in 0..3 {
        r[i * 4 + 3] = -(0..3).map(|k| r[i * 4 + k] * a(k, 3)).sum::<f64>();
    }
    Some(r)
}

/// An axis-aligned box: the smallest and the largest corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Bounds {
    /// The size on each axis.
    pub fn size(&self) -> [f64; 3] {
        [0, 1, 2].map(|i| self.max[i] - self.min[i])
    }

    fn join(self, o: Bounds) -> Bounds {
        Bounds {
            min: [0, 1, 2].map(|i| self.min[i].min(o.min[i])),
            max: [0, 1, 2].map(|i| self.max[i].max(o.max[i])),
        }
    }

    /// The box around the 8 corners after the matrix (row order).
    fn moved(&self, m: &Mat) -> Bounds {
        let mut out: Option<Bounds> = None;
        for k in 0..8 {
            let p = [0, 1, 2].map(|i| {
                if k & (1 << i) == 0 {
                    self.min[i]
                } else {
                    self.max[i]
                }
            });
            let q =
                [0, 1, 2].map(|r| (0..3).map(|c| m[r * 4 + c] * p[c]).sum::<f64>() + m[r * 4 + 3]);
            let b = Bounds { min: q, max: q };
            out = Some(out.map_or(b, |o| o.join(b)));
        }
        out.unwrap_or(*self)
    }
}

/// The bounds of each fact in the frame of its mark.
///
/// `shape_bounds` gives the bounds of a shape (by its index in
/// `Model::shapes`) in its own frame, from the built mesh. The result has
/// one value for each fact: the box around its copy and the copies of the
/// facts inside it. `None` when no copy gives bounds, for example for a part
/// that is built with the rest.
pub fn fact_sizes(
    model: &Model,
    shape_bounds: &dyn Fn(usize) -> Option<Bounds>,
) -> Vec<Option<Bounds>> {
    let mut out: Vec<Option<Bounds>> = vec![None; model.facts.len()];
    let inverses: Vec<Option<Mat>> = model
        .facts
        .iter()
        .map(|f| inverse(&column_order(&f.matrix)))
        .collect();
    for f in &model.facts {
        let Built::Copy(c) = f.built else { continue };
        let copy = &model.copies[c];
        let Some(b) = shape_bounds(copy.shape) else {
            continue;
        };
        let place = column_order(&copy.matrix);
        // The copy and each fact above it.
        let mut at = Some(f.id);
        while let Some(id) = at {
            let i = id as usize;
            if let Some(inv) = &inverses[i] {
                let local = b.moved(&mul(inv, &place));
                out[i] = Some(out[i].map_or(local, |o| o.join(local)));
            }
            at = model.facts[i].parent;
        }
    }
    out
}
