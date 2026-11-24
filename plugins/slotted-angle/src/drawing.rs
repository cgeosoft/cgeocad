//! The beam cutting plan and the cut list as drawing pages, in the "Drawing page" shape of PLAN.md Appendix D.
//!
//! The conventions are those of the drawing crate: the items are in mm of the steel, the y axis points up, and a
//! point `p` is at `p * scale` on the paper (the origin is 0). Text sizes are in paper mm. One bar for each group
//! of equal beams, to scale: the outline, the round holes, a cut mark at each cut, and hatched lead, offcuts and
//! rest. The cut list is a table of the pieces and of the raw beams at 1:1.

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

/// The text size of the plan in paper mm.
const FONT: f64 = 3.5;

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

/// Hatch lines at 45 degrees in the box from `x0` to `x1` and from `y0` up to `y0 + h`.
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
                [c + lo * h, y0 + lo * h],
                [c + hi * h, y0 + hi * h],
            ));
        }
        c += HATCH;
    }
}

/// The items of one bar with its texts. `top` is the top of the row, `fd` is the text size in mm of the steel.
fn bar(
    items: &mut Vec<Value>,
    profile: &Profile,
    plan: &Plan,
    group: &BeamGroup,
    x: f64,
    top: f64,
    fd: f64,
) {
    let spec = &plan.spec;
    let h = profile.flange;
    let names: Vec<String> = group.pieces.iter().map(|n| format!("{n}u")).collect();
    items.push(text(
        [x, top - fd],
        FONT,
        &format!("{} x   {}", group.count, names.join("  ")),
        "l",
    ));
    let rest = group.layout.offcuts.iter().sum::<f64>() + group.layout.lead + group.layout.tail;
    items.push(text(
        [x + spec.length, top - fd],
        FONT,
        &format!("lead, offcuts and rest {}", mm(rest)),
        "r",
    ));
    let y0 = top - 1.6 * fd - h;
    items.push(json!({ "d": "rect", "layer": "outline", "at": [x, y0], "size": [spec.length, h] }));
    // Round holes of the raw beam: the first one, then one each unit.
    let unit = 4.0 * spec.step;
    let mut hx = (spec.first_cut + spec.step).rem_euclid(unit);
    while hx < spec.length {
        items.push(json!({ "d": "circle", "layer": "holes", "at": [x + hx, y0 + profile.hole_line], "r": profile.round / 2.0 }));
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
        hatch(items, x + a, x + b, y0, h);
    }
    for &c in &lay.cuts {
        items.push(line(
            "cuts",
            [x + c, y0 - 0.4 * fd],
            [x + c, y0 + h + 0.4 * fd],
        ));
    }
    for p in &lay.pieces {
        items.push(text(
            [x + (p.start + p.end) / 2.0, y0 - 1.4 * fd],
            FONT,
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
fn row_height(profile: &Profile, fd: f64) -> f64 {
    profile.flange + 4.0 * fd
}

/// The pages of the plan. `fit` gives A4 pages with as many bars as fit, and after them the cut list pages when
/// the plan has beams. Without `fit` there is one page with all bars, as high as necessary: for a window.
pub fn pages(plan: &Plan, profile: &Profile, fit: bool) -> Vec<Value> {
    let scale = scale_for(plan.spec.length);
    let fd = FONT / scale;
    let margin = MARGIN / scale;
    let row = row_height(profile, fd);
    let head = 2.5 * fd;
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
    let mut out: Vec<Value> = chunks
        .into_iter()
        .enumerate()
        .map(|(i, groups)| {
            let size = if fit {
                A4
            } else {
                let rows = groups.len().max(1) as f64;
                [A4[0], (2.0 * margin + head + rows * row) * scale]
            };
            let height = size[1] / scale;
            let mut items = Vec::new();
            let mut head_text = title(plan, profile);
            if total > 1 {
                head_text = format!("{head_text}, page {} of {total}", i + 1);
            }
            items.push(text([margin, height - margin - fd], FONT, &head_text, "l"));
            if groups.is_empty() {
                items.push(text(
                    [margin, height - margin - head - fd],
                    FONT,
                    "No angles to cut.",
                    "l",
                ));
            }
            for (j, g) in groups.iter().enumerate() {
                let top = height - margin - head - j as f64 * row;
                bar(&mut items, profile, plan, g, margin, top, fd);
            }
            page(size, scale, items)
        })
        .collect();
    if fit && !plan.groups.is_empty() {
        out.extend(cut_list(plan, profile));
    }
    out
}

/// The pieces of the plan as `(units, quantity)`, longest first.
fn pieces(plan: &Plan) -> Vec<(u32, usize)> {
    let mut out: Vec<(u32, usize)> = Vec::new();
    for g in &plan.groups {
        for &n in &g.pieces {
            match out.iter_mut().find(|e| e.0 == n) {
                Some(e) => e.1 += g.count,
                None => out.push((n, g.count)),
            }
        }
    }
    out.sort_by_key(|e| std::cmp::Reverse(e.0));
    out
}

/// A table at 1:1: the column x places with their alignment, a line under the head and the rows.
struct Table {
    items: Vec<Value>,
    y: f64,
}

/// The line height of the cut list in paper mm.
const LINE: f64 = 6.0;

impl Table {
    fn row(&mut self, cols: &[(f64, &str)], cells: &[String]) {
        for ((x, align), cell) in cols.iter().zip(cells) {
            self.items.push(text([*x, self.y], FONT, cell, align));
        }
        self.y -= LINE;
    }

    fn rule(&mut self, x0: f64, x1: f64) {
        let y = self.y + LINE - 1.5;
        self.items.push(line("outline", [x0, y], [x1, y]));
    }
}

/// The cut list pages: the pieces with their length and quantity, and the raw beams with their pieces and rest.
fn cut_list(plan: &Plan, profile: &Profile) -> Vec<Value> {
    let top = A4[1] - MARGIN - 6.0;
    let bottom = MARGIN + LINE;
    let mut pages: Vec<Vec<Value>> = Vec::new();
    let mut t = Table {
        items: Vec::new(),
        y: top,
    };
    let head = format!(
        "Beam cut list: {} raw beams of {} ({}), kerf {}",
        plan.count,
        mm(plan.spec.length),
        profile.name,
        mm(plan.spec.kerf)
    );
    t.items.push(text([MARGIN, top], 5.0, &head, "l"));
    t.y -= 2.0 * LINE;
    let pc = [(MARGIN, "l"), (MARGIN + 60.0, "r"), (MARGIN + 85.0, "r")];
    t.row(&pc, &["Angle".into(), "Length".into(), "Qty".into()]);
    t.rule(MARGIN, MARGIN + 90.0);
    let next = |t: &mut Table, pages: &mut Vec<Vec<Value>>| {
        if t.y < bottom {
            pages.push(std::mem::take(&mut t.items));
            t.y = top;
        }
    };
    for (n, q) in pieces(plan) {
        next(&mut t, &mut pages);
        t.row(
            &pc,
            &[format!("{n}u"), mm(profile.piece_length(n)), q.to_string()],
        );
    }
    for (n, q) in &plan.too_long {
        next(&mut t, &mut pages);
        t.row(
            &pc,
            &[
                format!("{n}u"),
                mm(profile.piece_length(*n)),
                format!("{q}, too long"),
            ],
        );
    }
    t.y -= LINE;
    next(&mut t, &mut pages);
    let bc = [
        (MARGIN + 12.0, "r"),
        (MARGIN + 17.0, "l"),
        (A4[0] - MARGIN, "r"),
    ];
    t.row(
        &bc,
        &["Qty".into(), "Pieces of one raw beam".into(), "Rest".into()],
    );
    t.rule(MARGIN, A4[0] - MARGIN);
    for g in &plan.groups {
        next(&mut t, &mut pages);
        let names: Vec<String> = g.pieces.iter().map(|n| format!("{n}u")).collect();
        let rest = g.layout.offcuts.iter().sum::<f64>() + g.layout.lead + g.layout.tail;
        t.row(&bc, &[g.count.to_string(), names.join(" "), mm(rest)]);
    }
    pages.push(t.items);
    pages
        .into_iter()
        .map(|items| page(A4, 1.0, items))
        .collect()
}
