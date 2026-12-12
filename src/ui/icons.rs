//! Vector icons, app mark painter, and icon buttons.

use super::theme::{ACCENT, c};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Stroke, vec2};

/// The CgeoCAD mark, as in packaging/cgeocad.svg without the tile: a cube with a
/// teardrop hole, tip up, in the left face. The teardrop is the hole shape
/// that prints without support (Optimize tab).
pub fn paint_app_mark(p: &egui::Painter, rect: egui::Rect) {
    // The cube in the SVG fills x 26..102 and y 22..106 of a 128 grid.
    let k = rect.height().min(rect.width() * 84.0 / 76.0) / 84.0;
    let at = |x: f32, y: f32| rect.center() + k * vec2(x - 64.0, y - 64.0);
    let top = [
        at(64.0, 22.0),
        at(102.0, 43.0),
        at(64.0, 64.0),
        at(26.0, 43.0),
    ];
    let left = [
        at(26.0, 43.0),
        at(64.0, 64.0),
        at(64.0, 106.0),
        at(26.0, 85.0),
    ];
    p.add(egui::Shape::convex_polygon(
        top.to_vec(),
        ACCENT.gamma_multiply(0.45),
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        left.to_vec(),
        ACCENT,
        Stroke::NONE,
    ));
    // The teardrop: a circle of radius 9 at (45, 74.4) and a tip r·√2 above
    // its center. The shear puts it in the plane of the left face, which
    // falls 21 units over 38.
    let face = |x: f32, y: f32| at(x, y + (x - 45.0) * 21.0 / 38.0);
    let mut drop = vec![face(45.0, 74.4 - 9.0 * std::f32::consts::SQRT_2)];
    const STEPS: usize = 24;
    for i in 0..=STEPS {
        let a = (-45.0 + 270.0 * i as f32 / STEPS as f32).to_radians();
        drop.push(face(45.0 + 9.0 * a.cos(), 74.4 + 9.0 * a.sin()));
    }
    p.add(egui::Shape::convex_polygon(drop, c().bg, Stroke::NONE));
    let s = Stroke::new((6.0 * k).max(1.2), ACCENT);
    let outline = [
        at(64.0, 22.0),
        at(102.0, 43.0),
        at(102.0, 85.0),
        at(64.0, 106.0),
        at(26.0, 85.0),
        at(26.0, 43.0),
    ];
    p.add(egui::Shape::closed_line(outline.to_vec(), s));
    p.line(vec![at(26.0, 43.0), at(64.0, 64.0), at(102.0, 43.0)], s);
    p.line_segment([at(64.0, 64.0), at(64.0, 106.0)], s);
}

/// Line icons for `icon_button` and `strip_tab`.
#[derive(Clone, Copy)]
pub enum Icon {
    /// A floppy disk.
    Save,
    /// A gear: more actions.
    Gear,
    /// An arrow that turns back.
    Reset,
    /// Two chevrons that point to each other.
    Collapse,
    /// Two chevrons that point away from each other.
    Expand,
    /// A box cut in two, with a dashed cut line: the split of a part.
    Split,
    /// A cube: the Model tab.
    Cube,
    /// A print nozzle above the bed: the Optimize tab.
    Nozzle,
    /// A camera: the Render tab.
    Camera,
    /// A prompt in a box: the OpenSCAD console.
    Console,
    /// A folder: the Project tab.
    Folder,
    /// Three sliders: the Parameters tab.
    Sliders,
    /// Three rows with a dot: the Parts list tab.
    List,
    /// A check mark in a circle: the Checks tab.
    Check,
    /// The section of an angle with two holes. Plugin icon `angle`.
    Angle,
    /// A sheet with cut lines. Plugin icon `sheet`.
    Sheet,
    /// A price tag. Plugin icon `tag`.
    Tag,
    /// A mushroom cap on a stem: a shape that a step changed. Plugin icon `sculpt`.
    Sculpt,
    /// Two sheets, one behind the other: copy.
    Copy,
    /// An eye: the thing shows.
    Eye,
    /// An eye with a line through it: the thing does not show.
    EyeOff,
    /// An electrical plug: the MCP server.
    Plug,
    /// A shield with a check mark: the privacy settings.
    Shield,
    /// Three squares and a fourth one that is turned: the plugins.
    Blocks,
    /// One letter: a plugin tab without a known icon.
    Letter(char),
}

impl Icon {
    /// The icons that a plugin tab can name in its manifest.
    pub fn named(name: &str) -> Option<Icon> {
        match name {
            "angle" => Some(Icon::Angle),
            "sheet" => Some(Icon::Sheet),
            "tag" => Some(Icon::Tag),
            "sculpt" => Some(Icon::Sculpt),
            _ => None,
        }
    }
}

/// Draws `icon` on a 16 × 16 grid around `center`.
pub(super) fn paint_icon(p: &egui::Painter, icon: Icon, center: Pos2, color: Color32) {
    paint_icon_scaled(p, icon, center, color, 1.0);
}

/// Draws `icon` on a 16 × 16 grid around `center`, scaled by `k`.
pub(super) fn paint_icon_scaled(
    p: &egui::Painter,
    icon: Icon,
    center: Pos2,
    color: Color32,
    k: f32,
) {
    let o = center - vec2(8.0, 8.0) * k;
    let at = |x: f32, y: f32| o + vec2(x, y) * k;
    let pts = |xy: &[(f32, f32)]| xy.iter().map(|&(x, y)| at(x, y)).collect::<Vec<_>>();
    let s = Stroke::new(1.5_f32.max(1.25 * k), color);
    let line = |xy: &[(f32, f32)]| {
        p.add(egui::Shape::line(pts(xy), s));
    };
    let closed = |xy: &[(f32, f32)]| {
        p.add(egui::Shape::closed_line(pts(xy), s));
    };
    match icon {
        Icon::Save => {
            closed(&[
                (2.25, 2.25),
                (11.0, 2.25),
                (13.75, 5.0),
                (13.75, 13.75),
                (2.25, 13.75),
            ]);
            line(&[(5.0, 2.25), (5.0, 5.75), (10.0, 5.75), (10.0, 2.25)]);
            line(&[(4.75, 13.75), (4.75, 9.5), (11.25, 9.5), (11.25, 13.75)]);
        }
        Icon::Gear => {
            // Six teeth: each tooth has two points on the outer circle and
            // two on the inner circle.
            let mut outline = Vec::new();
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::FRAC_PI_3;
                for (r, da) in [(5.0, -0.36), (7.0, -0.2), (7.0, 0.2), (5.0, 0.36)] {
                    let t: f32 = a + da;
                    outline.push(center + vec2(t.cos(), t.sin()) * r * k);
                }
            }
            p.add(egui::Shape::closed_line(outline, s));
            p.circle_stroke(center, 2.2 * k, s);
        }
        Icon::Reset => {
            // Three quarters of a circle from the top, clockwise, and an
            // arrow head at the top that points back.
            let c = center + vec2(0.0, 0.5) * k;
            let arc: Vec<Pos2> = (0..=18)
                .map(|i| {
                    let t =
                        -std::f32::consts::FRAC_PI_2 + i as f32 / 18.0 * 1.5 * std::f32::consts::PI;
                    c + vec2(t.cos(), t.sin()) * 5.25 * k
                })
                .collect();
            p.add(egui::Shape::line(arc, s));
            line(&[(9.75, 1.0), (7.25, 3.25), (9.75, 5.5)]);
        }
        Icon::Collapse => {
            line(&[(4.0, 2.5), (8.0, 6.0), (12.0, 2.5)]);
            line(&[(4.0, 13.5), (8.0, 10.0), (12.0, 13.5)]);
        }
        Icon::Expand => {
            line(&[(4.0, 6.0), (8.0, 2.5), (12.0, 6.0)]);
            line(&[(4.0, 10.0), (8.0, 13.5), (12.0, 10.0)]);
        }
        Icon::Split => {
            closed(&[(1.75, 4.25), (6.25, 4.25), (6.25, 11.75), (1.75, 11.75)]);
            closed(&[(9.75, 4.25), (14.25, 4.25), (14.25, 11.75), (9.75, 11.75)]);
            line(&[(8.0, 1.0), (8.0, 3.0)]);
            line(&[(8.0, 7.0), (8.0, 9.0)]);
            line(&[(8.0, 13.0), (8.0, 15.0)]);
        }
        Icon::Cube => {
            closed(&[
                (8.0, 1.5),
                (14.0, 4.75),
                (14.0, 11.25),
                (8.0, 14.5),
                (2.0, 11.25),
                (2.0, 4.75),
            ]);
            line(&[(2.0, 4.75), (8.0, 8.0), (14.0, 4.75)]);
            line(&[(8.0, 8.0), (8.0, 14.5)]);
        }
        Icon::Nozzle => {
            closed(&[(4.0, 1.75), (12.0, 1.75), (12.0, 5.0), (4.0, 5.0)]);
            closed(&[(5.75, 5.0), (10.25, 5.0), (8.75, 8.5), (7.25, 8.5)]);
            line(&[(3.5, 11.25), (8.0, 11.25)]);
            line(&[(1.5, 14.25), (14.5, 14.25)]);
        }
        Icon::Camera => {
            closed(&[
                (1.75, 4.75),
                (5.0, 4.75),
                (6.25, 2.75),
                (9.75, 2.75),
                (11.0, 4.75),
                (14.25, 4.75),
                (14.25, 13.25),
                (1.75, 13.25),
            ]);
            p.circle_stroke(at(8.0, 8.75), 2.6 * k, s);
        }
        Icon::Console => {
            closed(&[(1.75, 2.75), (14.25, 2.75), (14.25, 13.25), (1.75, 13.25)]);
            line(&[(4.5, 6.0), (6.75, 8.0), (4.5, 10.0)]);
            line(&[(8.25, 10.0), (11.5, 10.0)]);
        }
        Icon::Folder => {
            closed(&[
                (1.75, 2.75),
                (6.0, 2.75),
                (7.5, 4.5),
                (14.25, 4.5),
                (14.25, 13.25),
                (1.75, 13.25),
            ]);
            line(&[(1.75, 6.75), (14.25, 6.75)]);
        }
        Icon::Sliders => {
            // Each track has a gap at its knob.
            for (y, x) in [(3.25, 10.5), (8.0, 5.5), (12.75, 10.5)] {
                line(&[(1.75, y), (x - 2.0, y)]);
                line(&[(x + 2.0, y), (14.25, y)]);
                p.circle_stroke(at(x, y), 2.0 * k, s);
            }
        }
        Icon::List => {
            for y in [3.75, 8.0, 12.25] {
                p.circle_filled(at(2.75, y), 1.1 * k, color);
                line(&[(5.75, y), (14.25, y)]);
            }
        }
        Icon::Check => {
            p.circle_stroke(center, 6.25 * k, s);
            line(&[(5.0, 8.25), (7.25, 10.5), (11.25, 5.75)]);
        }
        Icon::Angle => {
            closed(&[
                (2.0, 1.75),
                (6.0, 1.75),
                (6.0, 10.0),
                (14.25, 10.0),
                (14.25, 14.25),
                (2.0, 14.25),
            ]);
            p.circle_filled(at(4.0, 5.5), 0.9 * k, color);
            p.circle_filled(at(10.5, 12.1), 0.9 * k, color);
        }
        Icon::Sculpt => {
            // The cap: an arc over a line that hangs down at its ends, then the stem.
            let mut cap: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    (
                        1.75 + 12.5 * t,
                        9.5 - 7.25 * (std::f32::consts::PI * t).sin(),
                    )
                })
                .collect();
            cap.extend([(13.0, 9.5), (8.0, 8.25), (3.0, 9.5)]);
            closed(&cap);
            line(&[(6.25, 8.75), (6.0, 14.25), (10.0, 14.25), (9.75, 8.75)]);
        }
        Icon::Sheet => {
            closed(&[(1.75, 3.25), (14.25, 3.25), (14.25, 12.75), (1.75, 12.75)]);
            line(&[(8.0, 3.25), (8.0, 12.75)]);
            line(&[(8.0, 8.0), (14.25, 8.0)]);
        }
        Icon::Tag => {
            closed(&[
                (2.0, 9.0),
                (9.0, 2.0),
                (14.0, 2.0),
                (14.0, 7.0),
                (7.0, 14.0),
            ]);
            p.circle_stroke(at(11.25, 4.75), 1.1 * k, s);
        }
        Icon::Copy => {
            closed(&[(5.75, 5.75), (13.25, 5.75), (13.25, 13.75), (5.75, 13.75)]);
            line(&[
                (10.25, 3.25),
                (10.25, 2.25),
                (2.75, 2.25),
                (2.75, 10.25),
                (3.5, 10.25),
            ]);
        }
        Icon::Eye | Icon::EyeOff => {
            // Two arcs from corner to corner, and the pupil.
            let lid = |up: f32| -> Vec<Pos2> {
                (0..=12)
                    .map(|i| {
                        let t = i as f32 / 12.0;
                        let x = 1.5 + 13.0 * t;
                        let y = 8.0 + up * 9.0 * t * (1.0 - t) * 2.0;
                        at(x, y)
                    })
                    .collect()
            };
            p.add(egui::Shape::line(lid(-1.0), s));
            p.add(egui::Shape::line(lid(1.0), s));
            p.circle_stroke(center, 2.0 * k, s);
            if matches!(icon, Icon::EyeOff) {
                line(&[(3.0, 13.5), (13.0, 2.5)]);
            }
        }
        Icon::Plug => {
            line(&[(5.75, 1.5), (5.75, 4.5)]);
            line(&[(10.25, 1.5), (10.25, 4.5)]);
            closed(&[
                (3.25, 4.5),
                (12.75, 4.5),
                (12.75, 7.25),
                (10.0, 10.5),
                (6.0, 10.5),
                (3.25, 7.25),
            ]);
            line(&[(8.0, 10.5), (8.0, 14.5)]);
        }
        Icon::Shield => {
            closed(&[
                (8.0, 1.5),
                (13.5, 3.5),
                (13.25, 8.0),
                (11.5, 11.5),
                (8.0, 14.5),
                (4.5, 11.5),
                (2.75, 8.0),
                (2.5, 3.5),
            ]);
            line(&[(5.5, 8.0), (7.25, 9.75), (10.5, 6.25)]);
        }
        Icon::Blocks => {
            closed(&[(2.0, 2.0), (7.0, 2.0), (7.0, 7.0), (2.0, 7.0)]);
            closed(&[(2.0, 9.0), (7.0, 9.0), (7.0, 14.0), (2.0, 14.0)]);
            closed(&[(9.0, 9.0), (14.0, 9.0), (14.0, 14.0), (9.0, 14.0)]);
            closed(&[(11.5, 1.25), (14.75, 4.5), (11.5, 7.75), (8.25, 4.5)]);
        }
        Icon::Letter(ch) => {
            p.text(
                center,
                Align2::CENTER_CENTER,
                ch,
                FontId::proportional(15.0 * k),
                color,
            );
        }
    }
}

/// The small info icon: an "i" in a circle, brighter on hover.
pub(super) fn paint_info(p: &egui::Painter, center: Pos2, hovered: bool) {
    let color = if hovered { c().text } else { c().dim };
    p.circle_stroke(center, 6.5, Stroke::new(1.2_f32, color));
    p.text(
        center + vec2(0.0, 0.5),
        Align2::CENTER_CENTER,
        "i",
        FontId::proportional(10.0),
        color,
    );
}
