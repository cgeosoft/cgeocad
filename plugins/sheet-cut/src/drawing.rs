//! The documents as drawing pages (JSON in the shape of the drawing
//! crate). Positions and sizes of lines are in model mm. The `scale` of a
//! page changes model mm to page mm. The `size` of a text is in page mm.

use crate::input::{Grain, SheetPart};
use crate::outline::{Hole, Outline};
use crate::plan::{CutDir, Plan, fmt};
use serde_json::{Value, json};

/// The layers of the pages. The names suit DXF: lower case, no spaces.
pub const LAYERS: [&str; 8] = [
    "sheet", "parts", "cuts", "offcuts", "outline", "holes", "dims", "text",
];

/// A4 landscape, in mm.
const PAGE: [f64; 2] = [297.0, 210.0];
const MARGIN: f64 = 12.0;
/// Room for the text above the drawing, in page mm.
const HEAD: f64 = 30.0;

fn scale_for(w: f64, h: f64) -> f64 {
    let sx = (PAGE[0] - 2.0 * MARGIN) / w.max(1.0);
    let sy = (PAGE[1] - 2.0 * MARGIN - HEAD) / h.max(1.0);
    sx.min(sy).min(1.0)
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

fn page(scale: f64, layers: &[&str], items: Vec<Value>) -> Value {
    json!({ "size": PAGE, "unit": "mm", "scale": scale, "layers": layers, "items": items })
}

/// One page for each sheet of the plan: the sheet, the parts with their
/// labels and sizes, the saw lines with their numbers in the saw order,
/// and the offcuts to keep.
pub fn plan_pages(plan: &Plan) -> Vec<Value> {
    let count = plan.sheets.len();
    plan.sheets
        .iter()
        .map(|s| {
            let sc = scale_for(s.length, s.width);
            let mut items = vec![rect("sheet", [0.0, 0.0], [s.length, s.width])];
            let source = match &s.source {
                crate::plan::SheetSource::Stock => "new sheet".to_string(),
                crate::plan::SheetSource::Offcut(id) => format!("offcut {id}"),
            };
            items.push(text(
                "text",
                [0.0, s.width + 14.0 / sc],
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
                [0.0, s.width + 7.0 / sc],
                3.0,
                &format!(
                    "{} parts, {} cuts, waste {:.1} %",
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
                items.push(text("text", [c[0], c[1] + 2.0 / sc], 3.0, &p.label, "c"));
                items.push(text(
                    "text",
                    [c[0], c[1] - 3.0 / sc],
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
                items.push(text("cuts", mid, 2.5, &c.order.to_string(), "c"));
            }
            for o in &s.offcuts {
                items.push(rect("offcuts", [o.x, o.y], [o.w, o.h]));
            }
            page(sc, &["sheet", "parts", "cuts", "offcuts", "text"], items)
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

/// One page for each different part: the outline, the holes, the sizes,
/// the quantity and the material.
pub fn panel_pages(panels: &[PanelInput]) -> Vec<Value> {
    let mut seen: Vec<&str> = Vec::new();
    let mut pages = Vec::new();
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
        let sc = scale_for(size[0] + 40.0, size[1] + 40.0);
        let mv = |q: [f64; 2]| [q[0] - min[0], q[1] - min[1]];
        let mut items = Vec::new();
        match &pn.outline {
            Some(o) => {
                let pts: Vec<[f64; 2]> = o.outer.iter().map(|&q| mv(q)).collect();
                let bulges = vec![0; pts.len()];
                items.push(json!({ "d": "path", "layer": "outline", "closed": true, "points": pts, "bulges": bulges }));
                for h in &o.holes {
                    match h {
                        Hole::Circle { center, radius } => {
                            let c = mv(*center);
                            items.push(
                                json!({ "d": "circle", "layer": "holes", "at": c, "r": radius }),
                            );
                            items.push(text(
                                "dims",
                                [c[0] + radius + 1.5 / sc, c[1] + radius + 1.5 / sc],
                                2.2,
                                &format!("D {}", fmt(2.0 * radius)),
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
            None => items.push(rect("outline", [0.0, 0.0], size)),
        }
        // Size lines below and at the left.
        let off = 8.0 / sc;
        items.push(line("dims", [0.0, -off], [size[0], -off]));
        items.push(line("dims", [0.0, -off - 2.0 / sc], [0.0, -off + 2.0 / sc]));
        items.push(line(
            "dims",
            [size[0], -off - 2.0 / sc],
            [size[0], -off + 2.0 / sc],
        ));
        items.push(text(
            "dims",
            [size[0] / 2.0, -off - 4.5 / sc],
            3.0,
            &fmt(size[0]),
            "c",
        ));
        items.push(line("dims", [-off, 0.0], [-off, size[1]]));
        items.push(line("dims", [-off - 2.0 / sc, 0.0], [-off + 2.0 / sc, 0.0]));
        items.push(line(
            "dims",
            [-off - 2.0 / sc, size[1]],
            [-off + 2.0 / sc, size[1]],
        ));
        items.push(text(
            "dims",
            [-off - 2.0 / sc, size[1] / 2.0],
            3.0,
            &fmt(size[1]),
            "r",
        ));
        let grain = if p.grain == Grain::Fixed {
            ", grain along the length"
        } else {
            ""
        };
        items.push(text("text", [0.0, size[1] + 16.0 / sc], 4.5, &p.label, "l"));
        items.push(text(
            "text",
            [0.0, size[1] + 9.0 / sc],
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
        pages.push(page(sc, &["outline", "holes", "dims", "text"], items));
    }
    pages
}
