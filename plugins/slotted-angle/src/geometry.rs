//! Geometry of one angle in its own frame and in the model.
//!
//! In its own frame, an angle has its corner line along +x from the cut. Flange 0 lies in the x-y plane
//! (`0..L` x `0..flange` x `0..thickness`), with its holes through z. Flange 1 lies in the x-z plane
//! (`0..L` x `0..thickness` x `0..flange`), with its holes through y. Hole `k` is at `k * step` from the cut, at
//! `hole_line` from the corner line. This is the frame of `cgeocad_slotted_angle(units)`.

use crate::marks::Angle;
use crate::plan::piece_holes;
use crate::profile::Profile;

/// A point or a direction.
pub type V3 = [f64; 3];

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// Column `i` of a matrix in column order: 0, 1, 2 are the axes, 3 is the origin.
pub fn column(m: &[f64; 16], i: usize) -> V3 {
    [m[4 * i], m[4 * i + 1], m[4 * i + 2]]
}

/// The point `p` of the frame of the angle, in the model.
pub fn to_model(m: &[f64; 16], p: V3) -> V3 {
    let mut out = column(m, 3);
    for (i, &pi) in p.iter().enumerate() {
        let c = column(m, i);
        for (o, ci) in out.iter_mut().zip(c) {
            *o += ci * pi;
        }
    }
    out
}

/// The point `p` of the model, in the frame of the angle. The axes must be at right angles. They can have a
/// scale and a mirror.
pub fn to_local(m: &[f64; 16], p: V3) -> V3 {
    let d = sub(p, column(m, 3));
    let mut out = [0.0; 3];
    for (i, o) in out.iter_mut().enumerate() {
        let c = column(m, i);
        let l2 = dot(c, c);
        *o = if l2 > 0.0 { dot(d, c) / l2 } else { 0.0 };
    }
    out
}

/// A box with any orientation: centre, three axes of length 1 and the half sizes along them.
#[derive(Clone, Debug)]
pub struct Obb {
    pub centre: V3,
    pub axes: [V3; 3],
    pub half: V3,
}

/// The length of an angle of `units` units, cut to cut.
pub fn angle_length(profile: &Profile, units: u32) -> f64 {
    piece_holes(units) as f64 * profile.step
}

/// The box of one flange of an angle, in the model.
pub fn flange_box(profile: &Profile, angle: &Angle, flange: usize) -> Obb {
    let l = angle_length(profile, angle.units);
    let (f, t) = (profile.flange, profile.thickness);
    let size = if flange == 0 { [l, f, t] } else { [l, t, f] };
    let centre = to_model(&angle.matrix, [size[0] / 2.0, size[1] / 2.0, size[2] / 2.0]);
    let mut axes = [[0.0; 3]; 3];
    let mut half = [0.0; 3];
    for i in 0..3 {
        let c = column(&angle.matrix, i);
        let s = len(c);
        axes[i] = if s > 0.0 {
            [c[0] / s, c[1] / s, c[2] / s]
        } else {
            [0.0; 3]
        };
        half[i] = size[i] / 2.0 * s;
    }
    Obb { centre, axes, half }
}

/// How deep two boxes pass through each other. A value of 0 or less: they only touch, or they are apart.
pub fn penetration(a: &Obb, b: &Obb) -> f64 {
    let d = sub(b.centre, a.centre);
    let mut least = f64::INFINITY;
    let mut test = |axis: V3| {
        let l = len(axis);
        if l < 1e-9 {
            return;
        }
        let u = [axis[0] / l, axis[1] / l, axis[2] / l];
        let ra: f64 = (0..3).map(|i| a.half[i] * dot(a.axes[i], u).abs()).sum();
        let rb: f64 = (0..3).map(|i| b.half[i] * dot(b.axes[i], u).abs()).sum();
        least = least.min(ra + rb - dot(d, u).abs());
    };
    for i in 0..3 {
        test(a.axes[i]);
        test(b.axes[i]);
    }
    for i in 0..3 {
        for j in 0..3 {
            let c = cross(a.axes[i], b.axes[j]);
            // Axes that are almost parallel give no new direction.
            if len(c) > 1e-6 {
                test(c);
            }
        }
    }
    least
}

/// The centre of hole `k` of a flange, on the middle plane of the steel, in the frame of the angle.
pub fn hole_local(profile: &Profile, flange: usize, k: u32) -> V3 {
    let x = k as f64 * profile.step;
    let mid = profile.thickness / 2.0;
    if flange == 0 {
        [x, profile.hole_line, mid]
    } else {
        [x, mid, profile.hole_line]
    }
}

/// The axis of the holes of a flange, in the model, with length 1.
pub fn hole_axis(angle: &Angle, flange: usize) -> V3 {
    let c = column(&angle.matrix, if flange == 0 { 2 } else { 1 });
    let l = len(c);
    if l > 0.0 {
        [c[0] / l, c[1] / l, c[2] / l]
    } else {
        [0.0; 3]
    }
}

/// The distance from the point `(x, y)` to the line from `(-hx, -hy)` to `(hx, hy)`.
pub fn distance_to_segment(x: f64, y: f64, hx: f64, hy: f64) -> f64 {
    let l2 = hx * hx + hy * hy;
    if l2 == 0.0 {
        return (x * x + y * y).sqrt();
    }
    let t = ((x * hx + y * hy) / l2).clamp(-1.0, 1.0);
    let (dx, dy) = (x - t * hx, y - t * hy);
    (dx * dx + dy * dy).sqrt()
}
