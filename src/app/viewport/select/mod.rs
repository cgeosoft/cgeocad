//! Select a part in the 3D view, the part menu, the focus and the color
//! window of one part.
//!
//! - A click selects the part under the mouse. A click on the background
//!   clears the selection. A right click on a part selects it and opens the
//!   part menu: "Focus" and "Change color…".
//! - Focus: the camera turns around the part, and the other parts are
//!   transparent. While a part has the focus, a click goes through the
//!   transparent parts to the parts that are not transparent.
//! - Selection and focus use the part name, as the custom colors do. A new
//!   render keeps them when a part with that name is there when the parts
//!   are done.
//!
//! The selection and the focus show in the 3D view of the Model and Photo
//! tabs only. The Optimize tab and the path traced photo do not show them.

use crate::app::tabs::TabView;
use crate::app::{App, Camera};
use crate::assembly::PartInfo;
use crate::mesh::Bounds;
use crate::render::PartStyle;
use crate::ui;

mod menu;

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use glam::Vec3;

/// The transparency of the other parts while a part has the focus.
pub(crate) const GHOST: f32 = 0.15;
/// The transparency of a selected part that is not in focus, while a part
/// has the focus. A click on a transparent part then shows.
pub(crate) const GHOST_SELECTED: f32 = 0.35;
/// The width of the content of the color window.
pub(crate) const COLOR_WIDTH: f32 = 300.0;

/// The selected part, the part in focus, the part menu and the color window.
#[derive(Default)]
pub(crate) struct Selection {
    /// The selected part, by name.
    pub(crate) part: Option<String>,
    /// More selected parts, by name: the parts of a row of the Parts list.
    /// A click in the view clears them.
    pub(crate) group: Vec<String>,
    /// The part in focus, by name.
    pub(crate) focus: Option<String>,
    /// The center of the part in focus in the last frame, with its offset.
    /// When the part moves (explode, new render), the camera target moves
    /// with it.
    pub(crate) focus_at: Option<Vec3>,
    pub(crate) menu: Option<Menu>,
    pub(crate) color: Option<ColorWindow>,
    /// The left button went down on the view while the part menu was
    /// open. That click only closes the menu.
    pub(crate) swallow: bool,
}

/// The part menu at the point of a right click.
#[derive(Clone)]
pub(crate) struct Menu {
    pub(crate) at: Pos2,
    /// The pass of the right click. In that pass, a click outside the
    /// menu does not close it.
    pub(crate) pass: u64,
    /// The part under the mouse. `None`: the background, while a part has
    /// the focus.
    pub(crate) part: Option<String>,
}

/// The color window of one part.
pub(crate) struct ColorWindow {
    pub(crate) part: String,
    /// The first position of the window. After the first frame, the user
    /// can move the window.
    pub(crate) at: Option<Pos2>,
}

/// The index of the part with this name.
pub(crate) fn find(parts: &[PartInfo], name: Option<&str>) -> Option<usize> {
    let name = name?;
    parts.iter().position(|p| p.name == name)
}

impl Selection {
    /// Highlights the selected part and the part in focus. While a part
    /// has the focus, the other parts are transparent.
    pub fn mark(&self, parts: &[PartInfo], styles: &mut [PartStyle]) {
        let focus = find(parts, self.focus.as_deref());
        let part = find(parts, self.part.as_deref());
        for (i, s) in styles.iter_mut().enumerate().take(parts.len()) {
            s.highlight |=
                Some(i) == part || Some(i) == focus || self.group.contains(&parts[i].name);
            if focus.is_some_and(|f| f != i) {
                let ghost = if Some(i) == part {
                    GHOST_SELECTED
                } else {
                    GHOST
                };
                s.alpha = s.alpha.min(ghost);
            }
        }
    }

    /// The selected part.
    pub fn selected<'a>(&self, parts: &'a [PartInfo]) -> Option<&'a PartInfo> {
        find(parts, self.part.as_deref()).map(|i| &parts[i])
    }

    /// The name of the selected part.
    pub fn part(&self) -> Option<&str> {
        self.part.as_deref()
    }

    /// Selects the part with this name, or no part.
    pub fn select(&mut self, name: Option<String>) {
        self.part = name;
        self.group.clear();
    }

    /// Selects all these parts. The first one is the selected part.
    pub fn select_group(&mut self, names: Vec<String>) {
        self.part = names.first().cloned();
        self.group = names;
    }

    /// True when the part with this name has the focus.
    pub fn has_focus(&self, name: &str) -> bool {
        self.focus.as_deref() == Some(name)
    }

    /// Drops the names that are not in `parts`. Call it only with the
    /// final parts of a render: a render shows the solids first, and the
    /// named parts can replace them a moment later.
    pub(crate) fn keep(&mut self, parts: &[PartInfo]) {
        let gone = |name: &Option<String>| name.is_some() && find(parts, name.as_deref()).is_none();
        if gone(&self.part) {
            self.part = None;
        }
        self.group
            .retain(|n| find(parts, Some(n.as_str())).is_some());
        if gone(&self.focus) {
            self.focus = None;
            self.focus_at = None;
        }
        if self
            .color
            .as_ref()
            .is_some_and(|c| find(parts, Some(c.part.as_str())).is_none())
        {
            self.color = None;
        }
    }
}

impl Camera {
    /// The ray through the point `ndc` of the view (-1 to 1, y up), from
    /// the near plane: a start point and a unit direction. It inverts the
    /// view-projection matrix that the renderer uses.
    pub(crate) fn ray(&self, aspect: f32, ndc: glam::Vec2) -> (Vec3, Vec3) {
        let inv = self.matrix(aspect).inverse();
        let near = inv.project_point3(ndc.extend(-1.0));
        let far = inv.project_point3(ndc.extend(1.0));
        (near, (far - near).normalize_or_zero())
    }

    /// World-space ray through screen point `pos` inside viewport `rect`.
    pub(crate) fn screen_ray(&self, rect: Rect, pos: Pos2) -> (Vec3, Vec3) {
        let (w, h) = (rect.width().max(1.0), rect.height().max(1.0));
        let ndc = glam::Vec2::new(
            (pos.x - rect.left()) / w * 2.0 - 1.0,
            1.0 - (pos.y - rect.top()) / h * 2.0,
        );
        self.ray(rect.width() / h, ndc)
    }

    /// True when all corners of the box are in the clear area of the view.
    pub(crate) fn sees(&self, b: &Bounds, aspect: f32) -> bool {
        let m = self.matrix(aspect);
        let center = glam::Vec2::new(2.0 * self.clear.center.x, -2.0 * self.clear.center.y);
        let half = glam::Vec2::new(self.clear.size.x, self.clear.size.y);
        (0..8).all(|k| {
            let pick = |bit: usize, lo: f32, hi: f32| if k & bit == 0 { lo } else { hi };
            let p = Vec3::new(
                pick(1, b.min.x, b.max.x),
                pick(2, b.min.y, b.max.y),
                pick(4, b.min.z, b.max.z),
            );
            let c = m * p.extend(1.0);
            if c.w <= 0.0 {
                return false;
            }
            let n = c.truncate() / c.w;
            n.z.abs() <= 1.0 && (n.truncate() - center).abs().cmple(half).all()
        })
    }
}

impl App {
    fn pick_part(&self, origin: Vec3, dir: Vec3) -> Option<(usize, f32)> {
        let a = self.assembly.as_ref()?;
        let styles = self.part_styles();
        let offsets: Vec<Vec3> = styles.iter().map(|s| s.offset).collect();
        let alpha: Vec<f32> = styles.iter().map(|s| s.alpha).collect();
        a.pick(origin, dir, &offsets, &self.view3d.clip_planes(), &alpha)
    }

    /// The part under the point `pos` of the 3D view `rect`.
    pub(crate) fn part_at(&self, rect: Rect, pos: Pos2) -> Option<usize> {
        let (origin, dir) = self.cam.screen_ray(rect, pos);
        self.pick_part(origin, dir).map(|(i, _)| i)
    }

    /// The point of the model below the point `pos` of the 3D view `rect`.
    /// Where the view shows no part, it is the point at the distance of
    /// the camera target.
    pub(crate) fn point_under(&self, rect: Rect, pos: Pos2) -> Vec3 {
        let (origin, dir) = self.cam.screen_ray(rect, pos);
        // The parts of the model show only in the Model tab and the Render
        // tab: the Optimize tab shows the plate.
        let hit = (self.tab_view() != crate::app::TabView::Plate)
            .then(|| self.pick_part(origin, dir))
            .flatten();
        match hit {
            Some((_, t)) => origin + dir * t,
            None => self.cam.on_target_plane(origin, dir),
        }
    }

    pub(crate) fn part_name(&self, i: usize) -> Option<String> {
        Some(self.assembly.as_ref()?.parts.get(i)?.name.clone())
    }

    /// The bounds of the part in focus, with its offset.
    pub(crate) fn focus_bounds(&self) -> Option<Bounds> {
        // The Optimize tab shows the plate, not the model parts.
        if self.tab_view() == TabView::Plate {
            return None;
        }
        self.part_bounds(self.view3d.sel.focus.as_deref())
    }

    /// The bounds of the part that a view change turns around: the part in
    /// focus, else the selected part. With its offset.
    pub(crate) fn pivot_bounds(&self) -> Option<Bounds> {
        if self.tab_view() == TabView::Plate {
            return None;
        }
        self.focus_bounds()
            .or_else(|| self.part_bounds(self.view3d.sel.part.as_deref()))
    }

    /// The bounds of the part with this name, with its offset.
    pub(crate) fn part_bounds(&self, name: Option<&str>) -> Option<Bounds> {
        let a = self.assembly.as_ref()?;
        let i = find(&a.parts, name)?;
        let offset = self.part_styles().get(i).map_or(Vec3::ZERO, |s| s.offset);
        let b = a.parts[i].bounds;
        Some(Bounds {
            min: b.min + offset,
            max: b.max + offset,
        })
    }

    /// The other object of the scene under the point `pos` of the 3D view
    /// `rect`, when it is nearer than the parts of the model.
    pub(crate) fn object_at(&self, rect: Rect, pos: Pos2) -> Option<String> {
        if self.tab_view() != TabView::Model {
            return None;
        }
        let (origin, dir) = self.cam.screen_ray(rect, pos);
        let (id, dist) = self.scene_hit(origin, dir, &self.view3d.clip_planes())?;
        self.pick_part(origin, dir)
            .is_none_or(|(_, t)| dist < t)
            .then_some(id)
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/app/select.rs"]
mod tests;
