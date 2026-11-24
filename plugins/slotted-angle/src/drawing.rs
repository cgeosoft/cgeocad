//! The beam cutting plan as drawing pages, in the "Drawing page" shape of PLAN.md Appendix D.
//!
//! The items are in mm of the steel. `scale` gives the size on the paper. The y axis points down. One bar for
//! each group of equal beams, to scale: the outline, the round holes, a cut mark at each cut, and hatched lead,
//! offcuts and rest.

use crate::analysis::mm;
use crate::plan::{BeamGroup, Plan};
use crate::profile::Profile;
use serde_json::{Value, json};

/// The paper size of a document page: A4 landscape, in mm.
pub const A4: [f64; 2] = [297.0, 210.0];

/// The paper margin in mm.
const MARGIN: f64 = 10.0;

/// The layers of the pages.
const LAYERS: [&str; 5] = ["outline", "hatch", "cuts", "holes", "text"];

/// The space of the hatch lines in mm of the steel.
const HATCH: f64 = 12.0;

/// The paper scale for a raw beam of `length` mm: 1:10, 1:20, 1:50 or 1:100, the largest that fits the width.
fn scale_for(length: f64) -> f64 {
    let room = A4[0] - 2.0 * MARGIN;
    [0.1, 0.05, 0.02, 0.01]
        .into_iter()
        .find(|s| length * s <= room)
        .unwrap_or(room / length.max(1.0))
}

fn text(at: [f64; 2], size: f64, value: &str, align: &str) -> Value {
    json!({ "d": "text", "layer": "text", "at": at, "size": size, "text": value, "align": align })
}

fn line(layer: &str, a: [f64; 2], b: [f64; 2]) -> Value {
    json!({ "d": "path", "layer": layer, "closed": false, "points": [a, b], "bulges": [0, 0] })
}

/// Hatch lines at 45 degrees in the box from `x0` to `x1` and from `y0` to `y0 + h`.
fn hatch(items: &mut Vec<Value>, x0: f64, x1: f64, y0: f64, h: f64) {
    if x1 - x0 < 0.01 {
        return;
    }
    let mut c = x0 - h;
    while c < x1 {
        let lo = ((x0 - c) / h).max(0.0);
        let hi = ((x1 - c) / h).min(1.0);
        if hi > lo {
            items.push(line(
                "hatch",
                [c + lo * h, y0 + h - lo * h],
                [c + hi * h, y0 + h - hi * h],
            ));
        }
        c += HATCH;
    }
}

/// The items of one bar with its texts. `y` is the top of the row.
fn bar(
    items: &mut Vec<Value>,
    profile: &Profile,
    plan: &Plan,
    group: &BeamGroup,
    x: f64,
    y: f64,
    font: f64,
) {
    let spec = &plan.spec;
    let h = profile.flange;
    let names: Vec<String> = group.pieces.iter().map(|n| format!("{n}u")).collect();
    items.push(text(
        [x, y + font],
        font,
        &format!("{} x   {}", group.count, names.join("  ")),
        "l",
    ));
    let rest = group.layout.offcuts.iter().sum::<f64>() + group.layout.lead + group.layout.tail;
    items.push(text(
        [x + spec.length, y + font],
        font,
        &format!("lead, offcuts and rest {}", mm(rest)),
        "r",
    ));
    let top = y + 1.6 * font;
    items
        .push(json!({ "d": "rect", "layer": "outline", "at": [x, top], "size": [spec.length, h] }));
    // Round holes of the raw beam: the first one, then one each unit.
    let unit = 4.0 * spec.step;
    let mut hx = (spec.first_cut + spec.step).rem_euclid(unit);
    while hx < spec.length {
        items.push(json!({ "d": "circle", "layer": "holes", "at": [x + hx, top + h - profile.hole_line], "r": profile.round / 2.0 }));
        hx += unit;
    }
    let lay = &group.layout;
    let mut free = Vec::new();
    match (lay.pieces.first(), lay.pieces.last()) {
        (Some(first), Some(last)) => {
            free.push((0.0, first.start));
            for w in lay.pieces.windows(2) {
                free.push((w[0].end, w[1].start));
            }
            free.push((last.end, spec.length));
        }
        _ => free.push((0.0, spec.length)),
    }
    for (a, b) in free {
        hatch(items, x + a, x + b, top, h);
    }
    for &c in &lay.cuts {
        items.push(line(
            "cuts",
            [x + c, top - 0.4 * font],
            [x + c, top + h + 0.4 * font],
        ));
    }
    for p in &lay.pieces {
        items.push(text(
            [x + (p.start + p.end) / 2.0, top + h + 1.4 * font],
            font,
            &format!("{}u", p.units),
            "c",
        ));
    }
}

fn page(size: [f64; 2], scale: f64, items: Vec<Value>) -> Value {
    json!({ "size": size, "unit": "mm", "scale": scale, "layers": LAYERS, "items": items })
}

fn title(plan: &Plan, profile: &Profile) -> String {
    format!(
        "Beam cutting plan: {} raw beams of {} ({}), kerf {}",
        plan.count,
        mm(plan.spec.length),
        profile.name,
        mm(plan.spec.kerf)
    )
}

/// The height of one row in mm of the steel.
fn row_height(profile: &Profile, font: f64) -> f64 {
    profile.flange + 4.0 * font
}

/// The pages of the plan. `fit` gives A4 pages with as many bars as fit. Without `fit` there is one page with
/// all bars, as high as necessary: for a window.
pub fn pages(plan: &Plan, profile: &Profile, fit: bool) -> Vec<Value> {
    let scale = scale_for(plan.spec.length);
    let font = 3.5 / scale;
    let margin = MARGIN / scale;
    let row = row_height(profile, font);
    let head = 2.5 * font;
    let per_page = if fit {
        (((A4[1] / scale - 2.0 * margin - head) / row).floor() as usize).max(1)
    } else {
        plan.groups.len().max(1)
    };
    let chunks: Vec<&[BeamGroup]> = if plan.groups.is_empty() {
        vec![&[]]
    } else {
        plan.groups.chunks(per_page).collect()
    };
    let total = chunks.len();
    chunks
        .into_iter()
        .enumerate()
        .map(|(i, groups)| {
            let mut items = Vec::new();
            let mut head_text = title(plan, profile);
            if total > 1 {
                head_text = format!("{head_text}, page {} of {total}", i + 1);
            }
            items.push(text([margin, margin + font], font, &head_text, "l"));
            if groups.is_empty() {
                items.push(text(
                    [margin, margin + head + font],
                    font,
                    "No angles to cut.",
                    "l",
                ));
            }
            for (j, g) in groups.iter().enumerate() {
                bar(
                    &mut items,
                    profile,
                    plan,
                    g,
                    margin,
                    margin + head + j as f64 * row,
                    font,
                );
            }
            let size = if fit {
                A4
            } else {
                let rows = groups.len().max(1) as f64;
                [A4[0], (2.0 * margin + head + rows * row) * scale]
            };
            page(size, scale, items)
        })
        .collect()
}
