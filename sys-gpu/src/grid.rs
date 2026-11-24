//! The two themes, the floor grid, the bed, the bounds box and the axes, as
//! line segments. The colors are the ones of 0.8.

use crate::lines::Segment;
use glam::Vec3;

/// The color theme of the view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

impl Theme {
    /// The background gradient of the view: top and bottom, sRGB 0 to 1.
    pub fn view_gradient(self) -> [[f32; 3]; 2] {
        let c = |r: u8, g: u8, b: u8| [r, g, b].map(|v| v as f32 / 255.0);
        match self {
            Theme::Dark => [c(0x26, 0x29, 0x30), c(0x0e, 0x0f, 0x12)],
            Theme::Light => [c(0xd2, 0xd6, 0xdc), c(0xa9, 0xb0, 0xba)],
        }
    }

    /// The minor and the major grid line colors.
    pub fn grid_colors(self) -> ([f32; 3], [f32; 3]) {
        match self {
            Theme::Dark => ([0.22, 0.23, 0.26], [0.34, 0.35, 0.39]),
            Theme::Light => ([0.60, 0.63, 0.67], [0.47, 0.50, 0.55]),
        }
    }

    /// The color of the bed outline.
    pub fn bed_edge(self) -> [f32; 3] {
        match self {
            Theme::Dark => [0.55, 0.57, 0.62],
            Theme::Light => [0.32, 0.35, 0.40],
        }
    }
}

/// The colors of the X, Y and Z axis lines.
pub const AXIS_X: [f32; 3] = [0.85, 0.3, 0.3];
pub const AXIS_Y: [f32; 3] = [0.35, 0.8, 0.4];
pub const AXIS_Z: [f32; 3] = [0.35, 0.6, 1.0];

/// The width of the grid lines in pixels.
const GRID_WIDTH: f32 = 1.0;

/// The floor grid around the box `min..max`: 10 mm cells, brighter every
/// 50 mm, and the X and Y axes. The floor is below the lowest point.
pub fn floor_grid(min: Vec3, max: Vec3, theme: Theme) -> Vec<Segment> {
    let snap = |v: f32, up: bool| -> i32 {
        let s = if up {
            (v / 10.0).ceil()
        } else {
            (v / 10.0).floor()
        };
        s as i32 * 10
    };
    let pad = 20.0;
    let z = min.z.min(0.0) - 0.01;
    let (x0, y0, x1, y1) = (
        snap(min.x - pad, false),
        snap(min.y - pad, false),
        snap(max.x + pad, true),
        snap(max.y + pad, true),
    );
    let mut out = Vec::new();
    let mut line = |a: [f32; 2], b: [f32; 2], c: [f32; 3]| {
        out.push(Segment::new(
            Vec3::new(a[0], a[1], z),
            Vec3::new(b[0], b[1], z),
            c,
            GRID_WIDTH,
        ));
    };
    let (minor, major) = theme.grid_colors();
    for x in (x0..=x1).step_by(10) {
        if x != 0 {
            let c = if x % 50 == 0 { major } else { minor };
            line([x as f32, y0 as f32], [x as f32, y1 as f32], c);
        }
    }
    for y in (y0..=y1).step_by(10) {
        if y != 0 {
            let c = if y % 50 == 0 { major } else { minor };
            line([x0 as f32, y as f32], [x1 as f32, y as f32], c);
        }
    }
    line([x0 as f32, 0.0], [x1 as f32, 0.0], AXIS_X);
    line([0.0, y0 as f32], [0.0, y1 as f32], AXIS_Y);
    out
}

/// A bed from (0, 0) to (`w`, `d`) at z = 0: 10 mm cells, brighter every
/// 50 mm, and the outline. The X and Y axes are the front and left edges.
pub fn bed_grid(w: f32, d: f32, theme: Theme) -> Vec<Segment> {
    let z = -0.01;
    let (minor, major) = theme.grid_colors();
    let edge = theme.bed_edge();
    let mut out = Vec::new();
    let mut line = |a: [f32; 2], b: [f32; 2], c: [f32; 3]| {
        out.push(Segment::new(
            Vec3::new(a[0], a[1], z),
            Vec3::new(b[0], b[1], z),
            c,
            GRID_WIDTH,
        ));
    };
    let (w, d) = (w.max(0.0), d.max(0.0));
    let mut x = 10;
    while (x as f32) < w - 0.5 {
        line(
            [x as f32, 0.0],
            [x as f32, d],
            if x % 50 == 0 { major } else { minor },
        );
        x += 10;
    }
    let mut y = 10;
    while (y as f32) < d - 0.5 {
        line(
            [0.0, y as f32],
            [w, y as f32],
            if y % 50 == 0 { major } else { minor },
        );
        y += 10;
    }
    line([w, 0.0], [w, d], edge);
    line([0.0, d], [w, d], edge);
    line([0.0, 0.0], [w, 0.0], AXIS_X);
    line([0.0, 0.0], [0.0, d], AXIS_Y);
    out
}

/// The 12 edges of the box `min..max`.
pub fn bounds_box(min: Vec3, max: Vec3, color: [f32; 3], width: f32) -> Vec<Segment> {
    let c = |i: usize| {
        Vec3::new(
            if i & 1 == 0 { min.x } else { max.x },
            if i & 2 == 0 { min.y } else { max.y },
            if i & 4 == 0 { min.z } else { max.z },
        )
    };
    let mut out = Vec::with_capacity(12);
    for i in 0..8usize {
        for bit in [1, 2, 4] {
            if i & bit == 0 {
                out.push(Segment::new(c(i), c(i | bit), color, width));
            }
        }
    }
    out
}

/// The X, Y and Z axes from `origin`, `len` long.
pub fn axes(origin: Vec3, len: f32, width: f32) -> Vec<Segment> {
    [(Vec3::X, AXIS_X), (Vec3::Y, AXIS_Y), (Vec3::Z, AXIS_Z)]
        .into_iter()
        .map(|(d, c)| Segment::new(origin, origin + d * len, c, width))
        .collect()
}
