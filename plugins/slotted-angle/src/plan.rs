//! The raw beam plan: how many raw beams to buy for a list of pieces, and where to cut each one.
//!
//! The cuts are at the holes. A piece of `n` units has a round hole near each end, `4n` holes apart. Each cut
//! goes through the middle of the hole after the end round hole. So a piece is `4n + 2` holes long, cut to cut.
//! Between the end round holes of two pieces on one beam there are 3 holes. The cuts go through the outer two,
//! the middle one goes with the offcut. The saw kerf comes off the offcut, so it does not change a count.
//!
//! All places in the packing are in holes from the first cut.

use crate::pack;
use crate::profile::Profile;
use serde::{Deserialize, Serialize};

pub use crate::pack::EXACT_LIMIT;

/// Holes between the end round holes of two pieces on one beam.
pub const BETWEEN: u32 = 3;

/// Small length for the compare of mm values.
const EPS: f64 = 1e-6;

/// The holes from cut to cut of a piece of `units` units.
pub fn piece_holes(units: u32) -> u32 {
    4 * units + 2
}

/// One raw beam as the user buys it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RawBeam {
    /// The length in mm.
    pub length: f64,
    /// The distance from the raw end to the centre of the first round hole that a piece can start at, in mm.
    pub first_hole: f64,
    /// The width of the saw cut in mm.
    pub kerf: f64,
}

impl RawBeam {
    /// The raw beam of a profile.
    pub fn of_profile(profile: &Profile) -> RawBeam {
        RawBeam {
            length: profile.raw.length,
            first_hole: profile.first_round_hole(),
            kerf: profile.raw.kerf,
        }
    }
}

/// The cut rule on one raw beam.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BeamSpec {
    /// The length of the raw beam in mm.
    pub length: f64,
    /// The width of the saw cut in mm.
    pub kerf: f64,
    /// The distance from one hole to the next in mm.
    pub step: f64,
    /// The place of the first cut, from the raw end, in mm.
    pub first_cut: f64,
    /// Holes from the end cut of one piece to the start cut of the next.
    pub gap: u32,
    /// Holes from the first cut to the end of the beam.
    pub avail: u32,
    /// `avail + gap`: the size of a beam in the packing.
    pub cap: u32,
}

impl BeamSpec {
    /// Makes the cut rule for a raw beam and a hole step.
    pub fn new(raw: &RawBeam, step: f64) -> BeamSpec {
        let unit = 4.0 * step;
        let mut first_cut = raw.first_hole - step;
        while first_cut < -EPS {
            first_cut += unit;
        }
        let gap = BETWEEN - 1;
        let avail = ((raw.length - first_cut) / step + EPS).floor().max(0.0) as u32;
        BeamSpec {
            length: raw.length,
            kerf: raw.kerf,
            step,
            first_cut,
            gap,
            avail,
            cap: avail + gap,
        }
    }

    /// Tells if a piece of `units` units fits on one raw beam.
    pub fn fits(&self, units: u32) -> bool {
        piece_holes(units) + self.gap <= self.cap
    }

    /// The places of the pieces on one beam, with the cuts, the lead, the offcuts and the rest at the end.
    pub fn layout(&self, pieces: &[u32]) -> Layout {
        let mut places = Vec::new();
        let mut cuts = Vec::new();
        let mut hole = 0u32;
        for (i, &n) in pieces.iter().enumerate() {
            if i > 0 {
                hole += self.gap;
            }
            let start = self.first_cut + hole as f64 * self.step;
            hole += piece_holes(n);
            let end = self.first_cut + hole as f64 * self.step;
            places.push(PiecePlace {
                units: n,
                start,
                end,
            });
            if start > EPS && cuts.last().is_none_or(|&c: &f64| (c - start).abs() > EPS) {
                cuts.push(start);
            }
            if end < self.length - EPS {
                cuts.push(end);
            }
        }
        let kerf = self.kerf;
        let lead = match places.first() {
            Some(p) if p.start > EPS => (p.start - kerf).max(0.0),
            Some(_) => 0.0,
            None => self.length,
        };
        let offcuts = places
            .windows(2)
            .map(|w| (w[1].start - w[0].end - 2.0 * kerf).max(0.0))
            .collect();
        let tail = match places.last() {
            Some(p) if p.end < self.length - EPS => (self.length - p.end - kerf).max(0.0),
            _ => 0.0,
        };
        Layout {
            pieces: places,
            cuts,
            lead,
            offcuts,
            tail,
        }
    }
}

/// The place of one piece on a raw beam, in mm from the raw end.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PiecePlace {
    /// The units of the piece.
    pub units: u32,
    /// The start cut.
    pub start: f64,
    /// The end cut.
    pub end: f64,
}

/// The pieces and cuts on one raw beam. All lengths are in mm.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    /// The pieces, in the order from the raw end.
    pub pieces: Vec<PiecePlace>,
    /// The places of the saw cuts from the raw end.
    pub cuts: Vec<f64>,
    /// The steel before the first piece, less the kerf.
    pub lead: f64,
    /// The steel between two pieces, less two kerfs.
    pub offcuts: Vec<f64>,
    /// The steel after the last piece, less the kerf.
    pub tail: f64,
}

/// Raw beams with the same pieces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BeamGroup {
    /// The units of the pieces, longest first.
    pub pieces: Vec<u32>,
    /// The number of beams in the group.
    pub count: usize,
    /// The cuts of one beam of the group.
    pub layout: Layout,
}

/// The totals of a plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    /// The raw beams to buy.
    pub beams: usize,
    /// The length of all raw beams in mm.
    pub steel: f64,
    /// The length of all pieces in mm.
    pub in_pieces: f64,
    /// `steel - in_pieces` in mm.
    pub waste: f64,
    /// `in_pieces / steel`, from 0 to 1.
    pub share: f64,
    /// The number of saw cuts.
    pub cuts: usize,
}

/// A raw beam plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// The cut rule.
    pub spec: BeamSpec,
    /// Each raw beam as the units of its pieces, longest first.
    pub beams: Vec<Vec<u32>>,
    /// The groups of equal beams, the largest group first.
    pub groups: Vec<BeamGroup>,
    /// The number of raw beams.
    pub count: usize,
    /// The lower limit of the number of raw beams.
    pub lower: usize,
    /// `true` when no plan with fewer beams exists.
    pub exact: bool,
    /// Pieces that are longer than one raw beam, as `(units, quantity)`. They are not in the plan.
    pub too_long: Vec<(u32, u32)>,
    /// The totals.
    pub totals: Totals,
}

/// Makes the plan for the demand `(units, quantity)` on the raw beam `raw` with the hole step `step`.
///
/// First fit with the longest pieces first. If that is more than the lower limit, the fullest beam first. If that
/// is still more, an exact search of up to [`EXACT_LIMIT`] states. Units of 0 and quantities of 0 are ignored.
pub fn plan_beams(demand: &[(u32, u32)], raw: &RawBeam, step: f64) -> Plan {
    let spec = BeamSpec::new(raw, step);
    let mut merged: Vec<(u32, u32)> = Vec::new();
    for &(n, q) in demand {
        if n == 0 || q == 0 {
            continue;
        }
        match merged.iter_mut().find(|(m, _)| *m == n) {
            Some(e) => e.1 += q,
            None => merged.push((n, q)),
        }
    }
    let too_long: Vec<(u32, u32)> = merged
        .iter()
        .copied()
        .filter(|&(n, _)| !spec.fits(n))
        .collect();
    let mut types: Vec<(u32, u32)> = merged.into_iter().filter(|&(n, _)| spec.fits(n)).collect();
    types.sort_by_key(|a| std::cmp::Reverse(a.0));
    let ns: Vec<u32> = types.iter().map(|t| t.0).collect();
    let size: Vec<u32> = ns.iter().map(|&n| piece_holes(n) + spec.gap).collect();
    let d: Vec<u32> = types.iter().map(|t| t.1).collect();
    let total: u64 = size
        .iter()
        .zip(&d)
        .map(|(&s, &q)| s as u64 * q as u64)
        .sum();
    let lower = if d.is_empty() {
        0
    } else {
        total.div_ceil(spec.cap.max(1) as u64) as usize
    };

    let mut beams = pack::first_fit(&size, &d, spec.cap);
    if beams.len() > lower {
        let s = pack::fullest(&size, &d, spec.cap);
        if s.len() < beams.len() {
            beams = s;
        }
    }
    let mut exact = beams.len() == lower;
    if !exact && let Some(x) = pack::exact(&size, &d, spec.cap) {
        beams = x;
        exact = true;
    }
    let beams: Vec<Vec<u32>> = beams
        .iter()
        .map(|v| {
            v.iter()
                .enumerate()
                .flat_map(|(t, &k)| std::iter::repeat_n(ns[t], k as usize))
                .collect()
        })
        .collect();

    let mut groups: Vec<BeamGroup> = Vec::new();
    for v in &beams {
        match groups.iter_mut().find(|g| &g.pieces == v) {
            Some(g) => g.count += 1,
            None => groups.push(BeamGroup {
                pieces: v.clone(),
                count: 1,
                layout: spec.layout(v),
            }),
        }
    }
    groups.sort_by_key(|a| std::cmp::Reverse(a.count));

    let steel = beams.len() as f64 * spec.length;
    let in_pieces: f64 = beams
        .iter()
        .flatten()
        .map(|&n| piece_holes(n) as f64 * spec.step)
        .sum();
    let cuts = groups.iter().map(|g| g.count * g.layout.cuts.len()).sum();
    let totals = Totals {
        beams: beams.len(),
        steel,
        in_pieces,
        waste: steel - in_pieces,
        share: if steel > 0.0 { in_pieces / steel } else { 0.0 },
        cuts,
    };
    Plan {
        count: beams.len(),
        spec,
        beams,
        groups,
        lower,
        exact,
        too_long,
        totals,
    }
}
