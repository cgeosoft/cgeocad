//! A neutral overlay for the 3D view: tubes and lines in steps (for example
//! the layers of a slice), and items: lines, labels, dimension lines and
//! faces. It has no type of the slicer or of a plugin.

use crate::lines::{SegRaw, Segment};
use glam::{Vec2, Vec3};

/// The overlay of the 3D view.
#[derive(Clone, Debug, Default)]
pub struct Overlay {
    /// The view can show the first steps only (`Frame::overlay_step`).
    pub steps: Vec<OverlayStep>,
    /// The items always show while the overlay is set.
    pub items: Vec<OverlayItem>,
}

/// One step: tubes and lines with a width in mm.
#[derive(Clone, Debug, Default)]
pub struct OverlayStep {
    pub tubes: Vec<Tube>,
    pub lines: Vec<Line>,
}

/// A flat strand along a path in a horizontal plane, as a printed line: a
/// top face and two rounded sides, `width` wide, `height` high, with its
/// top at `z`.
#[derive(Clone, Debug)]
pub struct Tube {
    pub pts: Vec<Vec2>,
    pub closed: bool,
    pub z: f32,
    pub height: f32,
    pub width: f32,
    pub color: [u8; 3],
}

/// A straight line from `a` to `b`, drawn as a square tube `width` mm thick.
#[derive(Clone, Debug)]
pub struct Line {
    pub a: Vec3,
    pub b: Vec3,
    pub width: f32,
    pub color: [u8; 3],
}

/// An item of the overlay (PLAN.md, Appendix D "Overlay").
#[derive(Clone, Debug)]
pub enum OverlayItem {
    /// A line through `points`, `width` pixels wide.
    Lines {
        color: [u8; 4],
        width: f32,
        points: Vec<Vec3>,
    },
    /// Text at a 3D point. The renderer gives the position on the screen
    /// back (`FrameInfo::labels`). The caller draws the text.
    Label { at: Vec3, text: String },
    /// A dimension line from `from` to `to`, moved by `offset`, with
    /// extension lines, arrow ticks and a label at the middle. `text`
    /// `None` shows the length with one decimal.
    Dimension {
        from: Vec3,
        to: Vec3,
        offset: Vec3,
        text: Option<String>,
        color: [u8; 4],
    },
    /// Triangles in one color. An alpha under 255 is transparent.
    Faces {
        color: [u8; 4],
        triangles: Vec<[Vec3; 3]>,
    },
}

/// One vertex of an overlay tube or face: position, packed normal, color.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct PathVertex {
    pos: [f32; 3],
    nrm: [i8; 4],
    col: [u8; 4],
}

pub(crate) const PATH_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<PathVertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Unorm8x4],
};

/// The overlay as triangles and segments.
#[derive(Default)]
pub(crate) struct Built {
    pub vertices: Vec<PathVertex>,
    pub indices: Vec<u32>,
    /// Index count at the end of each step.
    pub step_ends: Vec<u32>,
    /// The index range of the opaque faces and of the transparent faces.
    pub faces: std::ops::Range<u32>,
    pub clear_faces: std::ops::Range<u32>,
    pub segs: Vec<SegRaw>,
    /// Text and 3D anchor of each label.
    pub labels: Vec<(String, Vec3)>,
}

fn pack(n: Vec3) -> [i8; 4] {
    let n = n.normalize_or_zero() * 127.0;
    [n.x as i8, n.y as i8, n.z as i8, 0]
}

fn rgba(c: [u8; 4]) -> [f32; 4] {
    c.map(|v| v as f32 / 255.0)
}

pub(crate) fn build(o: &Overlay) -> Built {
    let mut out = Built::default();
    for step in &o.steps {
        for t in &step.tubes {
            extrude_tube(t, &mut out);
        }
        for l in &step.lines {
            extrude_line(l, &mut out);
        }
        out.step_ends.push(out.indices.len() as u32);
    }
    for clear in [false, true] {
        let start = out.indices.len() as u32;
        for item in &o.items {
            if let OverlayItem::Faces { color, triangles } = item
                && (color[3] < 255) == clear
            {
                faces(*color, triangles, &mut out);
            }
        }
        let range = start..out.indices.len() as u32;
        if clear {
            out.clear_faces = range;
        } else {
            out.faces = range;
        }
    }
    for item in &o.items {
        match item {
            OverlayItem::Lines {
                color,
                width,
                points,
            } => {
                for w in points.windows(2) {
                    let mut s = Segment::new(w[0], w[1], [0.0; 3], *width);
                    s.color = rgba(*color);
                    out.segs.push(SegRaw::new(&s));
                }
            }
            OverlayItem::Label { at, text } => out.labels.push((text.clone(), *at)),
            OverlayItem::Dimension {
                from,
                to,
                offset,
                text,
                color,
            } => dimension(*from, *to, *offset, text.as_deref(), rgba(*color), &mut out),
            OverlayItem::Faces { .. } => {}
        }
    }
    out
}

fn faces(color: [u8; 4], triangles: &[[Vec3; 3]], out: &mut Built) {
    for t in triangles {
        let nrm = pack((t[1] - t[0]).cross(t[2] - t[0]));
        let base = out.vertices.len() as u32;
        for p in t {
            out.vertices.push(PathVertex {
                pos: p.to_array(),
                nrm,
                col: color,
            });
        }
        out.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
}

/// The width of the dimension lines in pixels.
const DIM_WIDTH: f32 = 1.5;

fn dimension(
    from: Vec3,
    to: Vec3,
    offset: Vec3,
    text: Option<&str>,
    color: [f32; 4],
    out: &mut Built,
) {
    let (a, b) = (from + offset, to + offset);
    let seg = |p: Vec3, q: Vec3| {
        let mut s = Segment::new(p, q, [0.0; 3], DIM_WIDTH);
        s.color = color;
        SegRaw::new(&s)
    };
    // Extension lines go a little past the dimension line.
    let over = offset.normalize_or_zero() * (offset.length() * 0.1).min(5.0);
    if offset != Vec3::ZERO {
        out.segs.push(seg(from, a + over));
        out.segs.push(seg(to, b + over));
    }
    out.segs.push(seg(a, b));
    // Arrow ticks at 45 degrees in the plane of the line and the offset.
    let len = (b - a).length();
    let dir = (b - a).normalize_or_zero();
    let side = if offset != Vec3::ZERO {
        offset.normalize()
    } else {
        dir.any_orthonormal_vector()
    };
    let tick = (len * 0.04).clamp(0.5, 8.0);
    for (p, d) in [(a, dir), (b, -dir)] {
        out.segs.push(seg(p, p + (d + side) * tick * 0.7));
        out.segs.push(seg(p, p + (d - side) * tick * 0.7));
    }
    let label = match text {
        Some(t) => t.to_string(),
        None => format!("{:.1}", (to - from).length()),
    };
    out.labels.push((label, (a + b) * 0.5));
}

fn extrude_tube(t: &Tube, out: &mut Built) {
    // Slightly narrower than the line width, so neighbour lines show a seam.
    let hw = t.width * 0.45;
    // Rounded cross-section: (across, down, normal across, normal up).
    // `across` is in half widths from the centre line, `down` in layer heights.
    const PROFILE: [(f32, f32, f32, f32); 5] = [
        (1.0, 0.85, 1.0, -0.1),
        (0.8, 0.2, 0.75, 0.65),
        (0.0, 0.0, 0.0, 1.0),
        (-0.8, 0.2, -0.75, 0.65),
        (-1.0, 0.85, -1.0, -0.1),
    ];
    let (top, h) = (t.z, t.height);
    let col = [t.color[0], t.color[1], t.color[2], 255];
    let n = t.pts.len();
    let segs = if t.closed { n } else { n.saturating_sub(1) };
    for i in 0..segs {
        let (a, b) = (t.pts[i], t.pts[(i + 1) % n]);
        let d = (b - a).normalize_or_zero();
        if d == Vec2::ZERO {
            continue;
        }
        // Extend by half a width so corners join without gaps.
        let (a, b) = (a - d * hw, b + d * hw);
        let left = d.perp();
        let base = out.vertices.len() as u32;
        for end in [a, b] {
            for &(across, down, na, nu) in &PROFILE {
                let q = end + left * (across * hw);
                out.vertices.push(PathVertex {
                    pos: [q.x, q.y, top - down * h],
                    nrm: pack(Vec3::new(left.x * na, left.y * na, nu)),
                    col,
                });
            }
        }
        for k in 0..4u32 {
            let (a0, a1, b0, b1) = (base + k, base + k + 1, base + 5 + k, base + 5 + k + 1);
            out.indices.extend_from_slice(&[a0, b0, b1, a0, b1, a1]);
        }
    }
}

fn extrude_line(l: &Line, out: &mut Built) {
    let d = (l.b - l.a).normalize_or_zero();
    if d == Vec3::ZERO {
        return;
    }
    let hw = l.width * 0.5;
    let col = [l.color[0], l.color[1], l.color[2], 255];
    // Two directions across the line.
    let u = d.any_orthonormal_vector();
    let v = d.cross(u);
    let sides = [u, v, -u, -v];
    for k in 0..4 {
        let (s0, s1) = (sides[k], sides[(k + 1) % 4]);
        let nrm = pack(s0 + s1);
        let base = out.vertices.len() as u32;
        for p in [l.a, l.b] {
            for s in [s0, s1] {
                out.vertices.push(PathVertex {
                    pos: (p + s * hw).to_array(),
                    nrm,
                    col,
                });
            }
        }
        out.indices
            .extend_from_slice(&[base, base + 2, base + 3, base, base + 3, base + 1]);
    }
}
