//! Options of the 3D view for the parts of the model: part colors and
//! explode. The style of each part comes from `View3d::styles` every frame.
//! The "Parts" and "Explode" cards are in the Model and Render tabs.

use super::App;
use super::tabs::TabView;
use crate::assembly::{PALETTE, PartInfo};
use cgeocad_plugin_api::quantity;
use crate::mesh::{Bounds, Mesh};
use crate::pathtrace;
use crate::render::PartStyle;
use crate::ui;
use eframe::egui::{self, Vec2};
use glam::Vec3;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The color of a part without a color of its own, when the part colors are off.
const ORANGE: [u8; 3] = [0xff, 0x93, 0x00];
/// Reference parts (the `%` parts of the model) are transparent gray, as in
/// the OpenSCAD preview.
const REFERENCE_COLOR: [f32; 3] = [0.72, 0.74, 0.78];
const REFERENCE_ALPHA: f32 = 0.3;
/// The lowest opacity of a part. At 0 the part is hidden, and a click
/// cannot select it again.
pub(super) const MIN_OPACITY: f32 = 0.1;

/// Options of the 3D view. They apply to the parts of the current assembly.
#[derive(Default)]
pub(super) struct View3d {
    /// Show each part in its own color.
    pub part_colors: bool,
    /// Colors that the user selected, by part name. A new render keeps the
    /// names ("Part 2", or a name from the part list), so the colors
    /// stay. Opening another model clears them.
    pub custom: HashMap<String, [u8; 3]>,
    /// The kinds of the parts: the rows of the parts list (`part_kinds.rs`).
    /// Empty for a model without a parts list.
    pub kinds: super::part_kinds::Kinds,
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
    pub sel: super::select::Selection,
    /// The section cut (see `section.rs`).
    pub section: super::section::Section,
}

/// The direction of the explode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Axis {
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
        match self {
            Axis::All => "All",
            Axis::X => "X",
            Axis::Y => "Y",
            Axis::Z => "Z",
        }
    }

    /// The name in the MCP tools.
    pub fn name(self) -> &'static str {
        match self {
            Axis::All => "all",
            Axis::X => "x",
            Axis::Y => "y",
            Axis::Z => "z",
        }
    }

    pub fn from_name(name: &str) -> Option<Axis> {
        (Axis::LIST.into_iter()).find(|a| a.name().eq_ignore_ascii_case(name))
    }

    /// The components of a movement that this direction keeps.
    fn mask(self) -> Vec3 {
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
pub(super) struct Range {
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
fn round_up(x: f64) -> f64 {
    let half = 10f64.powi(x.log10().floor() as i32) * 0.5;
    (x / half - 1e-6).ceil() * half
}

/// The bounds of all parts without movement.
fn part_bounds(parts: &[PartInfo]) -> Option<Bounds> {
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
pub(super) fn explode_offsets(parts: &[PartInfo], axis: Axis, distance: f32) -> Vec<Vec3> {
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
        self.section.planes(super::section::Space::Model)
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
fn hash_offsets(h: &mut impl Hasher, offsets: &[Vec3]) {
    for o in offsets {
        o.to_array().map(f32::to_bits).hash(h);
    }
}

impl App {
    fn offsets(styles: &[PartStyle]) -> Vec<Vec3> {
        styles.iter().map(|s| s.offset).collect()
    }

    /// The style of each part in the 3D view. The Optimize tab shows each part
    /// at its real position, so that the mesh agrees with the tool paths.
    /// It does not show the selection and the focus. Only the Model tab
    /// shows the reference parts and the opacity of the parts: the slice
    /// and the render leave them out.
    pub(super) fn part_styles(&self) -> Vec<PartStyle> {
        let Some(a) = &self.assembly else {
            return Vec::new();
        };
        let view = self.tab_view() != TabView::Plate;
        let mut styles = self.view3d.styles(&a.parts, view);
        if self.tab_view() == TabView::Model {
            for (s, p) in styles.iter_mut().zip(&a.parts) {
                if !p.reference {
                    s.alpha = s.alpha.min(self.view3d.opacity(p));
                }
            }
        }
        if view {
            self.view3d.sel.mark(&a.parts, &mut styles);
        }
        if self.tab_view() != TabView::Model {
            for (s, p) in styles.iter_mut().zip(&a.parts) {
                if p.reference {
                    s.alpha = 0.0;
                }
            }
        }
        styles
    }

    /// True when the model itself does not print the part: a reference
    /// (`%`) part, or a part that the marks of the model do not print.
    pub(super) fn model_skips(&self, p: &PartInfo) -> bool {
        p.reference
            || (self.marks.as_ref().and_then(|m| m.print.as_ref()))
                .is_some_and(|pa| pa.parts.iter().any(|q| q.name == p.name && q.reference))
    }

    /// The bounds of the model as the view shows it: each part that shows,
    /// with its offset. Fit and the grid use them.
    pub(super) fn view_bounds(&self) -> Option<Bounds> {
        // The Optimize tab shows the bed.
        if self.tab_view() == TabView::Plate {
            return Some(self.bed_bounds());
        }
        let fallback = || self.info.as_ref().map(|i| i.bounds);
        let Some(a) = self.assembly.as_ref().filter(|a| !a.parts.is_empty()) else {
            return fallback();
        };
        let styles = self.part_styles();
        let shown = (a.parts.iter().zip(&styles))
            .filter(|(_, s)| s.alpha > 0.0)
            .map(|(p, s)| Bounds {
                min: p.bounds.min + s.offset,
                max: p.bounds.max + s.offset,
            });
        shown
            .reduce(|a, b| Bounds {
                min: a.min.min(b.min),
                max: a.max.max(b.max),
            })
            .or_else(fallback)
    }

    /// Turns the explode on or off. A model with fewer than 2 parts has
    /// nothing to explode.
    pub(super) fn toggle_explode(&mut self) {
        if self.assembly.as_ref().is_some_and(|a| a.parts.len() >= 2) {
            self.view3d.explode = !self.view3d.explode;
        }
    }

    /// A key that changes when the photo model changes. It is 0 for the
    /// plain mesh in the photo color: no part colors, no part moves and no
    /// section cut.
    pub(super) fn photo_model_key(&self) -> u64 {
        let Some(a) = &self.assembly else {
            return 0;
        };
        let styles = self.view3d.styles(&a.parts, true);
        let offsets = App::offsets(&styles);
        let moved = offsets.iter().any(|o| *o != Vec3::ZERO);
        let planes = self.view3d.clip_planes();
        if !self.view3d.part_colors && !moved && planes.is_empty() {
            return 0;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.assembly_rev.hash(&mut h);
        hash_offsets(&mut h, &offsets);
        for p in &planes {
            p.to_array().map(f32::to_bits).hash(&mut h);
        }
        if self.view3d.part_colors {
            for s in &styles {
                s.color.map(f32::to_bits).hash(&mut h);
            }
        }
        h.finish() | 1
    }

    /// What the photo renders: the mesh, or with part colors on, moved parts
    /// or a section cut, the assembly with each part moved, in its color and
    /// cut. The moved
    /// mesh stays in a cache, so the path tracer keeps its geometry.
    pub(super) fn photo_model(&mut self) -> Option<pathtrace::Model> {
        let mesh = self.mesh.clone()?;
        if self.photo_model_key() == 0 {
            return Some(mesh.into());
        }
        let a = self.assembly.clone()?;
        let offsets = App::offsets(&self.view3d.styles(&a.parts, true));
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.assembly_rev.hash(&mut h);
        hash_offsets(&mut h, &offsets);
        let key = h.finish();
        let mesh = match &self.view3d.photo_mesh {
            Some((k, m)) if *k == key => m.clone(),
            _ => {
                let m = a.moved(&offsets);
                self.view3d.photo_mesh = Some((key, m.clone()));
                m
            }
        };
        let paint = self.view3d.part_colors.then(|| {
            let colors: Vec<[u8; 3]> = (a.parts.iter().enumerate())
                .map(|(i, p)| self.view3d.color(i, p))
                .collect();
            Arc::new(a.paint(&colors))
        });
        let clip = self.photo_clip(&offsets);
        Some(pathtrace::Model { mesh, paint, clip })
    }

    /// The "Parts" card of the Parts tab at the left: the part count of the
    /// object and the part colors. The card of the selected part is in the
    /// Model tab (`part_card.rs`).
    pub(super) fn parts_card(&mut self, ui: &mut egui::Ui) {
        let Some(a) = self.assembly.clone().filter(|a| !a.parts.is_empty()) else {
            return;
        };
        let refs = a.references();
        let n = a.parts.len() - refs;
        // The parts with Printable off.
        let off = (a.parts.iter())
            .filter(|p| !p.reference && !self.opt.state.printed(&p.name))
            .count();
        let mut count = if n - off == 1 {
            "1 part".to_string()
        } else {
            format!("{} parts", n - off)
        };
        if refs + off > 0 {
            count.push_str(&format!(", {} not printed", refs + off));
        }
        let how = if n == 1 {
            "The model is one solid."
        } else if a.kind == crate::assembly::Kind::Colors {
            "The parts of the multicolor part list."
        } else if a.kind == crate::assembly::Kind::Labeled {
            "The parts of the part list. Each solid is one part."
        } else if a.kind == crate::assembly::Kind::Marked {
            "Each part that the model names with the CgeoCAD library is one part."
        } else if a.parts.iter().any(|p| p.source > 0 && !p.reference) {
            // The module split gives one source for each module.
            "Each solid of each module is one part."
        } else {
            "Each separate solid is one part."
        };
        let groups = name_groups(&a);
        let mut info = format!("{count}. {how}");
        if groups.iter().any(|(_, n)| *n > 1) {
            info.push('\n');
            for (name, n) in &groups {
                info.push_str(&format!("\n{n} × {name}"));
            }
        }
        if refs > 0 {
            info.push_str(
                " The parts with a % mark in the model show in gray. They are not printed or \
                 exported.",
            );
        }
        info.push_str(
            "\n\nPart colors gives each part its own color. Colors… sets the color of each part.\
             \n\nThe Model tab at the right shows the selected part.",
        );
        ui::card(ui, |ui| {
            if !self.card_head_info(ui, "Parts", &count, &info) {
                return;
            }
            if let Some(job) = &self.parts_job {
                ui.label(ui::dim(job.note));
            }
            ui.add_space(2.0);
            // The switch and the color window on one row.
            ui.horizontal(|ui| {
                ui.label("Part colors");
                ui::toggle(ui, &mut self.view3d.part_colors)
                    .on_hover_text("Show each part in its own color");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let colors = egui::Button::new("Colors…").min_size(Vec2::new(110.0, 30.0));
                    if ui
                        .add(colors)
                        .on_hover_text("Select a color for each part")
                        .clicked()
                    {
                        self.view3d.colors_open = true;
                    }
                });
            });
        });
        ui.add_space(4.0);
    }

    /// The "Explode" card of the Parts tab at the left: moves the parts
    /// away from each other. The Model and the Render tabs show the
    /// explode. A change of the distance or the direction turns it on.
    pub(super) fn explode_card(&mut self, ui: &mut egui::Ui) {
        // One part has nothing to move: no card.
        let Some(a) = self.assembly.clone().filter(|a| a.parts.len() > 1) else {
            return;
        };
        let note = if !self.view3d.explode || a.parts.len() < 2 {
            "Off".to_string()
        } else {
            let (d, _) = self.view3d.explode_distance(&a.parts);
            format!("{d:.0} mm, {}", self.view3d.explode_axis.label())
        };
        ui::card(ui, |ui| {
            let info = "Moves the parts away from the center. A change of the distance or the \
                        direction turns the explode on. Press E to turn it on or off.";
            if !self.card_head_info(ui, "Explode", &note, info) {
                return;
            }
            let v = &mut self.view3d;
            ui.horizontal(|ui| {
                ui.label("Explode");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui::toggle(ui, &mut v.explode).on_hover_text("Move the parts apart (E)");
                });
            });
            let (mut d, range) = v.explode_distance(&a.parts);
            if super::setting(ui, "Distance", &mut d, 0.0..=range.max, range.step, " mm") {
                v.explode_mm = Some(d);
                v.explode = true;
            }
            ui.label("Direction");
            let mut axis = v.explode_axis;
            if ui::segmented(ui, &mut axis, &Axis::LIST.map(|a| (a, a.label()))) {
                v.explode_axis = axis;
                v.explode = true;
            }
        });
        ui.add_space(4.0);
    }

    /// The window with the color of each part.
    pub(super) fn part_colors_window(&mut self, ctx: &egui::Context) {
        if !self.view3d.colors_open {
            return;
        }
        let Some(a) = self.assembly.clone() else {
            self.view3d.colors_open = false;
            return;
        };
        let mut close = false;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line));
        let row_height = 30.0;
        let height = (ctx.content_rect().height() - 220.0).clamp(row_height * 3.0, 420.0);
        let v = &mut self.view3d;
        // One row for each kind of equal parts, then one row for each part
        // without a kind. The reference parts are always gray.
        let rows = super::part_kinds::color_rows(&v.kinds, &a.parts);
        let by_kind = rows.iter().any(|r| r.kind.is_some());
        let modal = egui::Modal::new(egui::Id::unique("part_colors"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.heading("Part colors");
                ui.add_space(4.0);
                let mut text = "The colors show in the 3D view and in the photo. The export does \
                                not change."
                    .to_string();
                if by_kind {
                    text.push_str(
                        " Equal parts have one color. The Part card of a selected part sets \
                         a color for that part only.",
                    );
                }
                ui.add(egui::Label::new(ui::dim(text)).wrap());
                ui.add_space(10.0);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show_rows(ui, row_height, rows.len(), |ui, range| {
                        ui::bar_room(ui, |ui| {
                            for r in &rows[range] {
                                let row = Vec2::new(ui.available_width(), row_height);
                                let ltr = egui::Layout::left_to_right(egui::Align::Center);
                                ui.allocate_ui_with_layout(row, ltr, |ui| {
                                    ui.spacing_mut().interact_size = Vec2::new(36.0, 22.0);
                                    let mut color = v.row_color(r, &a.parts);
                                    if ui.color_edit_button_srgb(&mut color).changed() {
                                        v.set_row_color(r, &a.parts, color);
                                    }
                                    ui.add_space(4.0);
                                    let rtl = egui::Layout::right_to_left(egui::Align::Center);
                                    ui.with_layout(rtl, |ui| {
                                        let reset = ui::secondary("Reset");
                                        if ui
                                            .add_enabled(v.row_has_custom(r, &a.parts), reset)
                                            .on_hover_text("Use the default color")
                                            .clicked()
                                        {
                                            v.reset_row(r, &a.parts);
                                        }
                                        // A kind tells the parts with their own
                                        // color. A single part shows its volume.
                                        let own = v.row_exceptions(r, &a.parts);
                                        let note = match r.kind {
                                            Some(_) if own > 0 => {
                                                super::plural_of(own, "own color", "own colors")
                                            }
                                            Some(_) => String::new(),
                                            None => volume(a.parts[r.parts[0]].volume),
                                        };
                                        ui.label(ui::dim(note));
                                        // The name gets the room that is left.
                                        let ltr = egui::Layout::left_to_right(egui::Align::Center);
                                        ui.with_layout(ltr, |ui| {
                                            ui.add(egui::Label::new(&r.label).truncate())
                                                .on_hover_text(&r.label);
                                        });
                                    });
                                });
                            }
                        });
                    });
                ui.add_space(12.0);
                let row = Vec2::new(ui.available_width(), 34.0);
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, rtl, |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    close = ui.add(ui::primary("Close")).clicked();
                    if ui
                        .add_enabled(v.any_custom(), ui::secondary("Reset all"))
                        .clicked()
                    {
                        v.reset_colors();
                    }
                });
            });
        if close || modal.should_close() {
            self.view3d.colors_open = false;
        }
    }
}

/// The name of a part without the number that makes equal names unique.
/// Only the parts of the marks have such numbers (`crate::marks::assembly`).
pub(super) fn base_name<'a>(a: &crate::assembly::Assembly, name: &'a str) -> &'a str {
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
pub(super) fn name_groups(a: &crate::assembly::Assembly) -> Vec<(String, usize)> {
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
pub(super) fn volume(mm3: f32) -> String {
    if mm3 < 1000.0 {
        format!("{} mm³", quantity::number(mm3 as f64, 1))
    } else {
        quantity::volume(mm3 as f64)
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/view3d.rs"]
mod tests;
