//! Auto split (feature 9 of `docs/optimize-tab.md`): cut a part that does not
//! fit the print area into pieces, with joints.
//!
//! Version 1 cuts with parallel planes across one axis of the model frame.
//! `propose` finds the axis, the number of pieces and the cut positions.
//! `apply` makes the pieces with OpenSCAD, one run for each piece.
//!
//! The joint frame of a cut ("local" below) has its origin on the cut plane:
//!
//! - x is along the cut line: the larger of the two other sides of the
//!   bounding box,
//! - y is across the cut: the cut axis,
//! - z goes through the thinnest side.
//!
//! A dovetail profile is in the local x-y plane and goes through z, as in
//! `book-cover`. At each cut, the lower piece (local y < 0) gets the tabs and
//! the upper piece gets the sockets.

use super::{Area, bounds_or_zero, loop_area, scad, section, transformed};
use crate::mesh::{Bounds, Mesh};
use crate::openscad::Config;
use anyhow::{Result, bail};
use glam::{Mat4, Vec2, Vec3, Vec4};
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

mod joints;
mod search;
use joints::*;
use search::*;

/// Grid step of the cut positions and of the section samples, in mm.
const STEP: f32 = 0.5;
/// `propose` looks for each cut within this part of the piece length from
/// the position that gives equal lengths.
const WINDOW: f32 = 0.2;
/// The "near a change" cost looks this far (mm) on each side of a cut, or
/// as far as the joint goes into a piece.
const NEAR: f32 = 2.0;
/// A section region with less area (mm²) is a small feature.
const SMALL_AREA: f32 = 25.0;
/// A section region with a mean width (2 x area / perimeter) less than this
/// (mm) is a thin wall.
const THIN: f32 = 2.0;
/// Material that a joint keeps around a hole or a socket, in mm.
const WALL: f32 = 1.0;
/// Radius of the wide corners of a dovetail tab (book-cover: 0.5 mm).
const TAB_ROUND: f32 = 0.5;
/// A tab goes this far into its own piece, so that it joins the piece
/// (book-cover: 1 mm).
const TAB_ROOT: f32 = 1.0;
/// Chamfer at the two ends of a printed pin, in mm.
const PIN_CHAMFER: f32 = 0.3;
/// Tolerance of the size tests, in mm.
const FIT_TOL: f32 = 1e-3;
/// `propose` tries this many piece counts past the smallest count.
const MORE_PIECES: usize = 4;
/// The OpenSCAD resolution for the joint shapes.
const HEADER: &str = "$fa = 6;\n$fs = 0.25;\n";

/// The joint between two pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joint {
    /// Two flat faces. Glue them.
    Flat,
    /// Holes in the two faces and printed pins.
    Pins,
    /// Dovetail tabs across the cut, in the plane of the part, as in
    /// `book-cover`.
    Dovetail,
}

impl Joint {
    pub const ALL: [Joint; 3] = [Joint::Flat, Joint::Pins, Joint::Dovetail];

    pub fn name(self) -> &'static str {
        match self {
            Joint::Flat => "flat",
            Joint::Pins => "pins",
            Joint::Dovetail => "dovetail",
        }
    }

    pub fn from_name(s: &str) -> Option<Joint> {
        Joint::ALL.into_iter().find(|j| j.name() == s)
    }

    /// The length that the joint adds to the lower piece of a cut, past the
    /// cut: the dovetail tabs.
    fn room(self, v: &JointValues) -> f32 {
        match self {
            Joint::Dovetail => v.tab_depth,
            Joint::Flat | Joint::Pins => 0.0,
        }
    }

    /// How far the joint goes into a piece from the cut.
    fn reach(self, v: &JointValues) -> f32 {
        match self {
            Joint::Flat => 0.0,
            Joint::Pins => v.hole_depth() + WALL,
            Joint::Dovetail => v.tab_depth + v.clearance + WALL,
        }
    }
}

/// The sizes of the joints, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointValues {
    /// The total gap between the two sides of a joint. Each side gets one
    /// half. Pins: the holes are larger by this value, the pins are not
    /// smaller.
    pub clearance: f32,
    /// Diameter of a pin.
    pub pin_d: f32,
    /// Depth of a pin in each piece.
    pub pin_depth: f32,
    /// Section area for each pin, in mm². A region gets at least 2 pins
    /// when it has room for them, else 1.
    pub pin_area: f32,
    /// The maximum number of pins in one region of a section.
    pub pin_max: usize,
    /// A printed pin is this much shorter than 2 x `pin_depth`.
    pub pin_short: f32,
    /// Width of a dovetail tab at the cut line (book-cover: 8).
    pub tab_root: f32,
    /// Width at the end of a tab (book-cover: 12).
    pub tab_tip: f32,
    /// Length of a tab past the cut (book-cover: 5).
    pub tab_depth: f32,
    /// Distance between the tabs (book-cover: 30).
    pub tab_pitch: f32,
}

impl Default for JointValues {
    fn default() -> Self {
        JointValues {
            clearance: 0.2,
            pin_d: 4.0,
            pin_depth: 5.0,
            pin_area: 400.0,
            pin_max: 8,
            pin_short: 0.4,
            tab_root: 8.0,
            tab_tip: 12.0,
            tab_depth: 5.0,
            tab_pitch: 30.0,
        }
    }
}

impl JointValues {
    /// Diameter of a pin hole.
    pub fn hole_d(&self) -> f32 {
        self.pin_d + self.clearance
    }

    /// Depth of a pin hole in each piece.
    fn hole_depth(&self) -> f32 {
        self.pin_depth + self.clearance
    }

    /// Length of a printed pin.
    fn pin_len(&self) -> f32 {
        2.0 * self.pin_depth - self.pin_short
    }
}

/// A cut plane across axis `axis` (0, 1, 2 for x, y, z) at the coordinate
/// `at`, in the model frame of the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub axis: usize,
    pub at: f32,
}

/// How to cut one part. Version 1: all cuts go across the same axis.
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub cuts: Vec<Cut>,
    pub joint: Joint,
    pub values: JointValues,
}

impl Split {
    /// The number of pieces, without the pins.
    pub fn pieces(&self) -> usize {
        self.cuts.len() + 1
    }
}

/// One result of `apply`.
#[derive(Clone, Debug)]
pub struct Piece {
    /// "1/3", "2/3", "3/3", or "pin".
    pub label: String,
    /// A piece of the part is in the model frame. A pin stands on z = 0 at
    /// the origin.
    pub mesh: Mesh,
    /// True for a printed pin.
    pub pin: bool,
}

/// The joint shapes of one cut, in the joint frame of the cut.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    /// Dovetail: the centers of the tabs along the cut line (local x).
    pub tabs: Vec<f32>,
    /// Pins: the centers of the pins in the cut face (local x and z).
    pub pins: Vec<Vec2>,
}

/// True when the bounding box of `mesh` fits the print area. Any side of
/// the box can be the height.
pub fn fits(mesh: &Mesh, area: &Area) -> bool {
    mesh.bounds().is_none_or(|b| fits_size(b.size(), area))
}

/// True when a box of `size` fits `area` in one of the axis permutations.
/// When the sorted sides fit the sorted area sides, a permutation fits.
fn fits_size(size: Vec3, area: &Area) -> bool {
    let mut s = size.to_array();
    let mut a = [area.w, area.d, area.h];
    s.sort_by(f32::total_cmp);
    a.sort_by(f32::total_cmp);
    s.iter().zip(&a).all(|(s, a)| *s <= *a + FIT_TOL)
}

/// The proposal for a part that does not fit `area`, with the default joint
/// values. See `propose_with`.
pub fn propose(mesh: &Mesh, area: &Area, joint: Joint) -> Option<Split> {
    propose_with(mesh, area, joint, JointValues::default())
}

/// The proposal for a part that does not fit `area`: parallel cuts across
/// one axis. Returns `None` when the part fits, and when no set of parallel
/// cuts makes pieces that fit (for example a plate that is too large in two
/// directions).
///
/// The axis is the long side of the bounding box (then the other sides).
/// The number of pieces is the smallest number for which each piece, with
/// the room for the joint, fits. Each cut is within 20 percent of the piece
/// length from equal lengths, on a 0.5 mm grid. The cost prefers a section
/// with few regions and a large area, with no small regions, holes or thin
/// walls, away from a change of the section, near equal lengths.
pub fn propose_with(mesh: &Mesh, area: &Area, joint: Joint, values: JointValues) -> Option<Split> {
    let b = mesh.bounds()?;
    let size = b.size();
    if fits_size(size, area) {
        return None;
    }
    let mut axes = [0, 1, 2];
    axes.sort_by(|&i, &j| size[j].total_cmp(&size[i]));
    let room = joint.room(&values);
    let min_len = 2.0 * joint.reach(&values) + 2.0;
    for axis in axes {
        let mut s = Search::new(mesh, axis);
        s.near = ((NEAR.max(joint.reach(&values))) / STEP).ceil() as i64;
        let Some(first) = s.min_pieces(area, room) else {
            continue;
        };
        let first = first.max(2);
        for n in first..=first + MORE_PIECES {
            if let Some(ats) = s.best(n, area, room, min_len) {
                return Some(Split {
                    cuts: ats.into_iter().map(|at| Cut { axis, at }).collect(),
                    joint,
                    values,
                });
            }
        }
    }
    None
}

/// The bounding box sizes of the pieces of `split`, in model axes, with the
/// dovetail tabs. Without the clearance, so a little too large.
pub fn piece_sizes(mesh: &Mesh, split: &Split) -> Vec<Vec3> {
    let Some(first) = split.cuts.first() else {
        return mesh.bounds().map(|b| b.size()).into_iter().collect();
    };
    let s = Search::new(mesh, first.axis);
    let (lo, hi) = (s.fr.b.min.z, s.fr.b.max.z);
    let room = split.joint.room(&split.values);
    let mut ats: Vec<f32> = split.cuts.iter().map(|c| c.at).collect();
    ats.sort_by(f32::total_cmp);
    let mut ends = vec![lo];
    ends.extend(ats);
    ends.push(hi);
    let along = s.fr.along;
    let thin = 3 - first.axis - along;
    ends.windows(2)
        .enumerate()
        .map(|(i, w)| {
            let (a, b) = (w[0].max(lo), w[1].min(hi));
            let extra = if i + 2 < ends.len() { room } else { 0.0 };
            let c = s.prof.cross(a, b).unwrap_or(Vec2::ZERO);
            let mut size = Vec3::ZERO;
            size[first.axis] = (b - a).max(0.0) + extra;
            size[along] = c.x;
            size[thin] = c.y;
            size
        })
        .collect()
}

/// The joint frame of `cut` on `mesh`: the matrix from local coordinates to
/// the model frame.
pub fn cut_frame(mesh: &Mesh, cut: &Cut) -> Mat4 {
    let (m, _) = rotation(cut.axis, bounds_or_zero(mesh).size());
    m * Mat4::from_translation(Vec3::new(0.0, cut.at, 0.0))
}

/// The places of the joint shapes for each cut of `split`, in the same
/// order as `split.cuts`. A cut with no room for a pin or a tab gets none:
/// it is a flat joint.
pub fn places(mesh: &Mesh, split: &Split) -> Vec<Places> {
    let mut frames: [Option<Frame>; 3] = [None, None, None];
    split
        .cuts
        .iter()
        .map(|c| {
            if split.joint == Joint::Flat || c.axis > 2 {
                return Places::default();
            }
            let fr = frames[c.axis].get_or_insert_with(|| Frame::new(mesh, c.axis));
            match split.joint {
                Joint::Flat => Places::default(),
                Joint::Pins => Places {
                    pins: pin_places(fr, c.at, &split.values),
                    tabs: Vec::new(),
                },
                Joint::Dovetail => Places {
                    tabs: tab_places(fr, c.at, &split.values),
                    pins: Vec::new(),
                },
            }
        })
        .collect()
}

/// Cuts `mesh` (one closed part in the model frame) as `split` tells. Runs
/// OpenSCAD once for each piece and once for the pin shape. Returns the
/// pieces in the order of the cut axis, then one `Piece` for each pin.
pub fn apply(
    cfg: &Config,
    mesh: &Mesh,
    split: &Split,
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<Piece>> {
    let split = checked(split)?;
    let places = places(mesh, &split);
    let frames: Vec<Mat4> = split.cuts.iter().map(|c| cut_frame(mesh, c)).collect();
    let b = bounds_or_zero(mesh);
    let big =
        (2.0 * b.min.abs().max(b.max.abs()).max_element() + split.values.tab_depth + 20.0).ceil();
    let n = split.pieces();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        let m = scad::run(
            cfg,
            &[mesh],
            |imports| piece_scad(&imports[0], i, &split, &frames, &places, big),
            cancel,
        )?;
        out.push(Piece {
            label: format!("{}/{n}", i + 1),
            mesh: m,
            pin: false,
        });
    }
    let pins: usize = places.iter().map(|p| p.pins.len()).sum();
    if pins > 0 {
        let m = scad::run(cfg, &[], |_| pin_scad(&split.values), cancel)?;
        out.extend((0..pins).map(|_| Piece {
            label: "pin".into(),
            mesh: m.clone(),
            pin: true,
        }));
    }
    Ok(out)
}

/// `split` with the cuts in order. Fails when the cuts are not parallel.
fn checked(split: &Split) -> Result<Split> {
    let Some(first) = split.cuts.first() else {
        bail!("the split has no cuts");
    };
    if first.axis > 2 || split.cuts.iter().any(|c| c.axis != first.axis) {
        bail!("all cuts of a split must go across the same axis");
    }
    if split.cuts.iter().any(|c| !c.at.is_finite()) {
        bail!("a cut position is not a number");
    }
    let mut out = split.clone();
    out.cuts.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok(out)
}

// --- Frames and sections ---------------------------------------------------

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/optimize/split.rs"]
mod tests;
