//! The sheet plan: parts on sheets, saw order, totals and findings.

use crate::input::{Grain, SheetPart, SheetSize, Stock, StockGrain, same_material, same_thickness};
use crate::packer::{self, BinSpec, EPS, Packing, Piece, Rng, Source, Variant};
use serde::Serialize;

/// The direction of the saw line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CutDir {
    /// The line goes along the x axis (the sheet length). `pos` is a y value.
    X,
    /// The line goes along the y axis (the sheet width). `pos` is an x value.
    Y,
}

/// The kind of a cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CutKind {
    /// Removes the trim edge of a new sheet.
    Trim,
    /// Cuts a strip off the sheet.
    Strip,
    /// Cuts a strip into pieces.
    Cross,
    /// Cuts a piece from the rest of its column.
    Split,
}

/// One cut of the saw order.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Cut {
    /// The number in the saw order of the sheet, from 1.
    pub order: u32,
    /// The direction of the saw line.
    pub dir: CutDir,
    /// The middle of the saw line, in mm from the sheet corner.
    pub pos: f64,
    /// Start of the saw line along its direction, in mm.
    pub from: f64,
    /// End of the saw line along its direction, in mm.
    pub to: f64,
    /// The kind of the cut.
    pub kind: CutKind,
    /// The label of the piece that this cut makes free, if one.
    pub part: Option<String>,
}

/// A rectangle on a sheet, in mm from the sheet corner.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Bottom edge.
    pub y: f64,
    /// Size along x.
    pub w: f64,
    /// Size along y.
    pub h: f64,
}

/// One copy of a part on a sheet.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Placement {
    /// The id of the part.
    pub part: String,
    /// The label of the part.
    pub label: String,
    /// The number of this copy, from 1.
    pub copy: u32,
    /// The place and size on the sheet.
    pub rect: Rect,
    /// True when the length of the part goes along the y axis of the sheet.
    pub rotated: bool,
}

/// Where a plan sheet comes from.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SheetSource {
    /// A new stock sheet.
    Stock,
    /// An offcut of the user, with its id.
    Offcut(String),
}

/// One sheet of the plan.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlanSheet {
    /// The number of the sheet in the plan, from 1.
    pub index: u32,
    /// The material name.
    pub material: String,
    /// Thickness in mm.
    pub thickness: f64,
    /// Length in mm (x axis).
    pub length: f64,
    /// Width in mm (y axis).
    pub width: f64,
    /// The grain direction.
    pub grain: StockGrain,
    /// The trim edge on each side, in mm. Zero for offcuts.
    pub trim: f64,
    /// Stock sheet or offcut.
    pub source: SheetSource,
    /// The parts on the sheet.
    pub placements: Vec<Placement>,
    /// The saw order.
    pub cuts: Vec<Cut>,
    /// The rests that are large enough to keep.
    pub offcuts: Vec<Rect>,
    /// The area of the parts, in mm2.
    pub parts_area: f64,
    /// The area of the sheet less the area of the parts, in mm2.
    pub waste_area: f64,
}

/// The totals of one material and thickness.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MaterialTotal {
    /// The material name.
    pub material: String,
    /// Thickness in mm.
    pub thickness: f64,
    /// The stock sheet size that the plan uses: length and width in mm.
    pub sheet_size: [f64; 2],
    /// The number of new stock sheets.
    pub sheets: u32,
    /// The number of offcuts of the user that the plan uses.
    pub offcuts_used: u32,
    /// The smallest possible number of new sheets from the areas alone.
    pub lower_bound: u32,
    /// The area of the parts, in mm2.
    pub parts_area: f64,
    /// The area of the used sheets and offcuts, in mm2.
    pub sheet_area: f64,
    /// `sheet_area` less `parts_area`, in mm2.
    pub waste_area: f64,
    /// The waste as a percent of `sheet_area`.
    pub waste_percent: f64,
}

/// The level of a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// The plan is not complete.
    Warning,
    /// Information.
    Note,
}

/// A problem or a note about the plan.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    /// The level.
    pub level: Level,
    /// A short code: `no-stock`, `too-large` or `bad-size`.
    pub code: String,
    /// The text for the user.
    pub text: String,
    /// The facts of the part.
    pub facts: Vec<u32>,
}

/// A rest that is large enough to keep.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReusableOffcut {
    /// The index of the plan sheet.
    pub sheet: u32,
    /// The material name.
    pub material: String,
    /// Thickness in mm.
    pub thickness: f64,
    /// The rectangle on the sheet.
    pub rect: Rect,
}

/// The full sheet plan.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Plan {
    /// The sheets with their parts and cuts.
    pub sheets: Vec<PlanSheet>,
    /// The totals for each material and thickness.
    pub totals: Vec<MaterialTotal>,
    /// The problems. A part in a finding is not on a sheet.
    pub findings: Vec<Finding>,
    /// The waste of all sheets, in mm2.
    pub waste_area: f64,
    /// The waste as a percent of the area of all used sheets.
    pub waste_percent: f64,
    /// The rests that are large enough to keep.
    pub offcuts: Vec<ReusableOffcut>,
    /// The number of all cuts.
    pub cut_count: u32,
}

/// Options of the search.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanOptions {
    /// The number of random changes of the best order to try.
    pub tries: u32,
    /// The start value of the random source. The same seed gives the same
    /// plan.
    pub seed: u64,
}

impl Default for PlanOptions {
    fn default() -> Self {
        PlanOptions {
            tries: 120,
            seed: 0x5eed_c0ca_d000_0001,
        }
    }
}

/// Makes a sheet plan with the default options.
pub fn plan(parts: &[SheetPart], stock: &Stock) -> Plan {
    plan_with(parts, stock, &PlanOptions::default())
}

/// The smallest possible number of new sheets of `size` for `parts`: the
/// area of the parts less the usable area of the offcuts, divided by the
/// usable area of one sheet, rounded up.
pub fn area_lower_bound(parts: &[SheetPart], size: &SheetSize, stock: &Stock) -> u32 {
    let area: f64 = parts
        .iter()
        .filter(|p| {
            same_material(&p.material, &size.material)
                && same_thickness(p.thickness, size.thickness)
        })
        .map(|p| p.length * p.width * p.quantity as f64)
        .sum();
    let off: f64 = stock
        .offcuts
        .iter()
        .filter(|o| {
            same_material(&o.material, &size.material)
                && same_thickness(o.thickness, size.thickness)
        })
        .map(|o| o.length * o.width * o.quantity as f64)
        .sum();
    let usable = (size.length - 2.0 * stock.trim) * (size.width - 2.0 * stock.trim);
    if usable <= 0.0 {
        return 0;
    }
    (((area - off).max(0.0) / usable) - 1e-9).ceil().max(0.0) as u32
}

/// One copy of a part, with its origin.
struct Copy {
    part: usize,
    copy: u32,
}

/// The score of a packing: smaller is better.
fn score(p: &Packing, kerf: f64) -> (usize, usize, f64, usize) {
    let stock = p
        .bins
        .iter()
        .filter(|b| b.spec.source == Source::Stock)
        .count();
    let least = p.bins.iter().map(|b| b.area).fold(f64::INFINITY, f64::min);
    let cuts: usize = p.bins.iter().map(|b| crate::saw::cuts(b, kerf).len()).sum();
    (
        p.unplaced.len(),
        stock,
        if least.is_finite() { least } else { 0.0 },
        cuts,
    )
}

fn less(a: &(usize, usize, f64, usize), b: &(usize, usize, f64, usize)) -> bool {
    (a.0, a.1) < (b.0, b.1)
        || ((a.0, a.1) == (b.0, b.1)
            && (a.2 < b.2 - 1.0 || ((a.2 - b.2).abs() <= 1.0 && a.3 < b.3)))
}

type Score = (usize, usize, f64, usize);
type Best = Option<(Packing, Score, Vec<usize>)>;

type Key = fn(&Piece) -> f64;

const KEYS: [Key; 6] = [
    |p| p.len.max(p.wid),
    |p| p.len.min(p.wid),
    |p| p.len * p.wid,
    |p| p.len + p.wid,
    |p| p.len,
    |p| p.wid,
];

/// Searches for the best packing of one group on one sheet size.
fn search(
    pieces: &[Piece],
    stock: &BinSpec,
    offcuts: &[BinSpec],
    kerf: f64,
    opts: &PlanOptions,
) -> Packing {
    let mut best: Best = None;
    let consider = |order: Vec<usize>, v: Variant, best: &mut Best| {
        let p = packer::pack(pieces, &order, stock, offcuts, kerf, &v);
        let s = score(&p, kerf);
        if best.as_ref().is_none_or(|b| less(&s, &b.1)) {
            *best = Some((p, s, order));
        }
    };
    let variants: Vec<Variant> = (0..8)
        .map(|i| Variant {
            transposed: i & 1 == 1,
            tall: i & 2 == 2,
            best_fit: i & 4 == 4,
        })
        .collect();
    for key in KEYS {
        let mut order: Vec<usize> = (0..pieces.len()).collect();
        order.sort_by(|&a, &b| key(&pieces[b]).total_cmp(&key(&pieces[a])).then(a.cmp(&b)));
        for v in &variants {
            consider(order.clone(), *v, &mut best);
        }
    }
    let mut rng = Rng::new(opts.seed);
    if pieces.len() > 1 {
        for _ in 0..opts.tries {
            let mut order = best.as_ref().map(|b| b.2.clone()).unwrap_or_default();
            let swaps = 1 + rng.below(3);
            for _ in 0..swaps {
                let a = rng.below(order.len());
                let b = rng.below(order.len());
                order.swap(a, b);
            }
            let v = variants[rng.below(variants.len())];
            consider(order, v, &mut best);
        }
    }
    best.map(|b| b.0).unwrap_or(Packing {
        bins: Vec::new(),
        transposed: false,
        unplaced: Vec::new(),
    })
}

fn finding(code: &str, text: String, facts: &[u32]) -> Finding {
    Finding {
        level: Level::Warning,
        code: code.into(),
        text,
        facts: facts.to_vec(),
    }
}

/// Makes a sheet plan. Parts are grouped by material and thickness. For
/// each group the plan tries each stock size and keeps the one with the
/// least sheet area.
pub fn plan_with(parts: &[SheetPart], stock: &Stock, opts: &PlanOptions) -> Plan {
    let mut findings = Vec::new();
    let mut groups: Vec<(String, f64, Vec<usize>)> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        if p.quantity == 0 {
            continue;
        }
        if !(p.length > 0.0 && p.width > 0.0 && p.length.is_finite() && p.width.is_finite()) {
            findings.push(finding(
                "bad-size",
                format!("Part {} has no valid size.", p.label),
                &p.facts,
            ));
            continue;
        }
        match groups
            .iter_mut()
            .find(|g| same_material(&g.0, &p.material) && same_thickness(g.1, p.thickness))
        {
            Some(g) => g.2.push(i),
            None => groups.push((p.material.clone(), p.thickness, vec![i])),
        }
    }
    let mut sheets = Vec::new();
    let mut totals = Vec::new();
    for (material, thickness, members) in groups {
        let sizes: Vec<&SheetSize> = stock
            .sheets
            .iter()
            .filter(|s| {
                same_material(&s.material, &material) && same_thickness(s.thickness, thickness)
            })
            .collect();
        if sizes.is_empty() {
            // One finding for the material, with all its parts: the cause
            // is one missing sheet size.
            let labels: Vec<&str> = members.iter().map(|&i| parts[i].label.as_str()).collect();
            let facts: Vec<u32> = (members.iter())
                .flat_map(|&i| parts[i].facts.iter().copied())
                .collect();
            let sheet = crate::analysis::sheet_name(&material, &fmt(thickness));
            let text = match labels.as_slice() {
                [one] => format!("No stock sheet of {sheet} for part {one}."),
                [first @ .., last] => format!(
                    "No stock sheet of {sheet} for the parts {} and {last}.",
                    first.join(", ")
                ),
                [] => format!("No stock sheet of {sheet}."),
            };
            findings.push(finding("no-stock", text, &facts));
            continue;
        }
        let mut copies = Vec::new();
        let mut pieces = Vec::new();
        for &i in &members {
            let p = &parts[i];
            for c in 1..=p.quantity {
                copies.push(Copy { part: i, copy: c });
                pieces.push(Piece {
                    len: p.length,
                    wid: p.width,
                    fixed: p.grain == Grain::Fixed,
                });
            }
        }
        let mut offs: Vec<(BinSpec, String)> = Vec::new();
        for (k, o) in stock.offcuts.iter().enumerate() {
            if same_material(&o.material, &material) && same_thickness(o.thickness, thickness) {
                for _ in 0..o.quantity {
                    offs.push((
                        BinSpec {
                            length: o.length,
                            width: o.width,
                            grain: o.grain,
                            trim: 0.0,
                            source: Source::Offcut(k),
                        },
                        o.id.clone(),
                    ));
                }
            }
        }
        // Each offcut copy gets its own index in the pool.
        let pool: Vec<BinSpec> = offs
            .iter()
            .enumerate()
            .map(|(k, (b, _))| BinSpec {
                source: Source::Offcut(k),
                ..*b
            })
            .collect();
        let mut best: Option<(Packing, &SheetSize, (usize, f64))> = None;
        for size in &sizes {
            let spec = BinSpec {
                length: size.length,
                width: size.width,
                grain: size.grain,
                trim: stock.trim,
                source: Source::Stock,
            };
            let p = search(&pieces, &spec, &pool, stock.kerf, opts);
            let stock_n = p
                .bins
                .iter()
                .filter(|b| b.spec.source == Source::Stock)
                .count();
            let s = (p.unplaced.len(), stock_n as f64 * size.length * size.width);
            if best
                .as_ref()
                .is_none_or(|b| s.0 < b.2.0 || (s.0 == b.2.0 && s.1 < b.2.1 - EPS))
            {
                best = Some((p, size, s));
            }
        }
        let Some((packing, size, _)) = best else {
            continue;
        };
        let mut told: Vec<usize> = Vec::new();
        for &u in &packing.unplaced {
            let p = &parts[copies[u].part];
            if !told.contains(&copies[u].part) {
                told.push(copies[u].part);
                findings.push(finding(
                    "too-large",
                    format!(
                        "Part {} ({} x {} mm) does not fit a sheet of {} x {} mm.",
                        p.label,
                        fmt(p.length),
                        fmt(p.width),
                        fmt(size.length),
                        fmt(size.width)
                    ),
                    &p.facts,
                ));
            }
        }
        let first = sheets.len();
        for bin in &packing.bins {
            let index = sheets.len() as u32 + 1;
            sheets.push(crate::saw::sheet(
                bin,
                packing.transposed,
                index,
                &material,
                thickness,
                stock,
                &|piece| {
                    let c = &copies[piece];
                    let p = &parts[c.part];
                    (p.id.clone(), p.label.clone(), c.copy)
                },
                &|k| offs[k].1.clone(),
            ));
        }
        let group = &sheets[first..];
        let parts_area: f64 = group.iter().map(|s| s.parts_area).sum();
        let sheet_area: f64 = group.iter().map(|s| s.length * s.width).sum();
        let used: Vec<SheetPart> = members.iter().map(|&i| parts[i].clone()).collect();
        totals.push(MaterialTotal {
            material: material.clone(),
            thickness,
            sheet_size: [size.length, size.width],
            sheets: group
                .iter()
                .filter(|s| s.source == SheetSource::Stock)
                .count() as u32,
            offcuts_used: group
                .iter()
                .filter(|s| s.source != SheetSource::Stock)
                .count() as u32,
            lower_bound: area_lower_bound(&used, size, stock),
            parts_area,
            sheet_area,
            waste_area: sheet_area - parts_area,
            waste_percent: percent(sheet_area - parts_area, sheet_area),
        });
    }
    let waste_area: f64 = sheets.iter().map(|s| s.waste_area).sum();
    let all: f64 = sheets.iter().map(|s| s.length * s.width).sum();
    let offcuts = sheets
        .iter()
        .flat_map(|s| {
            s.offcuts.iter().map(|r| ReusableOffcut {
                sheet: s.index,
                material: s.material.clone(),
                thickness: s.thickness,
                rect: *r,
            })
        })
        .collect();
    let cut_count = sheets.iter().map(|s| s.cuts.len() as u32).sum();
    Plan {
        sheets,
        totals,
        findings,
        waste_area,
        waste_percent: percent(waste_area, all),
        offcuts,
        cut_count,
    }
}

fn percent(a: f64, b: f64) -> f64 {
    if b > 0.0 { a / b * 100.0 } else { 0.0 }
}

/// A length as text: no decimals when it is whole, else at most one.
pub(crate) fn fmt(v: f64) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}
