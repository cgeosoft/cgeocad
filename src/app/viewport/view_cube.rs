//! The controls at the top right of the 3D view.
//!
//! - The view cube turns with the camera. The axes X, Y and Z at its lower
//!   left turn with it. A
//!   click on a face turns the camera to that face, a click on a corner to
//!   the view from that corner. A drag on the cube turns the camera.
//! - Reset, at the left of the cube, gives the start view (Iso) and fits
//!   the objects that show.
//! - Below the cube: the views, Fit and the Section menu.

use crate::app::{App, VIEWS};
use crate::ui;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2, vec2};
use glam::Vec3;
use std::f32::consts::{FRAC_PI_2, PI};

/// The side of the square of the cube.
const SIZE: f32 = 100.0;
/// Half of the side of the cube on the screen, in points.
const HALF: f32 = 24.0;
/// The length of an axis at the lower left of the cube, in points.
const AXIS: f32 = 14.0;
/// The center of the cube from the center of its square: up and to the
/// right, so that the axes have room at the lower left.
const SHIFT: Vec2 = vec2(6.0, -6.0);
/// The pitch of a view from the top or the bottom. The camera cannot look
/// straight down.
const UP: f32 = 1.5697;
/// The pitch of a view from a corner: the angle between a diagonal of the
/// cube and the floor.
const CORNER: f32 = 0.615_48;

/// A face of the cube: the outer normal, the label and the view to it.
struct Face {
    normal: Vec3,
    label: &'static str,
    yaw: f32,
    pitch: f32,
}

const FACES: [Face; 6] = [
    Face {
        normal: Vec3::Z,
        label: "TOP",
        yaw: -FRAC_PI_2,
        pitch: UP,
    },
    Face {
        normal: Vec3::NEG_Z,
        label: "BOTTOM",
        yaw: -FRAC_PI_2,
        pitch: -UP,
    },
    Face {
        normal: Vec3::NEG_Y,
        label: "FRONT",
        yaw: -FRAC_PI_2,
        pitch: 0.0,
    },
    Face {
        normal: Vec3::Y,
        label: "BACK",
        yaw: FRAC_PI_2,
        pitch: 0.0,
    },
    Face {
        normal: Vec3::X,
        label: "RIGHT",
        yaw: 0.0,
        pitch: 0.0,
    },
    Face {
        normal: Vec3::NEG_X,
        label: "LEFT",
        yaw: PI,
        pitch: 0.0,
    },
];

/// The axes: the direction, the label and the color.
const AXES: [(Vec3, &str, Color32); 3] = [
    (Vec3::X, "X", Color32::from_rgb(0xe5, 0x4d, 0x4d)),
    (Vec3::Y, "Y", Color32::from_rgb(0x4c, 0xb0, 0x5a)),
    (Vec3::Z, "Z", Color32::from_rgb(0x4a, 0x86, 0xe8)),
];

/// The part of the cube under the pointer.
#[derive(Clone, Copy, PartialEq)]
enum Hit {
    Face(usize),
    Corner(Vec3),
}

/// The projection of the cube for a camera at `yaw` and `pitch`.
struct Proj {
    /// From the target to the eye.
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    center: Pos2,
}

impl Proj {
    pub(crate) fn new(yaw: f32, pitch: f32, center: Pos2) -> Proj {
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let eye = Vec3::new(cp * cy, cp * sy, sp);
        let right = (-eye).cross(Vec3::Z).normalize_or_zero();
        let up = right.cross(-eye);
        Proj {
            eye,
            right,
            up,
            center,
        }
    }

    /// The point of the screen for the point `p` of the cube (-1 to 1).
    pub(crate) fn at(&self, p: Vec3) -> Pos2 {
        self.center + vec2(p.dot(self.right), -p.dot(self.up)) * HALF
    }

    /// The corners of face `f` on the screen, in order around the face.
    pub(crate) fn face(&self, f: &Face) -> Vec<Pos2> {
        let n = f.normal;
        let u = if n.z.abs() > 0.5 { Vec3::X } else { Vec3::Z };
        let v = n.cross(u);
        [u + v, -u + v, -u - v, u - v]
            .iter()
            .map(|d| self.at(n + *d))
            .collect()
    }
}

/// True when `p` is inside the convex polygon `poly`.
fn inside(poly: &[Pos2], p: Pos2) -> bool {
    let mut sign = 0.0_f32;
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        let cross = (b - a).x * (p - a).y - (b - a).y * (p - a).x;
        if cross.abs() < 1e-6 {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    true
}

/// The part of the cube at `pos`: a corner near the pointer first, then a
/// face that the camera sees.
fn hit(proj: &Proj, pos: Pos2) -> Option<Hit> {
    for k in 0..8 {
        let c = Vec3::new(
            if k & 1 == 0 { -1.0 } else { 1.0 },
            if k & 2 == 0 { -1.0 } else { 1.0 },
            if k & 4 == 0 { -1.0 } else { 1.0 },
        );
        if c.dot(proj.eye) > 0.2 && proj.at(c).distance(pos) < 7.0 {
            return Some(Hit::Corner(c));
        }
    }
    (FACES.iter().enumerate())
        .filter(|(_, f)| f.normal.dot(proj.eye) > 0.01)
        .find(|(_, f)| inside(&proj.face(f), pos))
        .map(|(k, _)| Hit::Face(k))
}

/// Draws the axes X, Y and Z from the point `origin` of the screen, the
/// axis that points away first.
fn paint_axes(p: &egui::Painter, proj: &Proj, origin: Pos2) {
    let mut axes = AXES.to_vec();
    axes.sort_by(|a, b| a.0.dot(proj.eye).total_cmp(&b.0.dot(proj.eye)));
    for (dir, label, color) in axes {
        let d = vec2(dir.dot(proj.right), -dir.dot(proj.up));
        let to = origin + d * AXIS;
        p.line_segment([origin, to], Stroke::new(2.0, color));
        if d.length() > 0.3 {
            let font = FontId::proportional(10.5);
            let at = to + d.normalized() * 7.0;
            p.text(at, egui::Align2::CENTER_CENTER, label, font, color);
        }
    }
    p.circle_filled(origin, 2.0, ui::c().dim);
}

/// Draws the cube. `hover` gets the accent color.
fn paint(p: &egui::Painter, proj: &Proj, hover: Option<Hit>) {
    let c = ui::c();
    // The faces that the camera sees, the farthest first.
    let mut order: Vec<usize> = (0..FACES.len())
        .filter(|k| FACES[*k].normal.dot(proj.eye) > 0.01)
        .collect();
    order.sort_by(|a, b| {
        let da = FACES[*a].normal.dot(proj.eye);
        let db = FACES[*b].normal.dot(proj.eye);
        da.total_cmp(&db)
    });
    for k in order {
        let f = &FACES[k];
        let facing = f.normal.dot(proj.eye);
        let on = hover == Some(Hit::Face(k));
        // A face that looks at the camera is lighter.
        let shade = c.input_hover.lerp_to_gamma(c.dim, 0.1 + 0.3 * facing);
        let fill = if on { ui::ACCENT } else { shade };
        let poly = proj.face(f);
        p.add(egui::Shape::convex_polygon(
            poly.clone(),
            fill,
            Stroke::new(1.0, c.dim),
        ));
        // The label fades on a face that turns away.
        let alpha = ((facing - 0.25) / 0.45).clamp(0.0, 1.0);
        if alpha > 0.0 {
            let center = proj.at(f.normal);
            let text = if on { Color32::BLACK } else { c.text };
            let color = text.gamma_multiply(alpha);
            let font = FontId::proportional(8.5);
            p.text(center, egui::Align2::CENTER_CENTER, f.label, font, color);
        }
    }
    if let Some(Hit::Corner(v)) = hover {
        p.circle_filled(proj.at(v), 5.0, ui::ACCENT);
    }
}

/// The least width of the 3D view that shows the names of the views next
/// to Fit and Section.
const VIEWS_MIN: f32 = 330.0;

impl App {
    /// The controls at the top right of the 3D view `rect`: the cube,
    /// Reset, and below them the views, Fit and Section. Returns the
    /// rectangle of the views and Section, below which the Section menu
    /// opens.
    pub(crate) fn view_corner(&mut self, ui: &mut egui::Ui, rect: Rect) -> Rect {
        let m = 16.0;
        let can_cut = (self.view3d.section).bounds(self.section_space()).is_some();
        // Two areas, each at the right edge: an area that is aligned at
        // the right takes all the width of the view.
        let row = egui::Area::new(egui::Id::unique("view_cube"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(rect.right_top() + vec2(-m, m))
            .constrain_to(rect)
            .show(ui.ctx(), |ui| {
                ui.horizontal_top(|ui| {
                    if ui::icon_button(ui, ui::Icon::Reset, 26.0, false)
                        .on_hover_text("Reset the view: the start view, fitted")
                        .clicked()
                    {
                        self.reset_view();
                    }
                    self.cube(ui);
                });
            })
            .response
            .rect;
        let bar = egui::Area::new(egui::Id::unique("view_bar"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(egui::pos2(rect.right() - m, row.bottom() + 4.0))
            .constrain_to(rect)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // A narrow view has no room for the view names: the
                    // faces of the cube give the same views.
                    self.views_group(ui, can_cut, rect.width() >= VIEWS_MIN);
                });
            })
            .response
            .rect;
        // A fit keeps the model clear of the cube and of the buttons.
        self.view_block = row.union(bar);
        bar
    }

    /// The views (with `names`), Fit and the Section button.
    pub(crate) fn views_group(&mut self, ui: &mut egui::Ui, can_cut: bool, names: bool) {
        ui::glass_group(ui, |ui| {
            for (label, yaw, pitch) in VIEWS.into_iter().skip(1).filter(|_| names) {
                if ui.add(ui::ghost(label, false)).clicked() {
                    self.set_view(yaw, pitch);
                }
            }
            if ui
                .add(ui::ghost("Fit", false))
                .on_hover_text("F or double click")
                .clicked()
            {
                self.fit();
            }
        });
        if can_cut {
            ui::glass_group(ui, |ui| {
                let s = &mut self.view3d.section;
                let on = s.open || s.any();
                if ui
                    .add(ui::ghost("Section", on))
                    .on_hover_text("Cut the view across the X, Y and Z axes")
                    .clicked()
                {
                    s.open = !s.open;
                }
            });
        }
    }

    /// The view cube. A click on a face or a corner turns the camera to it.
    /// A drag turns the camera.
    pub(crate) fn cube(&mut self, ui: &mut egui::Ui) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(SIZE), Sense::click_and_drag());
        let center = rect.center() + SHIFT;
        let proj = Proj::new(self.cam.yaw, self.cam.pitch, center);
        let hover = (resp.hovered() && !resp.dragged())
            .then(|| resp.hover_pos().and_then(|p| hit(&proj, p)))
            .flatten();
        if resp.dragged() {
            self.no_fit_all();
            let d = resp.drag_delta();
            self.cam.orbit(-d.x * 0.008, d.y * 0.008);
        } else if resp.clicked()
            && let Some(h) = resp.interact_pointer_pos().and_then(|p| hit(&proj, p))
        {
            let (yaw, pitch) = match h {
                Hit::Face(k) => (FACES[k].yaw, FACES[k].pitch),
                Hit::Corner(c) => (c.y.atan2(c.x), c.z * CORNER),
            };
            self.set_view(yaw, pitch);
        }
        if hover.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let tip = "Click a face or a corner to look at it. Drag to turn the view.";
        let resp = resp.on_hover_text(tip);
        let p = ui.painter_at(rect.expand(4.0));
        // A round glass behind the cube, as the bars of the view.
        p.circle_filled(center, SIZE / 2.0 - 6.0, ui::glass());
        paint(&p, &proj, hover.filter(|_| resp.hovered()));
        paint_axes(&p, &proj, rect.left_bottom() + vec2(16.0, -16.0));
    }

    /// The start view: Iso, fitted to the objects that show.
    pub(crate) fn reset_view(&mut self) {
        let (_, yaw, pitch) = VIEWS[0];
        self.cam.yaw = yaw;
        self.cam.pitch = pitch;
        if self.show_all && self.scene_fit() {
            return;
        }
        self.fit();
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/view_cube.rs"]
mod tests;
