//! Profile data: the sizes and the hole pattern of one slotted angle.

use serde::{Deserialize, Serialize};

/// The kind of a hole of the angle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HoleKind {
    /// A round hole.
    Round,
    /// A slot along the angle.
    Along,
    /// A slot across the angle.
    Across,
}

/// The raw stock of a profile.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RawStock {
    /// The length of one raw beam in mm.
    pub length: f64,
    /// The hole kind at the ends of a raw beam.
    pub ends_on: HoleKind,
    /// The width of the saw cut in mm.
    pub kerf: f64,
}

/// One slotted angle profile. All sizes are in mm.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// The name of the profile, for example `angle-36`.
    pub name: String,
    /// The width of one flange.
    pub flange: f64,
    /// The thickness of the steel.
    pub thickness: f64,
    /// The distance of the hole line from the outside corner, on both flanges.
    pub hole_line: f64,
    /// The distance from one hole to the next.
    pub step: f64,
    /// The length of one unit: 4 steps, with one round hole.
    pub unit: f64,
    /// The hole kinds of one unit, from the raw end.
    pub pattern: Vec<HoleKind>,
    /// The diameter of a round hole.
    pub round: f64,
    /// The size of a slot along the angle: length along the angle, width.
    pub along: [f64; 2],
    /// The size of a slot across the angle: length along the angle, length across.
    pub across: [f64; 2],
    /// The offset that the three bolts of a corner share, in x, y and z.
    pub share: f64,
    /// The raw stock.
    pub raw: RawStock,
    /// The keys of the values that the user measured on real stock.
    pub measured: Vec<String>,
}

/// The keys of the values of a profile that can be measured.
pub const MEASURABLE: [&str; 12] = [
    "flange",
    "thickness",
    "hole_line",
    "step",
    "unit",
    "pattern",
    "round",
    "along",
    "across",
    "share",
    "raw.length",
    "raw.ends_on",
];

impl Default for Profile {
    /// The profile `angle-36`, from the profile drawing of the owner.
    fn default() -> Self {
        Profile {
            name: "angle-36".into(),
            flange: 36.0,
            thickness: 1.5,
            hole_line: 22.0,
            step: 19.05,
            unit: 76.2,
            pattern: vec![
                HoleKind::Across,
                HoleKind::Along,
                HoleKind::Round,
                HoleKind::Along,
            ],
            round: 9.0,
            along: [14.0, 9.0],
            across: [8.0, 12.0],
            share: 0.75,
            raw: RawStock {
                length: 2438.4,
                ends_on: HoleKind::Across,
                kerf: 1.0,
            },
            measured: Vec::new(),
        }
    }
}

impl Profile {
    fn round_index(&self) -> usize {
        self.pattern
            .iter()
            .position(|&k| k == HoleKind::Round)
            .unwrap_or(0)
    }

    /// The kind of hole `k` of a cut piece, counted from its cut. Hole 1 is the first round hole.
    pub fn kind_from_cut(&self, k: u32) -> HoleKind {
        let n = self.pattern.len().max(1);
        let i = (self.round_index() + n - 1 + k as usize) % n;
        self.pattern.get(i).copied().unwrap_or(HoleKind::Round)
    }

    /// The distance from the raw end to the centre of the first round hole.
    pub fn first_round_hole(&self) -> f64 {
        let n = self.pattern.len().max(1);
        let start = self
            .pattern
            .iter()
            .position(|&k| k == self.raw.ends_on)
            .unwrap_or(0);
        ((self.round_index() + n - start) % n) as f64 * self.step
    }

    /// The length of a piece of `units` units, cut to cut.
    pub fn piece_length(&self, units: u32) -> f64 {
        crate::plan::piece_holes(units) as f64 * self.step
    }

    /// The keys of [`MEASURABLE`] that are not in `measured`.
    pub fn not_measured(&self) -> Vec<&'static str> {
        MEASURABLE
            .iter()
            .copied()
            .filter(|k| !self.measured.iter().any(|m| m == k))
            .collect()
    }
}
