//! The hole check and the collision check of the angles of a frame.

use crate::geometry::{
    V3, angle_length, distance_to_segment, dot, flange_box, hole_axis, hole_local, penetration,
    to_local, to_model,
};
use crate::marks::Angle;
use crate::plan::piece_holes;
use crate::profile::{HoleKind, Profile};
use cgeocad_plugin_api::{Finding, Level};
use serde::{Deserialize, Serialize};

/// The diameter of a frame bolt in mm that the check uses when the settings give none: an M8 thread.
pub const BOLT: f64 = 7.8;

/// Two flanges touch when their planes are this near, in mm.
const CONTACT: f64 = 0.2;

/// Two boxes pass through each other when they overlap more than this, in mm.
const OVERLAP: f64 = 0.05;

/// What the check found at one bolt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BoltState {
    /// The bolt goes through both holes.
    Pass,
    /// The bolt goes through an across slot of the other angle.
    Across,
    /// The holes overlap, but the bolt does not pass through both.
    Tight,
    /// There is no hole in the other angle.
    NoHole,
}

/// One frame bolt: an end round hole of one angle on a flange of another angle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bolt {
    /// The fact of the angle with the end round hole.
    pub angle: u32,
    /// The fact of the other angle.
    pub other: u32,
    /// The centre of the end round hole in the model.
    pub at: V3,
    /// The number of the hole of the other angle, from its cut.
    pub hole: u32,
    /// The kind of that hole.
    pub kind: HoleKind,
    /// The result.
    pub state: BoltState,
}

/// One end round hole: the angle, the flange and the hole number.
type HoleId = (u32, usize, u32);

/// Finds the frame bolts and checks them. Each end round hole of an angle that lies on a flange of another
/// angle is a bolt. A bolt of `bolt` mm must go through both holes, and not through an across slot.
pub fn bolts(profile: &Profile, angles: &[Angle], bolt: f64) -> Vec<Bolt> {
    let mut seen: Vec<(HoleId, HoleId)> = Vec::new();
    let mut out = Vec::new();
    let t = profile.thickness;
    for a in angles {
        let last = piece_holes(a.units) - 1;
        for fa in 0..2 {
            let axis_a = hole_axis(a, fa);
            for ka in [1, last] {
                let p = to_model(&a.matrix, hole_local(profile, fa, ka));
                for b in angles {
                    if b.id == a.id {
                        continue;
                    }
                    for fb in 0..2 {
                        if dot(axis_a, hole_axis(b, fb)).abs() < 0.99 {
                            continue;
                        }
                        let q = to_local(&b.matrix, p);
                        let (x, y, normal) = if fb == 0 {
                            (q[0], q[1], q[2])
                        } else {
                            (q[0], q[2], q[1])
                        };
                        let lb = angle_length(profile, b.units);
                        let flat = (-t / 2.0 - CONTACT..=1.5 * t + CONTACT).contains(&normal);
                        if !flat || !(0.0..=lb).contains(&x) || !(0.0..=profile.flange).contains(&y)
                        {
                            continue;
                        }
                        let kb =
                            ((x / profile.step).round().max(0.0) as u32).min(piece_holes(b.units));
                        let pair = order((a.id, fa, ka), (b.id, fb, kb));
                        if seen.contains(&pair) {
                            continue;
                        }
                        seen.push(pair);
                        let kind = profile.kind_from_cut(kb);
                        let state = bolt_state(
                            profile,
                            kind,
                            x - kb as f64 * profile.step,
                            y - profile.hole_line,
                            bolt,
                        );
                        out.push(Bolt {
                            angle: a.id,
                            other: b.id,
                            at: p,
                            hole: kb,
                            kind,
                            state,
                        });
                    }
                }
            }
        }
    }
    out
}

fn order(a: HoleId, b: HoleId) -> (HoleId, HoleId) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Checks one bolt through a round hole that is at `(dx, dy)` from the centre of a hole of the kind `kind`.
fn bolt_state(profile: &Profile, kind: HoleKind, dx: f64, dy: f64, bolt: f64) -> BoltState {
    let ra = profile.round / 2.0;
    // The other hole: half the length of its middle line along x and y, and its radius.
    let (hx, hy, rb) = match kind {
        HoleKind::Round => (0.0, 0.0, profile.round / 2.0),
        HoleKind::Along => (
            (profile.along[0] - profile.along[1]).max(0.0) / 2.0,
            0.0,
            profile.along[1] / 2.0,
        ),
        HoleKind::Across => (
            0.0,
            (profile.across[1] - profile.across[0]).max(0.0) / 2.0,
            profile.across[0] / 2.0,
        ),
    };
    let d = distance_to_segment(dx, dy, hx, hy);
    if d >= ra + rb {
        return BoltState::NoHole;
    }
    if kind == HoleKind::Across {
        return BoltState::Across;
    }
    let r = bolt / 2.0;
    if d <= (ra - r) + (rb - r) + 1e-6 {
        BoltState::Pass
    } else {
        BoltState::Tight
    }
}

/// One pair of angles that pass through each other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collision {
    /// The first angle.
    pub a: u32,
    /// The second angle.
    pub b: u32,
    /// How deep they pass through each other, in mm.
    pub depth: f64,
}

/// Finds the pairs of angles whose flanges pass through each other. Touching flanges are correct.
pub fn collisions(profile: &Profile, angles: &[Angle]) -> Vec<Collision> {
    let boxes: Vec<_> = angles
        .iter()
        .map(|a| [flange_box(profile, a, 0), flange_box(profile, a, 1)])
        .collect();
    let mut out = Vec::new();
    for i in 0..angles.len() {
        for j in i + 1..angles.len() {
            let mut depth = 0.0f64;
            for ba in &boxes[i] {
                for bb in &boxes[j] {
                    depth = depth.max(penetration(ba, bb));
                }
            }
            if depth > OVERLAP {
                out.push(Collision {
                    a: angles[i].id,
                    b: angles[j].id,
                    depth,
                });
            }
        }
    }
    out
}

/// The findings of the bolts and the collisions.
pub fn findings(
    profile: &Profile,
    bolts: &[Bolt],
    collisions: &[Collision],
    bolt: f64,
) -> Vec<Finding> {
    let mut out = Vec::new();
    for b in bolts {
        let (code, text) = match b.state {
            BoltState::Pass => continue,
            BoltState::Across => (
                "bolt-across",
                format!(
                    "A frame bolt goes through an across slot (hole {} of the other angle). Move the angle one hole.",
                    b.hole
                ),
            ),
            BoltState::Tight => (
                "bolt-tight",
                format!(
                    "A bolt of {bolt} mm does not go through both holes. Check the place of the angles."
                ),
            ),
            BoltState::NoHole => (
                "bolt-no-hole",
                "An end hole of an angle is on the other angle, but not on a hole.".to_string(),
            ),
        };
        out.push(Finding {
            level: Level::Warning,
            code: code.into(),
            text,
            facts: vec![b.angle, b.other],
        });
    }
    for c in collisions {
        out.push(Finding {
            level: Level::Warning,
            code: "angles-overlap".into(),
            text: format!("Two angles pass through each other by {:.1} mm.", c.depth),
            facts: vec![c.a, c.b],
        });
    }
    if !bolts.is_empty() {
        out.push(Finding {
            level: Level::Note,
            code: "corner-share".into(),
            text: format!(
                "The three bolts of a corner share an offset of {} mm. If the bolt between two rails does not \
                 pass, leave it out or open its hole.",
                profile.share
            ),
            facts: Vec::new(),
        });
    }
    out
}
