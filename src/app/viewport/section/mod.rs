//! The section cut of the 3D view: at most three planes, one across each
//! axis. Each plane removes one side of the view. The Section menu above
//! the view bar at the bottom right of the 3D view sets the cuts. All tabs
//! show it.
//!
//! The Model and the Render tabs cut the model. This cut is in model space,
//! before the explode offset, so each part keeps the same cut when it moves.
//! The Optimize tab cuts the plate, in the coordinates of the bed. The two
//! spaces share the cuts and the sides to keep. Each space has its own
//! positions.
//!
//! The 3D view, the layers of the Optimize tab, the photo and the MCP
//! images show the cut. The photo and the MCP images show the cut of the
//! model. The grid, fit and all exports ignore it.

use crate::app::App;
use crate::app::tabs::TabView;
use crate::mesh::Bounds;
use crate::pathtrace;
use crate::render;
use crate::ui;
use eframe::egui::{self, Color32, RichText, Vec2};

mod menu;

use glam::{Vec3, Vec4};
use serde_json::{Map, Value as Json, json};
use std::sync::Arc;

/// The names of the axes in the bar.
pub(crate) const LABELS: [&str; 3] = ["X", "Y", "Z"];
/// The names of the axes in the MCP tools.
pub(crate) const NAMES: [&str; 3] = ["x", "y", "z"];
/// The colors of the axis names in the bar. X and Y have the colors of the
/// axis lines of the grid.
pub(crate) const AXIS_COLORS: [Color32; 3] = [
    Color32::from_rgb(0xe0, 0x55, 0x55),
    Color32::from_rgb(0x5c, 0xcc, 0x6a),
    Color32::from_rgb(0x5a, 0x9c, 0xff),
];

/// The coordinates of the cut positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Space {
    /// The model, before the explode offset: the Model and the Render tabs.
    Model,
    /// The bed: the plate of the Optimize tab.
    Plate,
}

impl Space {
    /// The space of the cut in a tab with the view `view`.
    pub fn of(view: TabView) -> Space {
        if view == TabView::Plate {
            Space::Plate
        } else {
            Space::Model
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Space::Model => 0,
            Space::Plate => 1,
        }
    }
}

/// One cut, across one axis. Its positions are in `Section`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Cut {
    pub on: bool,
    /// Keep the side below the position (−). `false` keeps the side above
    /// the position (+).
    pub keep_below: bool,
}

/// The cuts on X, Y and Z. A point stays when all active cuts keep it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Section {
    pub cuts: [Cut; 3],
    /// The position of each cut in mm, in each space. `None` is the center
    /// of the bounds of that space.
    pub(crate) at: [[Option<f32>; 3]; 2],
    /// The bounds of each space: all parts of the model without offset, and
    /// the parts on the plate.
    pub(crate) bounds: [Option<Bounds>; 2],
    /// The axis of the position that the user changes. The view then shows
    /// where the plane is.
    pub(crate) shown: Option<usize>,
    /// The Section menu above the view bar is open.
    pub open: bool,
}

/// The plane of a cut across axis `k` at `at` mm. A point p stays when
/// `plane.truncate().dot(p) + plane.w >= 0.0`.
pub(crate) fn plane(k: usize, at: f32, keep_below: bool) -> Vec4 {
    let mut n = Vec3::ZERO;
    n[k] = 1.0;
    if keep_below {
        (-n).extend(at)
    } else {
        n.extend(-at)
    }
}

/// The slider of axis `k` for these bounds: (min, max, step) in mm. The
/// range is the bounds with a small margin, on multiples of the step.
pub(crate) fn range(b: &Bounds, k: usize) -> (f32, f32, f64) {
    let size = b.size().max_element();
    let size = if size.is_finite() && size > 0.0 {
        size as f64
    } else {
        100.0
    };
    let step = 10f64.powi(size.log10().floor() as i32 - 2);
    let margin = (0.02 * size).max(step);
    let lo = ((b.min[k] as f64 - margin) / step).floor() * step;
    let hi = ((b.max[k] as f64 + margin) / step).ceil() * step;
    (lo as f32, hi as f32, step)
}

/// The rectangle where plane `k` at `at` cuts the box, with a margin.
pub(crate) fn outline(k: usize, at: f32, b: &Bounds, offset: Vec3) -> [Vec3; 4] {
    let (u, v) = ((k + 1) % 3, (k + 2) % 3);
    let m = b.size().max_element() * 0.03;
    let corner = |su: f32, sv: f32| {
        let mut p = Vec3::ZERO;
        p[k] = at;
        p[u] = su;
        p[v] = sv;
        p + offset
    };
    let (u0, u1) = (b.min[u] - m, b.max[u] + m);
    let (v0, v1) = (b.min[v] - m, b.max[v] + m);
    [
        corner(u0, v0),
        corner(u1, v0),
        corner(u1, v1),
        corner(u0, v1),
    ]
}

impl Section {
    /// Sets the bounds of a space: the parts of a new assembly, or the parts
    /// on the plate. The cuts and their positions stay.
    pub fn set_bounds(&mut self, space: Space, b: Option<Bounds>) {
        self.bounds[space.index()] = b;
    }

    /// The bounds of a space.
    pub fn bounds(&self, space: Space) -> Option<Bounds> {
        self.bounds[space.index()]
    }

    /// Another model: the positions go back to the center.
    pub fn new_model(&mut self) {
        self.at = Default::default();
    }

    /// All cuts off, at the center, keeping the + side.
    pub fn reset(&mut self) {
        self.cuts = [Cut::default(); 3];
        self.at = Default::default();
    }

    /// A cut is on.
    pub fn any(&self) -> bool {
        self.cuts.iter().any(|c| c.on)
    }

    /// A cut is on, keeps the − side or has a position: Reset has something
    /// to do.
    pub(crate) fn changed(&self) -> bool {
        self.cuts.iter().any(|c| *c != Cut::default())
            || self.at.iter().flatten().any(Option::is_some)
    }

    /// The position of the cut on axis `k` in mm, in `space`. `None`
    /// without a position and without bounds.
    pub fn position(&self, space: Space, k: usize) -> Option<f32> {
        let s = space.index();
        (self.at[s][k]).or_else(|| self.bounds[s].map(|b| b.center()[k]))
    }

    /// Sets the position of the cut on axis `k` in `space` (`None`: the
    /// center). A position out of the slider range goes to the end of the
    /// range.
    pub fn set_position(&mut self, space: Space, k: usize, at: Option<f32>) {
        let s = space.index();
        self.at[s][k] = match (at, self.bounds[s]) {
            (Some(a), Some(b)) => {
                let (lo, hi, _) = range(&b, k);
                Some(a.clamp(lo, hi))
            }
            (a, _) => a,
        };
    }

    /// Turns on the cut on axis `k` at `at` mm in `space` (`None`: the
    /// center).
    pub fn set(&mut self, space: Space, k: usize, at: Option<f32>, keep_below: bool) {
        self.set_position(space, k, at);
        self.cuts[k] = Cut {
            on: true,
            keep_below,
        };
    }

    /// The planes of the active cuts, in `space`.
    pub fn planes(&self, space: Space) -> Vec<Vec4> {
        (0..3)
            .filter(|&k| self.cuts[k].on)
            .filter_map(|k| Some(plane(k, self.position(space, k)?, self.cuts[k].keep_below)))
            .collect()
    }

    /// The state for `get_state`, in the form that `set_view` takes. The
    /// positions are in `space`.
    pub fn to_json(&self, space: Space) -> Json {
        let mut out = Map::new();
        for (k, name) in NAMES.iter().enumerate() {
            let c = &self.cuts[k];
            let v = if c.on {
                json!({
                    "at": self.position(space, k),
                    "keep": if c.keep_below { "-" } else { "+" },
                })
            } else {
                Json::Null
            };
            out.insert(name.to_string(), v);
        }
        Json::Object(out)
    }

    /// Sets all cuts from the `section` object of `set_view`. A missing or
    /// null axis turns its cut off. `at` is in mm in `space` (default: the
    /// center), `keep` is "+" or "-" (default "+"). Nothing changes on an
    /// error.
    pub fn set_json(&mut self, space: Space, v: &Json) -> Result<(), String> {
        let Some(obj) = v.as_object() else {
            return Err(format!(
                "section must be an object such as {{\"x\": {{\"at\": 10, \"keep\": \"+\"}}}}, got {v}"
            ));
        };
        let mut cuts: [Option<(Option<f32>, bool)>; 3] = [None; 3];
        for (name, cut) in obj {
            let k = (NAMES.iter())
                .position(|n| n.eq_ignore_ascii_case(name))
                .ok_or_else(|| format!("Unknown section axis {name}. Use x, y or z."))?;
            if cut.is_null() {
                continue;
            }
            let Some(cut) = cut.as_object() else {
                return Err(format!(
                    "section.{name} must be an object with at and keep, or null, got {cut}"
                ));
            };
            let at = match cut.get("at") {
                None | Some(Json::Null) => None,
                Some(a) => match a.as_f64() {
                    Some(mm) if mm.is_finite() => Some(mm as f32),
                    _ => return Err(format!("section.{name}.at must be a number in mm, got {a}")),
                },
            };
            let keep_below = match cut.get("keep") {
                None | Some(Json::Null) => false,
                Some(s) => match s.as_str() {
                    Some("+") => false,
                    Some("-" | "\u{2212}") => true,
                    _ => {
                        return Err(format!(
                            "section.{name}.keep must be \"+\" or \"-\", got {s}"
                        ));
                    }
                },
            };
            cuts[k] = Some((at, keep_below));
        }
        for (k, c) in cuts.into_iter().enumerate() {
            match c {
                Some((at, keep_below)) => self.set(space, k, at, keep_below),
                None => self.cuts[k].on = false,
            }
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/app/section.rs"]
mod tests;
