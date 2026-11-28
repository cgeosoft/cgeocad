//! The measure tool of the 3D view. With the tool on, two clicks on the
//! model give the distance between the two points. A click near a corner
//! of the mesh takes the corner. The third click starts a new measure.

use super::{App, TabView};
use crate::ui;
use eframe::egui::{self, Pos2, Rect};
use glam::Vec3;

/// A click nearer than this to a corner takes the corner, in points of the
/// screen.
const SNAP: f32 = 12.0;

/// The state of the measure tool.
#[derive(Default)]
pub(super) struct Measure {
    /// The tool is on: a click in the view sets a point.
    pub on: bool,
    /// The points of the clicks, in the space of the view: none, one or
    /// two.
    points: Vec<Vec3>,
    /// The parts of the model at the first click. A new build makes the
    /// points old.
    rev: u64,
}

impl Measure {
    /// Turns the tool on or off. The points go away.
    pub fn toggle(&mut self) {
        self.on = !self.on;
        self.points.clear();
    }

    /// Turns the tool off.
    pub fn stop(&mut self) {
        self.on = false;
        self.points.clear();
    }

    /// Adds the point of a click on the model with the parts `rev`. A
    /// click after the second point starts a new measure.
    pub fn click(&mut self, p: Vec3, rev: u64) {
        if self.points.len() >= 2 || self.rev != rev {
            self.points.clear();
        }
        self.rev = rev;
        self.points.push(p);
    }

    /// The points that are valid for the model with the parts `rev`.
    pub fn points(&self, rev: u64) -> &[Vec3] {
        if self.rev == rev { &self.points } else { &[] }
    }
}

/// A length in mm for the user: two decimals below 10 mm, else one.
pub(super) fn length_text(mm: f32) -> String {
    if mm.abs() < 10.0 {
        format!("{mm:.2} mm")
    } else {
        format!("{mm:.1} mm")
    }
}

/// The text of a measure from `a` to `b`: the distance, and its parts
/// along the three axes.
pub(super) fn measure_text(a: Vec3, b: Vec3) -> String {
    let d = (b - a).abs();
    let part = |v: f32| length_text(v).trim_end_matches(" mm").to_string();
    format!(
        "{}   x {}  y {}  z {}",
        length_text(a.distance(b)),
        part(d.x),
        part(d.y),
        part(d.z)
    )
}

/// The point of a click: the corner of the hit triangle that is nearest to
/// the click on the screen, when it is nearer than `SNAP`. Else the point
/// of the hit. `corners` have their place on the screen.
pub(super) fn snap(hit: Vec3, corners: [(Vec3, Option<Pos2>); 3], click: Pos2) -> Vec3 {
    corners
        .iter()
        .filter_map(|(p, s)| Some((*p, s.as_ref()?.distance(click))))
        .filter(|(_, d)| *d <= SNAP)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(hit, |(p, _)| p)
}

impl App {
    /// The place of a point of the model in the 3D view `rect`. `None` for
    /// a point behind the camera.
    fn on_screen(&self, rect: Rect, p: Vec3) -> Option<Pos2> {
        let c = self.cam.matrix(rect.width() / rect.height().max(1.0)) * p.extend(1.0);
        if c.w <= 1e-6 {
            return None;
        }
        let n = c.truncate() / c.w;
        Some(egui::pos2(
            rect.left() + (n.x * 0.5 + 0.5) * rect.width(),
            rect.top() + (0.5 - n.y * 0.5) * rect.height(),
        ))
    }

    /// True while the measure tool can work: the Model tab shows the parts
    /// of the model.
    pub(super) fn can_measure(&self) -> bool {
        self.tab_view() == TabView::Model && self.assembly.is_some()
    }

    /// A click in the 3D view `rect` while the measure tool is on: sets a
    /// point on the model. Gives true when the tool took the click, so
    /// that the click does not select a part.
    pub(super) fn measure_input(&mut self, resp: &egui::Response, rect: Rect) -> bool {
        if !self.measure.on {
            return false;
        }
        if !self.can_measure() {
            self.measure.stop();
            return false;
        }
        if !resp.clicked() {
            return false;
        }
        let (Some(pos), Some(a)) = (resp.interact_pointer_pos(), self.assembly.clone()) else {
            return true;
        };
        let aspect = rect.width() / rect.height().max(1.0);
        let ndc = glam::Vec2::new(
            (pos.x - rect.left()) / rect.width().max(1.0) * 2.0 - 1.0,
            1.0 - (pos.y - rect.top()) / rect.height().max(1.0) * 2.0,
        );
        let (origin, dir) = self.cam.ray(aspect, ndc);
        let styles = self.part_styles();
        let offsets: Vec<Vec3> = styles.iter().map(|s| s.offset).collect();
        let alpha: Vec<f32> = styles.iter().map(|s| s.alpha).collect();
        let planes = self.view3d.clip_planes();
        // A click beside the model sets no point.
        if let Some((part, tri, t)) = a.pick_triangle(origin, dir, &offsets, &planes, &alpha) {
            let shift = offsets.get(part).copied().unwrap_or(Vec3::ZERO);
            let corners = a.mesh.tri(tri).map(|v| {
                let p = v + shift;
                (p, self.on_screen(rect, p))
            });
            let p = snap(origin + dir * t, corners, pos);
            self.measure.click(p, self.assembly_rev);
        }
        true
    }

    /// Draws the points, the line and the distance of the measure tool in
    /// the 3D view `rect`, and a text that tells the next click.
    pub(super) fn measure_paint(&self, ui: &egui::Ui, rect: Rect) {
        if !self.measure.on {
            return;
        }
        let points = self.measure.points(self.assembly_rev);
        let p = ui.painter_at(rect);
        let font = egui::FontId::proportional(13.5);
        // White with a dark border, as the outline of a selected part.
        let dark = egui::Color32::from_black_alpha(150);
        let on_screen: Vec<Option<Pos2>> = points.iter().map(|q| self.on_screen(rect, *q)).collect();
        if let [Some(a), Some(b)] = on_screen[..] {
            p.line_segment([a, b], egui::Stroke::new(4.5_f32, dark));
            p.line_segment([a, b], egui::Stroke::new(2.0_f32, egui::Color32::WHITE));
        }
        for s in on_screen.iter().flatten() {
            p.circle_filled(*s, 5.5, dark);
            p.circle_filled(*s, 3.5, egui::Color32::WHITE);
        }
        let text = match points {
            [a, b] => measure_text(*a, *b),
            [_] => "Measure: click the second point".to_string(),
            _ => "Measure: click a point of the model".to_string(),
        };
        // The distance shows at the middle of the line. The other texts
        // show at the top left of the view, clear of the view controls.
        let (at, align) = match on_screen[..] {
            [Some(a), Some(b)] => (
                egui::pos2((a.x + b.x) * 0.5, (a.y + b.y) * 0.5 - 12.0),
                egui::Align2::CENTER_BOTTOM,
            ),
            _ => (rect.left_top() + egui::vec2(16.0, 16.0), egui::Align2::LEFT_TOP),
        };
        ui::pill(
            &p,
            at,
            align,
            &text,
            font,
            ui::c().text,
            ui::glass(),
        );
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/measure.rs"]
mod tests;
