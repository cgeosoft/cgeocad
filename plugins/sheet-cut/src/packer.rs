//! Strip packing in a normal frame: the strips go along the x axis of the
//! frame. A transposed run swaps x and y of the sheet, so that the same code
//! makes strips along the y axis of the sheet.

use crate::input::StockGrain;

pub(crate) const EPS: f64 = 1e-7;

/// One copy of a part.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Piece {
    pub len: f64,
    pub wid: f64,
    pub fixed: bool,
}

/// Where a sheet comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Stock,
    /// Index into the offcut pool.
    Offcut(usize),
}

/// A sheet in the real frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BinSpec {
    pub length: f64,
    pub width: f64,
    pub grain: StockGrain,
    pub trim: f64,
    pub source: Source,
}

#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub piece: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// The length of the part goes along the y axis of the real sheet.
    pub rotated: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Col {
    pub x: f64,
    pub w: f64,
    pub items: Vec<Item>,
    next_y: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Strip {
    pub y: f64,
    pub h: f64,
    pub cols: Vec<Col>,
    pub next_x: f64,
}

/// A sheet in the normal frame.
#[derive(Clone, Debug)]
pub(crate) struct Bin {
    pub spec: BinSpec,
    pub lx: f64,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    grain: StockGrain,
    pub strips: Vec<Strip>,
    pub next_y: f64,
    pub area: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Variant {
    pub transposed: bool,
    pub tall: bool,
    pub best_fit: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Packing {
    pub bins: Vec<Bin>,
    pub transposed: bool,
    pub unplaced: Vec<usize>,
}

fn swap_grain(g: StockGrain) -> StockGrain {
    match g {
        StockGrain::Length => StockGrain::Width,
        StockGrain::Width => StockGrain::Length,
        StockGrain::None => StockGrain::None,
    }
}

impl Bin {
    fn new(spec: BinSpec, transposed: bool) -> Bin {
        let (lx, ly, grain) = if transposed {
            (spec.width, spec.length, swap_grain(spec.grain))
        } else {
            (spec.length, spec.width, spec.grain)
        };
        let t = spec.trim;
        Bin {
            spec,
            lx,

            x0: t,
            y0: t,
            x1: lx - t,
            y1: ly - t,
            grain,
            strips: Vec::new(),
            next_y: t,
            area: 0.0,
        }
    }
}

/// The allowed orientations of a piece on a sheet: (w, h, rotated in the
/// real frame).
pub(crate) fn orientations(
    p: &Piece,
    grain: StockGrain,
    transposed: bool,
) -> Vec<(f64, f64, bool)> {
    let along = (p.len, p.wid, transposed);
    let across = (p.wid, p.len, !transposed);
    if !p.fixed || grain == StockGrain::None {
        if (p.len - p.wid).abs() < EPS {
            vec![along]
        } else {
            vec![along, across]
        }
    } else if grain == StockGrain::Length {
        vec![along]
    } else {
        vec![across]
    }
}

/// True when the piece fits on an empty sheet.
pub(crate) fn fits(p: &Piece, spec: &BinSpec) -> bool {
    let b = Bin::new(*spec, false);
    orientations(p, b.grain, false)
        .iter()
        .any(|&(w, h, _)| w <= b.x1 - b.x0 + EPS && h <= b.y1 - b.y0 + EPS)
}

enum Spot {
    Stack {
        bin: usize,
        strip: usize,
        col: usize,
    },
    Append {
        bin: usize,
        strip: usize,
    },
    NewStrip {
        bin: usize,
    },
}

struct Candidate {
    spot: Spot,
    w: f64,
    h: f64,
    rotated: bool,
    score: f64,
}

fn better(c: &Candidate, best: &Option<Candidate>) -> bool {
    best.as_ref().is_none_or(|b| c.score < b.score - EPS)
}

/// Finds a place in the open bins. First fit takes the first candidate.
/// Best fit takes the candidate with the least waste.
fn find(bins: &[Bin], p: &Piece, v: &Variant) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    for (bi, bin) in bins.iter().enumerate() {
        let ors = orientations(p, bin.grain, v.transposed);
        for (si, s) in bin.strips.iter().enumerate() {
            let top = s.y + s.h;
            for (ci, c) in s.cols.iter().enumerate() {
                for &(w, h, r) in &ors {
                    if w <= c.w + EPS && c.next_y + h <= top + EPS {
                        let cand = Candidate {
                            spot: Spot::Stack {
                                bin: bi,
                                strip: si,
                                col: ci,
                            },
                            w,
                            h,
                            rotated: r,
                            score: (c.w - w) * h + (top - c.next_y - h) * c.w * 0.25,
                        };
                        if !v.best_fit {
                            return Some(cand);
                        }
                        if better(&cand, &best) {
                            best = Some(cand);
                        }
                    }
                }
            }
            for &(w, h, r) in &ors {
                if s.next_x + w <= bin.x1 + EPS && h <= s.h + EPS {
                    let cand = Candidate {
                        spot: Spot::Append { bin: bi, strip: si },
                        w,
                        h,
                        rotated: r,
                        score: (s.h - h) * w,
                    };
                    if !v.best_fit {
                        return Some(cand);
                    }
                    if better(&cand, &best) {
                        best = Some(cand);
                    }
                }
            }
        }
    }
    if best.is_some() {
        return best;
    }
    // A new strip in an open bin.
    let mut best: Option<Candidate> = None;
    for (bi, bin) in bins.iter().enumerate() {
        if let Some((w, h, r)) = new_strip_orientation(bin, p, v) {
            let cand = Candidate {
                spot: Spot::NewStrip { bin: bi },
                w,
                h,
                rotated: r,
                score: bin.y1 - (bin.next_y + h),
            };
            if !v.best_fit {
                return Some(cand);
            }
            if better(&cand, &best) {
                best = Some(cand);
            }
        }
    }
    best
}

fn new_strip_orientation(bin: &Bin, p: &Piece, v: &Variant) -> Option<(f64, f64, bool)> {
    let ors = orientations(p, bin.grain, v.transposed);
    let mut fit: Vec<(f64, f64, bool)> = ors
        .into_iter()
        .filter(|&(w, h, _)| w <= bin.x1 - bin.x0 + EPS && bin.next_y + h <= bin.y1 + EPS)
        .collect();
    fit.sort_by(|a, b| a.1.total_cmp(&b.1));
    if v.tall {
        fit.last().copied()
    } else {
        fit.first().copied()
    }
}

fn put(bins: &mut [Bin], c: &Candidate, piece: usize, p: &Piece, kerf: f64) {
    let area = p.len * p.wid;
    match c.spot {
        Spot::Stack { bin, strip, col } => {
            let b = &mut bins[bin];
            let col = &mut b.strips[strip].cols[col];
            col.items.push(Item {
                piece,
                x: col.x,
                y: col.next_y,
                w: c.w,
                h: c.h,
                rotated: c.rotated,
            });
            col.next_y += c.h + kerf;
            b.area += area;
        }
        Spot::Append { bin, strip } => {
            let b = &mut bins[bin];
            let s = &mut b.strips[strip];
            let x = s.next_x;
            s.cols.push(Col {
                x,
                w: c.w,
                items: vec![Item {
                    piece,
                    x,
                    y: s.y,
                    w: c.w,
                    h: c.h,
                    rotated: c.rotated,
                }],
                next_y: s.y + c.h + kerf,
            });
            s.next_x = x + c.w + kerf;
            b.area += area;
        }
        Spot::NewStrip { bin } => {
            let b = &mut bins[bin];
            let y = b.next_y;
            let x = b.x0;
            b.strips.push(Strip {
                y,
                h: c.h,
                cols: vec![Col {
                    x,
                    w: c.w,
                    items: vec![Item {
                        piece,
                        x,
                        y,
                        w: c.w,
                        h: c.h,
                        rotated: c.rotated,
                    }],
                    next_y: y + c.h + kerf,
                }],
                next_x: x + c.w + kerf,
            });
            b.next_y = y + c.h + kerf;
            b.area += area;
        }
    }
}

/// Packs the pieces in the order of `order`. Offcuts come first: a new bin
/// is the smallest free offcut that takes the piece, else a stock sheet.
pub(crate) fn pack(
    pieces: &[Piece],
    order: &[usize],
    stock: &BinSpec,
    offcuts: &[BinSpec],
    kerf: f64,
    v: &Variant,
) -> Packing {
    let mut bins: Vec<Bin> = Vec::new();
    let mut used = vec![false; offcuts.len()];
    let mut unplaced = Vec::new();
    for &i in order {
        let p = &pieces[i];
        if let Some(c) = find(&bins, p, v) {
            put(&mut bins, &c, i, p, kerf);
            continue;
        }
        let pick = (0..offcuts.len())
            .filter(|&k| !used[k] && fits(p, &offcuts[k]))
            .min_by(|&a, &b| {
                let aa = offcuts[a].length * offcuts[a].width;
                let bb = offcuts[b].length * offcuts[b].width;
                aa.total_cmp(&bb)
            });
        let spec = match pick {
            Some(k) => {
                used[k] = true;
                offcuts[k]
            }
            None if fits(p, stock) => *stock,
            None => {
                unplaced.push(i);
                continue;
            }
        };
        let mut bin = Bin::new(spec, v.transposed);
        match new_strip_orientation(&bin, p, v) {
            Some((w, h, r)) => {
                let c = Candidate {
                    spot: Spot::NewStrip { bin: 0 },
                    w,
                    h,
                    rotated: r,
                    score: 0.0,
                };
                put(std::slice::from_mut(&mut bin), &c, i, p, kerf);
                bins.push(bin);
            }
            None => unplaced.push(i),
        }
    }
    // Offcuts first in the list, as the user takes them first.
    bins.sort_by_key(|b| match b.spec.source {
        Source::Offcut(k) => k,
        Source::Stock => usize::MAX,
    });
    Packing {
        bins,
        transposed: v.transposed,
        unplaced,
    }
}

/// A small and fast random source (xorshift64*). It has no clock.
pub(crate) struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.max(1))
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}
