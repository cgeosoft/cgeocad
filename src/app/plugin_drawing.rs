//! The `drawing` widget: a page of `cgeocad-drawing` on paper, painted with the egui painter. Drag pans, the
//! mouse wheel zooms at the pointer, a double click shows the full page again.

use super::plugin_ui::Frame;
use crate::ui;
use cgeocad_drawing::geom::{flatten_path, hatch, polygon};
use cgeocad_drawing::{Align, Fill, HATCH_ANGLE, HATCH_SPACING, Page, Shape};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2, vec2};
use serde_json::Value;
use std::sync::Arc;

/// The paper color: the drawings use dark lines, so the paper stays light in both themes.
const PAPER: Color32 = Color32::from_rgb(0xf6, 0xf5, 0xf1);

/// Pan and zoom of one drawing.
#[derive(Clone, Copy, Debug)]
struct View {
    zoom: f32,
    pan: Vec2,
}

impl Default for View {
    fn default() -> Self {
        View {
            zoom: 1.0,
            pan: Vec2::ZERO,
        }
    }
}

/// The parsed page. It stays until the tree changes.
fn page_of(ui: &egui::Ui, id: egui::Id, generation: u64, page: &Value) -> Option<Arc<Page>> {
    let key = id.with("page");
    if let Some((g, p)) = ui.data(|d| d.get_temp::<(u64, Option<Arc<Page>>)>(key))
        && g == generation
    {
        return p;
    }
    let p = serde_json::from_value::<Page>(page.clone())
        .ok()
        .map(Arc::new);
    ui.data_mut(|d| d.insert_temp(key, (generation, p.clone())));
    p
}

/// Paper mm to screen points.
struct Map {
    center: Pos2,
    mid: [f64; 2],
    px: f32,
}

impl Map {
    fn at(&self, p: [f64; 2]) -> Pos2 {
        self.center
            + vec2(
                ((p[0] - self.mid[0]) as f32) * self.px,
                -((p[1] - self.mid[1]) as f32) * self.px,
            )
    }
}

/// Draws a drawing page. The height follows the paper, at most the room that is left less one line.
pub(crate) fn drawing(ui: &mut egui::Ui, id: &str, page: &Value, f: &mut Frame) {
    let eid = f.id(id);
    let Some(page) = page_of(ui, eid, f.generation, page) else {
        ui.label(ui::dim("The drawing does not read."));
        return;
    };
    let [pw, ph] = page.size.map(|x| x.max(1.0) as f32);
    let w = ui.available_width().max(120.0);
    let room = ui.available_height();
    // The height of the paper, but leave room for a line of buttons below it.
    let mut h = (w * ph / pw).clamp(200.0, 900.0);
    if room.is_finite() && room < 4000.0 {
        h = h.min(room - 56.0).max(200.0);
    }
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click_and_drag());
    let key = eid.with("view");
    let mut view: View = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let fit = (rect.width() / pw).min(rect.height() / ph) * 0.94;
    if resp.dragged() {
        view.pan += resp.drag_delta();
    }
    if resp.double_clicked() {
        view = View::default();
    }
    if resp.hovered() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let factor = (scroll * 0.0025).exp() * pinch;
        if (factor - 1.0).abs() > 1e-4 {
            let new = (view.zoom * factor).clamp(0.2, 60.0);
            let real = new / view.zoom;
            if let Some(p) = resp.hover_pos() {
                // Keep the point under the pointer in its place.
                let c = rect.center() + view.pan;
                view.pan += (p - c) * (1.0 - real);
            }
            view.zoom = new;
            // The scroll area around the tab must not scroll as well.
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
    }
    ui.data_mut(|d| d.insert_temp(key, view));
    let map = Map {
        center: rect.center() + view.pan,
        mid: [page.size[0] / 2.0, page.size[1] / 2.0],
        px: fit * view.zoom,
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 8.0, ui::c().input);
    let paper = Rect::from_two_pos(map.at([0.0, 0.0]), map.at(page.size));
    painter.rect_filled(paper, 0.0, PAPER);
    painter.rect_stroke(
        paper,
        0.0,
        Stroke::new(1.0_f32, ui::c().line),
        egui::StrokeKind::Outside,
    );
    paint_items(&painter, &page, &map);
    resp.on_hover_cursor(egui::CursorIcon::Grab);
}

fn color(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// A dashed or solid line through screen points.
fn line(p: &egui::Painter, pts: Vec<Pos2>, stroke: Stroke, dash: &[f64], px: f32) {
    if pts.len() < 2 {
        return;
    }
    if dash.len() >= 2 && dash[0] > 0.0 {
        let d = (dash[0] as f32 * px).max(1.0);
        let g = (dash[1] as f32 * px).max(1.0);
        p.extend(egui::Shape::dashed_line(&pts, stroke, d, g));
    } else {
        p.add(egui::Shape::line(pts, stroke));
    }
}

fn paint_items(p: &egui::Painter, page: &Page, map: &Map) {
    let s = page.scale;
    let to = |q: [f64; 2]| map.at(page.to_paper(q));
    for item in &page.items {
        let st = page.style(item);
        let c = color(st.rgb);
        let stroke = Stroke::new((st.width as f32 * map.px).max(0.8), c);
        if st.fill == Fill::Solid
            && let Some(poly) = polygon(&item.shape)
        {
            let pts: Vec<Pos2> = poly.iter().map(|q| to(*q)).collect();
            p.add(egui::Shape::convex_polygon(pts, c, Stroke::NONE));
        }
        if st.fill == Fill::Hatch
            && let Some(poly) = polygon(&item.shape)
        {
            let thin = Stroke::new(stroke.width * 0.6, c);
            for (a, b) in hatch(&poly, HATCH_SPACING / s.max(1e-12), HATCH_ANGLE) {
                p.line_segment([to(a), to(b)], thin);
            }
        }
        match &item.shape {
            Shape::Rect { .. } | Shape::Path { closed: true, .. } => {
                if let Some(poly) = polygon(&item.shape) {
                    let mut pts: Vec<Pos2> = poly.iter().map(|q| to(*q)).collect();
                    pts.push(pts[0]);
                    line(p, pts, stroke, &st.dash, map.px);
                }
            }
            Shape::Circle { at, r } => {
                let rad = (*r * s) as f32 * map.px;
                if st.dash.is_empty() {
                    p.circle_stroke(to(*at), rad, stroke);
                } else if let Some(poly) = polygon(&item.shape) {
                    let mut pts: Vec<Pos2> = poly.iter().map(|q| to(*q)).collect();
                    pts.push(pts[0]);
                    line(p, pts, stroke, &st.dash, map.px);
                }
            }
            Shape::Line { from, to: end } => {
                line(p, vec![to(*from), to(*end)], stroke, &st.dash, map.px)
            }
            Shape::Path {
                points,
                bulges,
                closed,
            } => {
                let pts = flatten_path(points, bulges, *closed)
                    .into_iter()
                    .map(to)
                    .collect();
                line(p, pts, stroke, &st.dash, map.px);
            }
            Shape::Text {
                at,
                size,
                text,
                align,
            } => {
                let px = *size as f32 * map.px;
                if px < 3.0 {
                    continue;
                }
                let anchor = match align {
                    Align::Left => Align2::LEFT_BOTTOM,
                    Align::Center => Align2::CENTER_BOTTOM,
                    Align::Right => Align2::RIGHT_BOTTOM,
                };
                // The point is on the base line: the bottom of the box is a little lower.
                let base = to(*at) + vec2(0.0, px * 0.22);
                p.text(base, anchor, text, FontId::proportional(px), c);
            }
        }
    }
}
