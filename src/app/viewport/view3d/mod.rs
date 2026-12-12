//! Options of the 3D view for the parts of the model: part colors and
//! explode. The style of each part comes from `View3d::styles` every frame.
//! The "Parts" and "Explode" cards are in the Model and Render tabs.

mod cards;

use crate::app::{App, tabs::TabView};
use crate::{
    assembly::{PALETTE, PartInfo},
    mesh::{Bounds, Mesh},
    pathtrace,
    render::PartStyle,
    ui,
};
use cgeocad_plugin_api::quantity;
use eframe::egui::{self, Vec2};
use glam::Vec3;
use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    sync::Arc,
};

/// The color of a part without a color of its own, when the part colors are off.
pub(crate) const ORANGE: [u8; 3] = [0xff, 0x93, 0x00];
/// Reference parts (the `%` parts of the model) are transparent gray, as in
/// the OpenSCAD preview.
pub(crate) const REFERENCE_COLOR: [f32; 3] = [0.72, 0.74, 0.78];
pub(crate) const REFERENCE_ALPHA: f32 = 0.3;
/// The lowest opacity of a part. At 0 the part is hidden, and a click
/// cannot select it again.
pub(crate) const MIN_OPACITY: f32 = 0.1;

/// Options of the 3D view. They apply to the parts of the current assembly.
#[derive(Default)]
pub(crate) struct View3d {
    /// Show each part in its own color.
    pub part_colors: bool,
    /// Colors that the user selected, by part name. A new render keeps the
    /// names ("Part 2", or a name from the part list), so the colors
    /// stay. Opening another model clears them.
    pub custom: HashMap<String, [u8; 3]>,
    /// The kinds of the parts: the rows of the parts list (`part_kinds.rs`).
    /// Empty for a model without a parts list.
    pub kinds: crate::app::part_kinds::Kinds,
    /// Colors that the user selected for a kind, by the key of its row.
    pub kind_colors: HashMap<String, [u8; 3]>,
    /// The opacity that the user selected, by part name, from `MIN_OPACITY`
    /// to below 1. A part that is not in the map is opaque. Only the 3D view
    /// of the Model tab uses it. Opening another model clears it.
    pub opacity: HashMap<String, f32>,
    /// The part colors window is open.
    pub colors_open: bool,
    /// The last moved mesh for the photo, with its key.
    photo_mesh: Option<(u64, Arc<Mesh>)>,
    /// Move the parts away from each other.
    pub explode: bool,
    /// The explode distance in mm that the user selected. `None` uses the
    /// default distance of the model. Opening another model clears it.
    pub explode_mm: Option<f32>,
    pub explode_axis: Axis,
    /// The selected part and the part in focus (see `select.rs`).
    pub sel: crate::app::select::Selection,
    /// The section cut (see `section.rs`).
    pub section: crate::app::section::Section,
}

/// The direction of the explode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Axis {
    /// Away from the center of the model.
    #[default]
    All,
    X,
    Y,
    Z,
}

impl Axis {
    pub const LIST: [Axis; 4] = [Axis::All, Axis::X, Axis::Y, Axis::Z];

    pub fn label(self) -> &'static str {
        ["All", "X", "Y", "Z"][self as usize]
    }

    /// The name in the MCP tools.
    pub fn name(self) -> &'static str {
        ["all", "x", "y", "z"][self as usize]
    }

    pub fn from_name(name: &str) -> Option<Axis> {
        (Axis::LIST.into_iter()).find(|a| a.name().eq_ignore_ascii_case(name))
    }

    /// The components of a movement that this direction keeps.
    pub(crate) fn mask(self) -> Vec3 {
        match self {
            Axis::All => Vec3::ONE,
            Axis::X => Vec3::X,
            Axis::Y => Vec3::Y,
            Axis::Z => Vec3::Z,
        }
    }
}

/// The range of the explode distance for one model, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Range {
    /// The end of the slider: about 2 times the largest size of the model.
    pub max: f32,
    /// The slider step: a power of ten.
    pub step: f64,
    /// About half the largest size of the model.
    pub default: f32,
}

impl Range {
    /// The range for a model with this largest size in mm.
    pub fn for_size(size: f32) -> Range {
        let size = if size.is_finite() {
            (size as f64).max(0.1)
        } else {
            100.0
        };
        let max = round_up(2.0 * size);
        let step = 10f64.powi(max.log10().floor() as i32 - 2);
        let coarse = 5.0 * step;
        let default = ((0.5 * size / coarse).round() * coarse).max(step);
        Range {
            max: max as f32,
            step,
            default: default as f32,
        }
    }
}

/// Rounds `x` up to a multiple of half its power of ten. For example,
/// 174 gives 200, 240 gives 250 and 36 gives 40.
pub(crate) fn round_up(x: f64) -> f64 {
    let half = 10f64.powi(x.log10().floor() as i32) * 0.5;
    (x / half - 1e-6).ceil() * half
}

/// The bounds of all parts without movement.
pub(crate) fn part_bounds(parts: &[PartInfo]) -> Option<Bounds> {
    let mut all = parts.iter().map(|p| p.bounds);
    let first = all.next()?;
    Some(all.fold(first, |a, b| Bounds {
        min: a.min.min(b.min),
        max: a.max.max(b.max),
    }))
}

/// The movement of each part for an explode of `distance` mm.
///
/// Let c be the center of the bounds of all parts. Each part moves away
/// from c, along the line from c to its center (`Axis::All`), or along one
/// axis only. The movement is in proportion to the distance of the part
/// from c, and the part that is farthest from c moves by `distance`. A part
/// at c does not move.
///
/// When all parts are at c (for example, concentric parts), the parts make
/// a stack: the largest part does not move, and the other parts move in
/// the positive direction of the axis (Z for `Axis::All`), in volume
/// order. The smallest part moves by `distance`.
pub(crate) fn explode_offsets(parts: &[PartInfo], axis: Axis, distance: f32) -> Vec<Vec3> {
    let n = parts.len();
    let mut out = vec![Vec3::ZERO; n];
    let Some(bounds) = part_bounds(parts) else {
        return out;
    };
    if n < 2 || !distance.is_finite() || distance <= 0.0 {
        return out;
    }
    let c = bounds.center();
    let mask = axis.mask();
    let d: Vec<Vec3> = parts.iter().map(|p| (p.center - c) * mask).collect();
    let far = d.iter().map(|v| v.length()).fold(0.0, f32::max);
    // Smaller distances from c are rounding errors.
    let tiny = (bounds.size().max_element() * 1e-3).max(1e-6);
    if far > tiny {
        let k = distance / far;
        return d.into_iter().map(|v| v * k).collect();
    }
    let dir = if axis == Axis::All { Vec3::Z } else { mask };
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| (parts[b].volume.total_cmp(&parts[a].volume)).then(a.cmp(&b)));
    let step = distance / (n - 1) as f32;
    for (rank, i) in order.into_iter().enumerate() {
        out[i] = dir * (step * rank as f32);
    }
    out
}

impl View3d {
    /// The active section planes in model space, before the explode offset.
    /// A point p stays when `plane.truncate().dot(p) + plane.w >= 0.0` for
    /// each plane.
    pub fn clip_planes(&self) -> Vec<glam::Vec4> {
        self.section.planes(crate::app::section::Space::Model)
    }

    /// Forgets the colors, the opacity, the explode distance and the
    /// selection of the previous model.
    pub fn new_model(&mut self) {
        self.custom.clear();
        self.kind_colors.clear();
        self.kinds = Default::default();
        self.opacity.clear();
        self.photo_mesh = None;
        self.explode_mm = None;
        self.sel = Default::default();
        self.section.new_model();
    }

    /// Part colors or explode use the parts.
    pub fn shows_parts(&self) -> bool {
        self.part_colors || self.explode
    }

    /// The explode distance in mm for these parts, and its range. A
    /// distance above the range uses the end of the range.
    pub fn explode_distance(&self, parts: &[PartInfo]) -> (f32, Range) {
        let size = part_bounds(parts).map_or(0.0, |b| b.size().max_element());
        let range = Range::for_size(size);
        let d = self.explode_mm.unwrap_or(range.default);
        (d.clamp(0.0, range.max), range)
    }

    /// Sets the explode distance in mm. 0 turns the explode off.
    pub fn set_explode(&mut self, mm: f32) {
        if mm > 0.0 {
            self.explode_mm = Some(mm);
            self.explode = true;
        } else {
            self.explode = false;
        }
    }

    /// The color of part `i` when the part colors are on and the user did
    /// not select a color: its own color, else a palette color. The parts
    /// of one kind have the same palette color.
    pub fn default_color(&self, i: usize, p: &PartInfo) -> [u8; 3] {
        let n = self.kinds.of(i).unwrap_or(i);
        p.color.unwrap_or(PALETTE[n % PALETTE.len()])
    }

    /// The color of the kind `k` for its part `i`: the color that the
    /// user selected for the kind, else the default color.
    pub fn kind_color(&self, k: usize, i: usize, p: &PartInfo) -> [u8; 3] {
        (self.kinds.rows.get(k))
            .and_then(|kind| self.kind_colors.get(&kind.key).copied())
            .unwrap_or_else(|| self.default_color(i, p))
    }

    /// The color of part `i` when the part colors are on: its own color of
    /// the user, else the color of its kind, else the default color.
    pub fn color_on(&self, i: usize, p: &PartInfo) -> [u8; 3] {
        if let Some(c) = self.custom.get(&p.name) {
            return *c;
        }
        match self.kinds.of(i) {
            Some(k) => self.kind_color(k, i, p),
            None => self.default_color(i, p),
        }
    }

    /// The color that part `i` shows. With the part colors off, a part
    /// without a color of its own is orange.
    pub fn color(&self, i: usize, p: &PartInfo) -> [u8; 3] {
        if self.part_colors {
            self.color_on(i, p)
        } else {
            p.color.unwrap_or(ORANGE)
        }
    }

    /// Sets the color of a part and turns the part colors on.
    pub fn set_color(&mut self, p: &PartInfo, color: [u8; 3]) {
        self.custom.insert(p.name.clone(), color);
        self.part_colors = true;
    }

    pub fn has_custom(&self, p: &PartInfo) -> bool {
        self.custom.contains_key(&p.name)
    }

    /// True when a part or a kind has a color of the user.
    pub fn any_custom(&self) -> bool {
        !self.custom.is_empty() || !self.kind_colors.is_empty()
    }

    /// Gives all parts and all kinds their default colors again.
    pub fn reset_colors(&mut self) {
        self.custom.clear();
        self.kind_colors.clear();
    }

    pub fn reset_color(&mut self, p: &PartInfo) {
        self.custom.remove(&p.name);
    }

    /// The opacity of a part in the Model tab. 1 is opaque.
    pub fn opacity(&self, p: &PartInfo) -> f32 {
        self.opacity.get(&p.name).copied().unwrap_or(1.0)
    }

    /// Sets the opacity of a part, from `MIN_OPACITY` to 1. At 1 the part
    /// is opaque again and has no entry.
    pub fn set_opacity(&mut self, p: &PartInfo, opacity: f32) {
        let a = opacity.clamp(MIN_OPACITY, 1.0);
        if a >= 1.0 || a.is_nan() {
            self.opacity.remove(&p.name);
        } else {
            self.opacity.insert(p.name.clone(), a);
        }
    }

    /// The style of each part for this frame. With `explode` false, no part
    /// moves.
    pub fn styles(&self, parts: &[PartInfo], explode: bool) -> Vec<PartStyle> {
        let offsets = if explode && self.explode {
            let (d, _) = self.explode_distance(parts);
            explode_offsets(parts, self.explode_axis, d)
        } else {
            vec![Vec3::ZERO; parts.len()]
        };
        (parts.iter().zip(offsets).enumerate())
            .map(|(i, (p, offset))| {
                if p.reference {
                    PartStyle {
                        color: REFERENCE_COLOR,
                        offset,
                        alpha: REFERENCE_ALPHA,
                        ..PartStyle::default()
                    }
                } else {
                    PartStyle {
                        color: self.color(i, p).map(|c| c as f32 / 255.0),
                        offset,
                        ..PartStyle::default()
                    }
                }
            })
            .collect()
    }
}

/// A key for a list of offsets.
pub(crate) fn hash_offsets(h: &mut impl Hasher, offsets: &[Vec3]) {
    for o in offsets {
        o.to_array().map(f32::to_bits).hash(h);
    }
}

/// The name of a part without the number that makes equal names unique.
/// Only the parts of the marks have such numbers (`crate::marks::assembly`).
pub(crate) fn base_name<'a>(a: &crate::assembly::Assembly, name: &'a str) -> &'a str {
    if a.kind != crate::assembly::Kind::Marked {
        return name;
    }
    match name.rsplit_once(' ') {
        Some((b, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => b,
        _ => name,
    }
}

/// The names of the parts with the number of parts of each name, in the
/// order of the parts. Equal names count together.
pub(crate) fn name_groups(a: &crate::assembly::Assembly) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for p in &a.parts {
        let b = base_name(a, &p.name);
        match out.iter_mut().find(|(n, _)| n == b) {
            Some(g) => g.1 += 1,
            None => out.push((b.to_string(), 1)),
        }
    }
    out
}

/// A part volume for the parts list.
pub(crate) fn volume(mm3: f32) -> String {
    if mm3 < 1000.0 {
        format!("{} mm³", quantity::number(mm3 as f64, 1))
    } else {
        quantity::volume(mm3 as f64)
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/app/view3d.rs"]
mod tests;
