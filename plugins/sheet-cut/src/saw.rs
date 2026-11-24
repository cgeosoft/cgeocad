//! The saw order of a packed sheet and the change to the real frame.

use crate::input::Stock;
use crate::packer::{Bin, EPS, Item, Source};
use crate::plan::{Cut, CutDir, CutKind, Placement, PlanSheet, Rect, SheetSource};

/// A cut in the normal frame of the packer.
pub(crate) struct NCut {
    pub dir: CutDir,
    pub pos: f64,
    pub from: f64,
    pub to: f64,
    pub kind: CutKind,
}

/// The cuts of a bin in saw order: trim, then for each strip the strip cut,
/// the cross cuts and the splits of each column.
pub(crate) fn cuts(b: &Bin, kerf: f64) -> Vec<NCut> {
    let k = kerf / 2.0;
    let mut out = Vec::new();
    let mut push = |dir, pos, from, to, kind| {
        out.push(NCut {
            dir,
            pos,
            from,
            to,
            kind,
        })
    };
    if b.spec.trim > EPS {
        push(CutDir::X, b.y0 - k, 0.0, b.lx, CutKind::Trim);
        push(CutDir::X, b.y1 + k, 0.0, b.lx, CutKind::Trim);
        push(CutDir::Y, b.x0 - k, b.y0, b.y1, CutKind::Trim);
        push(CutDir::Y, b.x1 + k, b.y0, b.y1, CutKind::Trim);
    }
    for s in &b.strips {
        let top = s.y + s.h;
        if top < b.y1 - EPS {
            push(CutDir::X, top + k, b.x0, b.x1, CutKind::Strip);
        }
        for c in &s.cols {
            let right = c.x + c.w;
            if right < b.x1 - EPS {
                push(CutDir::Y, right + k, s.y, top, CutKind::Cross);
            }
        }
        for c in &s.cols {
            for it in &c.items {
                let end = it.y + it.h;
                if end < top - EPS {
                    push(CutDir::X, end + k, c.x, c.x + c.w, CutKind::Split);
                }
                let right = it.x + it.w;
                if right < c.x + c.w - EPS && right < b.x1 - EPS {
                    push(CutDir::Y, right + k, it.y, end, CutKind::Split);
                }
            }
        }
    }
    out
}

/// True when the cut lies on an edge of the item.
fn touches(c: &NCut, it: &Item, k: f64) -> bool {
    let on = |edge_lo: f64, edge_hi: f64, pos: f64| {
        (pos - k - edge_hi).abs() < 1e-6 || (pos + k - edge_lo).abs() < 1e-6
    };
    match c.dir {
        CutDir::X => {
            on(it.y, it.y + it.h, c.pos) && c.from < it.x + it.w - EPS && c.to > it.x + EPS
        }
        CutDir::Y => {
            on(it.x, it.x + it.w, c.pos) && c.from < it.y + it.h - EPS && c.to > it.y + EPS
        }
    }
}

fn swap(d: CutDir) -> CutDir {
    match d {
        CutDir::X => CutDir::Y,
        CutDir::Y => CutDir::X,
    }
}

fn rest_ok(w: f64, h: f64, min: [f64; 2]) -> bool {
    w > EPS && h > EPS && w.max(h) >= min[0] - EPS && w.min(h) >= min[1] - EPS
}

/// The plan sheet of a bin, in the real frame of the sheet. `who` gives
/// the id, label and copy of a piece. `offcut` gives the id of an offcut.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sheet(
    b: &Bin,
    transposed: bool,
    index: u32,
    material: &str,
    thickness: f64,
    stock: &Stock,
    who: &dyn Fn(usize) -> (String, String, u32),
    offcut: &dyn Fn(usize) -> String,
) -> PlanSheet {
    let k = stock.kerf / 2.0;
    let real = |x: f64, y: f64, w: f64, h: f64| {
        if transposed {
            Rect {
                x: y,
                y: x,
                w: h,
                h: w,
            }
        } else {
            Rect { x, y, w, h }
        }
    };
    let items: Vec<&Item> = b
        .strips
        .iter()
        .flat_map(|s| s.cols.iter().flat_map(|c| c.items.iter()))
        .collect();
    let ncuts = cuts(b, stock.kerf);
    let mut labels: Vec<Vec<String>> = vec![Vec::new(); ncuts.len()];
    let mut placements = Vec::new();
    let mut parts_area = 0.0;
    for it in &items {
        let (id, label, copy) = who(it.piece);
        if let Some(last) = (0..ncuts.len()).rev().find(|&i| touches(&ncuts[i], it, k)) {
            labels[last].push(label.clone());
        }
        parts_area += it.w * it.h;
        placements.push(Placement {
            part: id,
            label,
            copy,
            rect: real(it.x, it.y, it.w, it.h),
            rotated: it.rotated,
        });
    }
    let cuts: Vec<Cut> = ncuts
        .iter()
        .zip(labels)
        .enumerate()
        .map(|(i, (c, l))| Cut {
            order: i as u32 + 1,
            dir: if transposed { swap(c.dir) } else { c.dir },
            pos: c.pos,
            from: c.from,
            to: c.to,
            kind: c.kind,
            part: if l.is_empty() {
                None
            } else {
                Some(l.join(", "))
            },
        })
        .collect();
    let mut rests = Vec::new();
    for s in &b.strips {
        let w = b.x1 - s.next_x;
        if rest_ok(w, s.h, stock.min_offcut) {
            rests.push(real(s.next_x, s.y, w, s.h));
        }
    }
    let h = b.y1 - b.next_y;
    if rest_ok(b.x1 - b.x0, h, stock.min_offcut) {
        rests.push(real(b.x0, b.next_y, b.x1 - b.x0, h));
    }
    let source = match b.spec.source {
        Source::Stock => SheetSource::Stock,
        Source::Offcut(k) => SheetSource::Offcut(offcut(k)),
    };
    PlanSheet {
        index,
        material: material.to_string(),
        thickness,
        length: b.spec.length,
        width: b.spec.width,
        grain: b.spec.grain,
        trim: b.spec.trim,
        source,
        placements,
        cuts,
        offcuts: rests,
        parts_area,
        waste_area: b.spec.length * b.spec.width - parts_area,
    }
}
