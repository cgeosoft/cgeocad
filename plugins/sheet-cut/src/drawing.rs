//! The documents as drawing pages (JSON in the shape of the drawing
//! crate). The conventions are those of the drawing crate: positions and
//! sizes of lines are in model mm, the y axis points up, and a point `p` is
//! at `origin + p * scale` on the paper. Text sizes are in paper mm. The
//! scale is a standard scale (1:1, 1:2, 1:2.5, 1:4, 1:5, 1:10, ...), and
//! each page has a 100 mm check line with the scale text.

use crate::input::{Grain, SheetPart};
use crate::outline::{Hole, Outline};
use crate::plan::{CutDir, Plan, fmt};
use serde_json::{Value, json};

/// The layers of the pages. The names suit DXF: lower case, no spaces.
pub const LAYERS: [&str; 9] = [
    "sheet", "parts", "cuts", "offcuts", "outline", "holes", "dims", "text", "check",
];

/// A4 landscape, in mm.
const PAGE: [f64; 2] = [297.0, 210.0];
const MARGIN: f64 = 12.0;
/// Room for the text above the drawing, in page mm.
const HEAD: f64 = 30.0;
/// Room at the left and below a panel for its size lines, in page mm.
const DIM_ROOM: f64 = 20.0;

/// The scales that the pages use, largest first, as page mm for each model mm.
const SCALES: [f64; 13] = [
    1.0, 0.5, 0.4, 0.25, 0.2, 0.1, 0.05, 0.04, 0.025, 0.02, 0.01, 0.005, 0.001,
];

/// The largest standard scale at which `w` x `h` model mm fit in `room` page mm.
fn scale_for(w: f64, h: f64, room: [f64; 2]) -> f64 {
    SCALES
        .into_iter()
        .find(|s| w * s <= room[0] && h * s <= room[1])
        .unwrap_or(SCALES[SCALES.len() - 1])
}

fn scale_text(s: f64) -> String {
    let n = 1.0 / s;
    if (n - n.round()).abs() < 1e-6 {
        format!("Scale 1:{}", n.round() as i64)
    } else {
        format!("Scale 1:{n:.1}")
    }
}

fn text(layer: &str, at: [f64; 2], size: f64, t: &str, align: &str) -> Value {
    json!({ "d": "text", "layer": layer, "at": at, "size": size, "text": t, "align": align })
}

fn line(layer: &str, a: [f64; 2], b: [f64; 2]) -> Value {
    json!({ "d": "path", "layer": layer, "closed": false, "points": [a, b], "bulges": [0, 0] })
}

fn rect(layer: &str, at: [f64; 2], size: [f64; 2]) -> Value {
    json!({ "d": "rect", "layer": layer, "at": at, "size": size })
}

/// A layer with its style: color, stroke width and dash in paper mm.
fn layer(name: &str) -> Value {
    match name {
        "sheet" | "outline" => json!({ "name": name, "width": 0.5 }),
        "parts" | "holes" => json!({ "name": name, "width": 0.35 }),
        "cuts" => json!({ "name": name, "color": "#c0392b", "width": 0.25 }),
        "offcuts" => json!({ "name": name, "color": "#7f8c8d", "width": 0.25, "dash": [2, 1] }),
        "dims" => json!({ "name": name, "color": "#444444", "width": 0.18 }),
        _ => json!(name),
    }
}

fn page(scale: f64, origin: [f64; 2], layers: &[&str], items: Vec<Value>) -> Value {
    let layers: Vec<Value> = layers.iter().map(|l| layer(l)).collect();
    json!({ "size": PAGE, "unit": "mm", "scale": scale, "origin": origin, "layers": layers, "items": items })
}

/// A model point for a page point.
fn model(scale: f64, origin: [f64; 2], p: [f64; 2]) -> [f64; 2] {
    [(p[0] - origin[0]) / scale, (p[1] - origin[1]) / scale]
}

/// A 100 mm check line at the top right of the page, with the scale text.
fn check_line(items: &mut Vec<Value>, scale: f64, origin: [f64; 2]) {
    let m = |x: f64, y: f64| model(scale, origin, [x, y]);
    let (x0, x1, y) = (
        PAGE[0] - MARGIN - 100.0,
        PAGE[0] - MARGIN,
        PAGE[1] - MARGIN - 10.0,
    );
    items.push(line("check", m(x0, y), m(x1, y)));
    for x in [x0, x1] {
        items.push(line("check", m(x, y - 1.5), m(x, y + 1.5)));
    }
    items.push(text("check", m(x0 + 50.0, y + 2.5), 3.0, "100 mm", "c"));
    items.push(text(
        "check",
        m(x0 + 50.0, y - 5.5),
        3.0,
        &scale_text(scale),
        "c",
    ));
}

/// One page with a title and a line of text, for a document with nothing to draw.
pub fn note_page(title: &str, note: &str) -> Value {
    let items = vec![
        text("text", [MARGIN, PAGE[1] - MARGIN - 6.0], 5.0, title, "l"),
        text("text", [MARGIN, PAGE[1] - MARGIN - 14.0], 3.5, note, "l"),
    ];
    page(1.0, [0.0, 0.0], &["text"], items)
}

/// One page for each sheet of the plan: the sheet, the parts with their
/// labels and sizes, the saw lines with their numbers in the saw order,
/// and the offcuts to keep.
pub fn plan_pages(plan: &Plan) -> Vec<Value> {
    let count = plan.sheets.len();
    let room = [PAGE[0] - 2.0 * MARGIN, PAGE[1] - 2.0 * MARGIN - HEAD];
    plan.sheets
        .iter()
        .map(|s| {
            let sc = scale_for(s.length, s.width, room);
            let origin = [MARGIN, MARGIN];
            let mut items = vec![rect("sheet", [0.0, 0.0], [s.length, s.width])];
            let source = match &s.source {
                crate::plan::SheetSource::Stock => "new sheet".to_string(),
                crate::plan::SheetSource::Offcut(id) => format!("offcut {id}"),
            };
            let top = PAGE[1] - MARGIN;
            items.push(text(
                "text",
                model(sc, origin, [MARGIN, top - 5.0]),
                4.5,
                &format!(
                    "Sheet {} of {}: {} {} mm, {} x {} mm, {}",
                    s.index,
                    count,
                    s.material,
                    fmt(s.thickness),
                    fmt(s.length),
                    fmt(s.width),
                    source
                ),
                "l",
            ));
            items.push(text(
                "text",
                model(sc, origin, [MARGIN, top - 12.0]),
                3.0,
                &format!(
                    "{} parts, {} cuts in the saw order, waste {:.1} %",
                    s.placements.len(),
                    s.cuts.len(),
                    s.waste_area / (s.length * s.width) * 100.0
                ),
                "l",
            ));
            for p in &s.placements {
                let r = p.rect;
                items.push(rect("parts", [r.x, r.y], [r.w, r.h]));
                let c = [r.x + r.w / 2.0, r.y + r.h / 2.0];
                items.push(text("text", [c[0], c[1] + 1.0 / sc], 3.0, &p.label, "c"));
                items.push(text(
                    "text",
                    [c[0], c[1] - 3.5 / sc],
                    2.2,
                    &format!("{} x {}", fmt(r.w), fmt(r.h)),
                    "c",
                ));
            }
            for c in &s.cuts {
                let (a, b, mid) = match c.dir {
                    CutDir::X => (
                        [c.from, c.pos],
                        [c.to, c.pos],
                        [(c.from + c.to) / 2.0, c.pos],
                    ),
                    CutDir::Y => (
                        [c.pos, c.from],
                        [c.pos, c.to],
                        [c.pos, (c.from + c.to) / 2.0],
                    ),
                };
                items.push(line("cuts", a, b));
                items.push(text(
                    "cuts",
                    [mid[0], mid[1] + 0.6 / sc],
                    2.2,
                    &c.order.to_string(),
                    "c",
                ));
            }
            for o in &s.offcuts {
                items.push(rect("offcuts", [o.x, o.y], [o.w, o.h]));
            }
            check_line(&mut items, sc, origin);
            page(
                sc,
                origin,
                &["sheet", "parts", "cuts", "offcuts", "text", "check"],
                items,
            )
        })
        .collect()
}

/// A part for a panel drawing: the part and the outline of its mesh, if
/// one exists. Without an outline the drawing shows the rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelInput {
    /// The part.
    pub part: SheetPart,
    /// The section of the mesh at half thickness.
    pub outline: Option<Outline>,
}

/// Size lines below and at the left of a box of `size`, `off` page mm away.
fn size_lines(items: &mut Vec<Value>, size: [f64; 2], sc: f64) {
    let off = 8.0 / sc;
    let tick = 2.0 / sc;
    items.push(line("dims", [0.0, -off], [size[0], -off]));
    items.push(line("dims", [0.0, -off - tick], [0.0, -off + tick]));
    items.push(line("dims", [size[0], -off - tick], [size[0], -off + tick]));
    items.push(text(
        "dims",
        [size[0] / 2.0, -off - 4.5 / sc],
        3.0,
        &fmt(size[0]),
        "c",
    ));
    items.push(line("dims", [-off, 0.0], [-off, size[1]]));
    items.push(line("dims", [-off - tick, 0.0], [-off + tick, 0.0]));
    items.push(line("dims", [-off - tick, size[1]], [-off + tick, size[1]]));
    items.push(text(
        "dims",
        [-off - tick, size[1] / 2.0],
        3.0,
        &fmt(size[1]),
        "r",
    ));
}

fn holes(items: &mut Vec<Value>, o: &Outline, sc: f64, mv: impl Fn([f64; 2]) -> [f64; 2]) {
    for h in &o.holes {
        match h {
            Hole::Circle { center, radius } => {
                let c = mv(*center);
                items.push(json!({ "d": "circle", "layer": "holes", "at": c, "r": radius }));
                items.push(text(
                    "dims",
                    [c[0] + radius + 1.0 / sc, c[1] + radius + 1.0 / sc],
                    2.2,
                    &format!("D {} ({}, {})", fmt(2.0 * radius), fmt(c[0]), fmt(c[1])),
                    "l",
                ));
            }
            Hole::Loop { points } => {
                let pts: Vec<[f64; 2]> = points.iter().map(|&q| mv(q)).collect();
                let bulges = vec![0; pts.len()];
                items.push(
                    json!({ "d": "path", "layer": "holes", "closed": true, "points": pts, "bulges": bulges }),
                );
            }
        }
    }
}

/// One page for each different part: the outline, the holes, the sizes,
/// the quantity and the material. The text of a round hole gives its
/// diameter and its center from the lower left corner of the part.
pub fn panel_pages(panels: &[PanelInput]) -> Vec<Value> {
    let mut seen: Vec<&str> = Vec::new();
    let mut pages = Vec::new();
    let room = [
        PAGE[0] - 2.0 * MARGIN - DIM_ROOM,
        PAGE[1] - 2.0 * MARGIN - DIM_ROOM - HEAD,
    ];
    for pn in panels {
        if seen.contains(&pn.part.id.as_str()) {
            continue;
        }
        seen.push(&pn.part.id);
        let p = &pn.part;
        let (min, size) = match &pn.outline {
            Some(o) => (o.min, o.size),
            None => ([0.0, 0.0], [p.length, p.width]),
        };
        let sc = scale_for(size[0], size[1], room);
        let origin = [MARGIN + DIM_ROOM, MARGIN + DIM_ROOM];
        let mv = |q: [f64; 2]| [q[0] - min[0], q[1] - min[1]];
        let mut items = Vec::new();
        match &pn.outline {
            Some(o) => {
                let pts: Vec<[f64; 2]> = o.outer.iter().map(|&q| mv(q)).collect();
                let bulges = vec![0; pts.len()];
                items.push(json!({ "d": "path", "layer": "outline", "closed": true, "points": pts, "bulges": bulges }));
                holes(&mut items, o, sc, mv);
            }
            None => items.push(rect("outline", [0.0, 0.0], size)),
        }
        size_lines(&mut items, size, sc);
        let grain = if p.grain == Grain::Fixed {
            ", grain along the length"
        } else {
            ""
        };
        let top = PAGE[1] - MARGIN;
        items.push(text(
            "text",
            model(sc, origin, [MARGIN, top - 5.0]),
            4.5,
            &p.label,
            "l",
        ));
        items.push(text(
            "text",
            model(sc, origin, [MARGIN, top - 12.0]),
            3.0,
            &format!(
                "{} x {} x {} mm, {}, quantity {}{}",
                fmt(p.length),
                fmt(p.width),
                fmt(p.thickness),
                p.material,
                p.quantity,
                grain
            ),
            "l",
        ));
        check_line(&mut items, sc, origin);
        pages.push(page(
            sc,
            origin,
            &["outline", "holes", "dims", "text", "check"],
            items,
        ));
    }
    pages
}
