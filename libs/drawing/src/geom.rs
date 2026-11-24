//! Geometry helpers: arcs from bulges, flat outlines, hatch lines and number text.

use std::f64::consts::PI;

use crate::model::{Align, Shape};

/// One segment of a path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Segment {
    /// A straight segment from the first point to the second point.
    Line([f64; 2], [f64; 2]),
    /// An arc.
    Arc(Arc),
}

/// An arc of a circle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc {
    /// The start point.
    pub from: [f64; 2],
    /// The end point.
    pub to: [f64; 2],
    /// The center.
    pub center: [f64; 2],
    /// The radius.
    pub r: f64,
    /// The angle of the start point at the center, in radians.
    pub start: f64,
    /// The angle of the arc in radians. Positive is counterclockwise.
    pub sweep: f64,
}

/// Makes the arc from `a` to `b` with a bulge. Gives `None` when the bulge
/// is 0 or the points are equal: then the segment is straight.
pub fn bulge_arc(a: [f64; 2], b: [f64; 2], bulge: f64) -> Option<Arc> {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let d = (dx * dx + dy * dy).sqrt();
    if bulge.abs() < 1e-12 || d < 1e-12 || !bulge.is_finite() {
        return None;
    }
    let sweep = 4.0 * bulge.atan();
    let h = d * (1.0 - bulge * bulge) / (4.0 * bulge);
    let n = [-dy / d, dx / d];
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let center = [mid[0] + n[0] * h, mid[1] + n[1] * h];
    let r = d * (1.0 + bulge * bulge) / (4.0 * bulge.abs());
    let start = (a[1] - center[1]).atan2(a[0] - center[0]);
    Some(Arc {
        from: a,
        to: b,
        center,
        r,
        start,
        sweep,
    })
}

/// Gives the segments of a path. `bulges[i]` belongs to the segment that
/// starts at point `i`.
pub fn path_segments(points: &[[f64; 2]], bulges: &[f64], closed: bool) -> Vec<Segment> {
    let n = points.len();
    if n < 2 {
        return Vec::new();
    }
    let count = if closed { n } else { n - 1 };
    (0..count)
        .map(|i| {
            let a = points[i];
            let b = points[(i + 1) % n];
            match bulge_arc(a, b, bulges.get(i).copied().unwrap_or(0.0)) {
                Some(arc) => Segment::Arc(arc),
                None => Segment::Line(a, b),
            }
        })
        .collect()
}

/// Gives points on an arc, from its start to its end, at most 5 degrees apart.
pub fn arc_points(arc: &Arc) -> Vec<[f64; 2]> {
    let steps = ((arc.sweep.abs() / (PI / 36.0)).ceil() as usize).max(2);
    (0..=steps)
        .map(|i| {
            if i == steps {
                return arc.to;
            }
            let t = arc.start + arc.sweep * i as f64 / steps as f64;
            [
                arc.center[0] + arc.r * t.cos(),
                arc.center[1] + arc.r * t.sin(),
            ]
        })
        .collect()
}

/// Gives cubic Bezier curves for an arc: a list of `[control 1, control 2, end]`.
/// Each curve covers 90 degrees at most.
pub fn arc_beziers(arc: &Arc) -> Vec<[[f64; 2]; 3]> {
    let parts = ((arc.sweep.abs() / (PI / 2.0)).ceil() as usize).max(1);
    let phi = arc.sweep / parts as f64;
    let k = 4.0 / 3.0 * (phi / 4.0).tan();
    let (c, r) = (arc.center, arc.r);
    (0..parts)
        .map(|i| {
            let t0 = arc.start + phi * i as f64;
            let t1 = t0 + phi;
            let p0 = [c[0] + r * t0.cos(), c[1] + r * t0.sin()];
            let p3 = if i + 1 == parts {
                arc.to
            } else {
                [c[0] + r * t1.cos(), c[1] + r * t1.sin()]
            };
            let c1 = [p0[0] - k * r * t0.sin(), p0[1] + k * r * t0.cos()];
            let c2 = [p3[0] + k * r * t1.sin(), p3[1] - k * r * t1.cos()];
            [c1, c2, p3]
        })
        .collect()
}

/// Gives a flat outline of a path: the points with arcs as short segments.
pub fn flatten_path(points: &[[f64; 2]], bulges: &[f64], closed: bool) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for seg in path_segments(points, bulges, closed) {
        match seg {
            Segment::Line(a, b) => {
                if out.is_empty() {
                    out.push(a);
                }
                out.push(b);
            }
            Segment::Arc(arc) => {
                let pts = arc_points(&arc);
                let skip = usize::from(!out.is_empty());
                out.extend(pts.into_iter().skip(skip));
            }
        }
    }
    if closed && out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

/// Gives the closed outline of a shape as a polygon, or `None` for an open
/// shape (line, open path, text).
pub fn polygon(shape: &Shape) -> Option<Vec<[f64; 2]>> {
    match shape {
        Shape::Rect { at, size } => Some(vec![
            [at[0], at[1]],
            [at[0] + size[0], at[1]],
            [at[0] + size[0], at[1] + size[1]],
            [at[0], at[1] + size[1]],
        ]),
        Shape::Circle { at, r } => Some(
            (0..72)
                .map(|i| i as f64 * PI / 36.0)
                .map(|t| [at[0] + r * t.cos(), at[1] + r * t.sin()])
                .collect(),
        ),
        Shape::Path {
            points,
            bulges,
            closed: true,
        } if points.len() >= 3 || !bulges.is_empty() => Some(flatten_path(points, bulges, true)),
        _ => None,
    }
}

/// Gives the estimated width of a text in drawing units at a scale.
pub fn text_width_estimate(text: &str, size: f64, scale: f64) -> f64 {
    0.6 * size * text.chars().count() as f64 / scale
}

/// Gives points that hold the shape, for bounds. A text uses an estimate of
/// its width. Text sizes are on paper, so the scale changes them.
pub fn outline_points(shape: &Shape, scale: f64) -> Vec<[f64; 2]> {
    match shape {
        Shape::Circle { at, r } => vec![[at[0] - r, at[1] - r], [at[0] + r, at[1] + r]],
        Shape::Line { from, to } => vec![*from, *to],
        Shape::Path {
            points,
            bulges,
            closed,
        } => flatten_path(points, bulges, *closed),
        Shape::Text {
            at,
            size,
            text,
            align,
        } => {
            let w = text_width_estimate(text, *size, scale);
            let x0 = match align {
                Align::Left => at[0],
                Align::Center => at[0] - w / 2.0,
                Align::Right => at[0] - w,
            };
            let h = size / scale;
            vec![[x0, at[1] - 0.25 * h], [x0 + w, at[1] + 0.8 * h]]
        }
        Shape::Rect { .. } => polygon(shape).unwrap_or_default(),
    }
}

/// Gives hatch lines inside a polygon: parallel segments `spacing` apart, at
/// `angle_deg` degrees from the x axis. The even-odd rule decides what is inside.
pub fn hatch(polygon: &[[f64; 2]], spacing: f64, angle_deg: f64) -> Vec<([f64; 2], [f64; 2])> {
    if polygon.len() < 3 || spacing <= 0.0 || !spacing.is_finite() {
        return Vec::new();
    }
    let t = angle_deg.to_radians();
    let (s, c) = t.sin_cos();
    // Turn the polygon so that the hatch lines are horizontal.
    let rot: Vec<[f64; 2]> = polygon
        .iter()
        .map(|p| [p[0] * c + p[1] * s, -p[0] * s + p[1] * c])
        .collect();
    let ymin = rot.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let ymax = rot.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
    let count = ((ymax - ymin) / spacing).floor() as i64;
    if count > 100_000 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let first = (ymin / spacing).floor() as i64;
    for k in first..=first + count + 1 {
        let y = (k as f64 + 0.5) * spacing;
        if y <= ymin || y >= ymax {
            continue;
        }
        let mut xs = Vec::new();
        for i in 0..rot.len() {
            let a = rot[i];
            let b = rot[(i + 1) % rot.len()];
            if (a[1] <= y) != (b[1] <= y) {
                xs.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
            }
        }
        xs.sort_by(f64::total_cmp);
        for pair in xs.as_chunks::<2>().0 {
            let back = |x: f64| [x * c - y * s, x * s + y * c];
            out.push((back(pair[0]), back(pair[1])));
        }
    }
    out
}

/// Writes a number with at most 4 decimals and no zeros at the end: `2438.4`, `18`.
pub fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let mut t = format!("{v:.4}");
    if t.contains('.') {
        while t.ends_with('0') {
            t.pop();
        }
        if t.ends_with('.') {
            t.pop();
        }
    }
    if t == "-0" { "0".into() } else { t }
}
