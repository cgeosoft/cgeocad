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

use super::tabs::TabView;
use super::{App, Camera};
use crate::assembly::PartInfo;
use crate::mesh::Bounds;
use crate::render::PartStyle;
use crate::ui;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use glam::Vec3;

/// The transparency of the other parts while a part has the focus.
const GHOST: f32 = 0.15;
/// The transparency of a selected part that is not in focus, while a part
/// has the focus. A click on a transparent part then shows.
const GHOST_SELECTED: f32 = 0.35;
/// The width of the content of the color window.
const COLOR_WIDTH: f32 = 300.0;

/// The selected part, the part in focus, the part menu and the color window.
#[derive(Default)]
pub(super) struct Selection {
    /// The selected part, by name.
    part: Option<String>,
    /// More selected parts, by name: the parts of a row of the Parts list.
    /// A click in the view clears them.
    group: Vec<String>,
    /// The part in focus, by name.
    focus: Option<String>,
    /// The center of the part in focus in the last frame, with its offset.
    /// When the part moves (explode, new render), the camera target moves
    /// with it.
    focus_at: Option<Vec3>,
    menu: Option<Menu>,
    color: Option<ColorWindow>,
    /// The left button went down on the view while the part menu was
    /// open. That click only closes the menu.
    swallow: bool,
}

/// The part menu at the point of a right click.
#[derive(Clone)]
struct Menu {
    at: Pos2,
    /// The pass of the right click. In that pass, a click outside the
    /// menu does not close it.
    pass: u64,
    /// The part under the mouse. `None`: the background, while a part has
    /// the focus.
    part: Option<String>,
}

/// The color window of one part.
struct ColorWindow {
    part: String,
    /// The first position of the window. After the first frame, the user
    /// can move the window.
    at: Option<Pos2>,
}

/// The index of the part with this name.
fn find(parts: &[PartInfo], name: Option<&str>) -> Option<usize> {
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
    fn keep(&mut self, parts: &[PartInfo]) {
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
    pub(super) fn ray(&self, aspect: f32, ndc: glam::Vec2) -> (Vec3, Vec3) {
        let inv = self.matrix(aspect).inverse();
        let near = inv.project_point3(ndc.extend(-1.0));
        let far = inv.project_point3(ndc.extend(1.0));
        (near, (far - near).normalize_or_zero())
    }

    /// True when all corners of the box are in the clear area of the view.
    pub(super) fn sees(&self, b: &Bounds, aspect: f32) -> bool {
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
    /// The part under the point `pos` of the 3D view `rect`.
    fn part_at(&self, rect: Rect, pos: Pos2) -> Option<usize> {
        let a = self.assembly.as_ref()?;
        let aspect = rect.width() / rect.height().max(1.0);
        let ndc = glam::Vec2::new(
            (pos.x - rect.left()) / rect.width().max(1.0) * 2.0 - 1.0,
            1.0 - (pos.y - rect.top()) / rect.height().max(1.0) * 2.0,
        );
        let (origin, dir) = self.cam.ray(aspect, ndc);
        let styles = self.part_styles();
        let offsets: Vec<Vec3> = styles.iter().map(|s| s.offset).collect();
        let alpha: Vec<f32> = styles.iter().map(|s| s.alpha).collect();
        let planes = self.view3d.clip_planes();
        a.pick(origin, dir, &offsets, &planes, &alpha)
            .map(|(i, _)| i)
    }

    /// The point of the model below the point `pos` of the 3D view `rect`.
    /// Where the view shows no part, it is the point at the distance of
    /// the camera target.
    pub(super) fn point_under(&self, rect: Rect, pos: Pos2) -> Vec3 {
        let aspect = rect.width() / rect.height().max(1.0);
        let ndc = glam::Vec2::new(
            (pos.x - rect.left()) / rect.width().max(1.0) * 2.0 - 1.0,
            1.0 - (pos.y - rect.top()) / rect.height().max(1.0) * 2.0,
        );
        let (origin, dir) = self.cam.ray(aspect, ndc);
        // The parts of the model show only in the Model tab and the Render
        // tab: the Optimize tab shows the plate.
        let hit = (self.assembly.as_ref())
            .filter(|_| self.tab_view() != super::TabView::Plate)
            .and_then(|a| {
                let styles = self.part_styles();
                let offsets: Vec<Vec3> = styles.iter().map(|s| s.offset).collect();
                let alpha: Vec<f32> = styles.iter().map(|s| s.alpha).collect();
                a.pick(origin, dir, &offsets, &self.view3d.clip_planes(), &alpha)
            });
        match hit {
            Some((_, t)) => origin + dir * t,
            None => self.cam.on_target_plane(origin, dir),
        }
    }

    fn part_name(&self, i: usize) -> Option<String> {
        Some(self.assembly.as_ref()?.parts.get(i)?.name.clone())
    }

    /// The bounds of the part in focus, with its offset.
    pub(super) fn focus_bounds(&self) -> Option<Bounds> {
        // The Optimize tab shows the plate, not the model parts.
        if self.tab_view() == TabView::Plate {
            return None;
        }
        self.part_bounds(self.view3d.sel.focus.as_deref())
    }

    /// The bounds of the part that a view change turns around: the part in
    /// focus, else the selected part. With its offset.
    pub(super) fn pivot_bounds(&self) -> Option<Bounds> {
        if self.tab_view() == TabView::Plate {
            return None;
        }
        self.focus_bounds()
            .or_else(|| self.part_bounds(self.view3d.sel.part.as_deref()))
    }

    /// The bounds of the part with this name, with its offset.
    fn part_bounds(&self, name: Option<&str>) -> Option<Bounds> {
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
    fn object_at(&self, rect: Rect, pos: Pos2) -> Option<String> {
        if self.tab_view() != TabView::Model {
            return None;
        }
        let aspect = rect.width() / rect.height().max(1.0);
        let ndc = glam::Vec2::new(
            (pos.x - rect.left()) / rect.width().max(1.0) * 2.0 - 1.0,
            1.0 - (pos.y - rect.top()) / rect.height().max(1.0) * 2.0,
        );
        let (origin, dir) = self.cam.ray(aspect, ndc);
        let planes = self.view3d.clip_planes();
        let (id, dist) = self.scene_hit(origin, dir, &planes)?;
        let part = self.assembly.as_ref().and_then(|a| {
            let styles = self.part_styles();
            let offsets: Vec<Vec3> = styles.iter().map(|s| s.offset).collect();
            let alpha: Vec<f32> = styles.iter().map(|s| s.alpha).collect();
            a.pick(origin, dir, &offsets, &planes, &alpha)
        });
        part.is_none_or(|(_, t)| dist < t).then_some(id)
    }

    /// Click and right click in the 3D view `rect`. A drag does not select.
    /// A click on another object of the scene selects that object.
    pub(super) fn select_input(&mut self, resp: &egui::Response, rect: Rect) {
        if self.tab_view() == TabView::Plate {
            return;
        }
        if resp.clicked()
            && self.view3d.sel.menu.is_none()
            && let Some(pos) = resp.interact_pointer_pos()
            && let Some(id) = self.object_at(rect, pos)
        {
            self.view3d.sel.swallow = false;
            self.select_object(&id);
            return;
        }
        if self.assembly.is_none() {
            return;
        }
        if resp.hovered() && resp.ctx.input(|i| i.pointer.primary_pressed()) {
            self.view3d.sel.swallow = self.view3d.sel.menu.is_some();
        }
        let Some(pos) = resp.interact_pointer_pos() else {
            return;
        };
        if resp.clicked() {
            if std::mem::take(&mut self.view3d.sel.swallow) {
                return;
            }
            let hit = self.part_at(rect, pos);
            let name = hit.and_then(|i| self.part_name(i));
            self.view3d.sel.select(name);
        } else if resp.secondary_clicked() {
            let hit = self.part_at(rect, pos).and_then(|i| self.part_name(i));
            let pass = resp.ctx.cumulative_pass_nr();
            let sel = &mut self.view3d.sel;
            if hit.is_some() {
                sel.part = hit.clone();
            }
            sel.menu = (hit.is_some() || sel.focus.is_some()).then_some(Menu {
                at: pos,
                pass,
                part: hit,
            });
        }
    }

    /// Keeps the selection up to date for this frame: drops names that the
    /// final parts do not have, and moves the camera target with the part
    /// in focus. Call it before the camera matrix of the frame.
    pub(super) fn update_selection(&mut self) {
        if let Some(a) = self.assembly.clone()
            && self.job.is_none()
            && self.parts_job.is_none()
        {
            self.view3d.sel.keep(&a.parts);
        }
        let at = self.focus_bounds().map(|b| b.center());
        let sel = &mut self.view3d.sel;
        if let (Some(now), Some(before)) = (at, sel.focus_at)
            && now != before
        {
            self.cam.target += now - before;
        }
        if at.is_some() || sel.focus.is_none() {
            sel.focus_at = at;
        }
    }

    /// Gives the focus to part `i`. The camera turns around the center of
    /// the part. The distance stays when all of the part is in the view.
    pub(super) fn focus_on(&mut self, i: usize, aspect: f32) {
        let Some(name) = self.part_name(i) else {
            return;
        };
        self.view3d.sel.part = Some(name.clone());
        self.view3d.sel.focus = Some(name);
        let Some(b) = self.focus_bounds() else {
            return;
        };
        self.cam.pivot = None;
        self.cam.target = b.center();
        if !self.cam.sees(&b, aspect) {
            self.cam.fit(&b);
        }
        self.view3d.sel.focus_at = Some(b.center());
    }

    /// Ends the focus. The camera target goes back to the center of the
    /// model. The direction and the distance stay.
    pub(super) fn leave_focus(&mut self) {
        let sel = &mut self.view3d.sel;
        sel.focus = None;
        sel.focus_at = None;
        if let Some(b) = self.view_bounds() {
            self.cam.pivot = None;
            self.cam.target = b.center();
        }
    }

    /// Esc: closes the part menu or the color window. Else it clears the
    /// selection and ends the focus. Other windows that close on Esc go
    /// first.
    pub(super) fn select_escape(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        // The About window closes first.
        if std::mem::take(&mut self.show_about) {
            return;
        }
        let sel = &mut self.view3d.sel;
        if sel.menu.take().is_some() || sel.color.take().is_some() {
            return;
        }
        if self.menu.is_some()
            || self.cfg_edit.is_some()
            || self.view3d.colors_open
            || self.show_changes
        {
            return;
        }
        // Esc first ends the measure tool.
        if self.measure.on {
            self.measure.stop();
            return;
        }
        self.view3d.sel.select(None);
        if self.view3d.sel.focus.is_some() {
            self.leave_focus();
        }
    }

    /// The part menu at the point of the right click. A click on an item or
    /// outside the menu closes it.
    pub(super) fn part_menu(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(menu) = self.view3d.sel.menu.clone() else {
            return;
        };
        let Some(a) = self.assembly.clone() else {
            self.view3d.sel.menu = None;
            return;
        };
        let part = find(&a.parts, menu.part.as_deref());
        let focus = find(&a.parts, self.view3d.sel.focus.as_deref());
        let valid = match menu.part {
            Some(_) => part.is_some(),
            None => focus.is_some(),
        };
        if self.tab_view() == TabView::Plate || !valid {
            self.view3d.sel.menu = None;
            return;
        }
        enum Act {
            Focus(usize),
            Leave,
            Color(String),
        }
        let mut act = None;
        let area = egui::Area::new(egui::Id::unique("part_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(menu.at)
            .show(ctx, |ui| {
                ui::dark_scope(ui, |ui| {
                    ui::menu_frame_width(ui, 220.0, |ui| {
                        let Some(i) = part.or(focus) else {
                            return;
                        };
                        let p = &a.parts[i];
                        ui::menu_header(ui, &p.name);
                        let focused = Some(i) == focus;
                        if focused {
                            if ui::menu_item(ui, "Leave focus", "Esc", true, false).clicked() {
                                act = Some(Act::Leave);
                            }
                        } else if ui::menu_item(ui, "Focus", "", true, false)
                            .on_hover_text("Turn the view around this part")
                            .clicked()
                        {
                            act = Some(Act::Focus(i));
                        }
                        if part.is_some()
                            && !p.reference
                            && ui::menu_item(ui, "Change color…", "", true, false).clicked()
                        {
                            act = Some(Act::Color(p.name.clone()));
                        }
                    })
                })
            });
        let (pos, pressed) = ctx.input(|i| (i.pointer.interact_pos(), i.pointer.any_pressed()));
        let outside = pressed
            && menu.pass != ctx.cumulative_pass_nr()
            && !pos.is_some_and(|p| area.response.rect.contains(p));
        if act.is_some() || outside {
            self.view3d.sel.menu = None;
        }
        match act {
            Some(Act::Focus(i)) => self.focus_on(i, rect.width() / rect.height().max(1.0)),
            Some(Act::Leave) => self.leave_focus(),
            Some(Act::Color(part)) => self.open_part_color(part),
            None => {}
        }
    }

    /// Opens the color window of `part` at the top left corner of the
    /// view: the view cube is at the top right, and the part is in the
    /// middle.
    pub(super) fn open_part_color(&mut self, part: String) {
        let rect = self.view_rect;
        let at = (rect.is_positive()).then(|| rect.left_top() + egui::vec2(16.0, 16.0));
        self.view3d.sel.color = Some(ColorWindow { part, at });
    }

    /// The color window of one part. It does not block the view, so the
    /// view shows each change at once.
    pub(super) fn part_color_window(&mut self, ctx: &egui::Context) {
        let Some(w) = &mut self.view3d.sel.color else {
            return;
        };
        let at = w.at.take();
        let name = w.part.clone();
        let Some((a, i)) = (self.assembly.clone())
            .and_then(|a| find(&a.parts, Some(name.as_str())).map(|i| (a, i)))
        else {
            // While a render runs, the part can be missing for a moment.
            return;
        };
        let p = &a.parts[i];
        let v = &mut self.view3d;
        let mut close = false;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(16))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line))
            .shadow(ctx.global_style().visuals.popup_shadow);
        let mut window = egui::Window::new("Part color")
            .id(egui::Id::unique("part_color"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .frame(frame);
        if let Some(at) = at {
            window = window.current_pos(at);
        }
        window.show(ctx, |ui| {
            ui.set_width(COLOR_WIDTH);
            ui::section(ui, "Part color");
            ui.add_space(2.0);
            ui.label(egui::RichText::new(&p.name).strong());
            ui.add_space(8.0);
            let [r, g, b] = v.color_on(i, p);
            let mut color = Color32::from_rgb(r, g, b);
            let alpha = egui::color_picker::Alpha::Opaque;
            // The color field and the hue bar use the width of the window.
            ui.spacing_mut().slider_width = ui.available_width();
            if egui::color_picker::color_picker_color32(ui, &mut color, alpha) {
                v.set_color(p, [color.r(), color.g(), color.b()]);
            }
            ui.add_space(10.0);
            let row = Vec2::new(ui.available_width(), 30.0);
            let rtl = egui::Layout::right_to_left(egui::Align::Center);
            ui.allocate_ui_with_layout(row, rtl, |ui| {
                ui.spacing_mut().button_padding = Vec2::new(14.0, 6.0);
                close = ui.add(ui::primary("Close")).clicked();
                if ui
                    .add_enabled(v.has_custom(p), ui::secondary("Reset"))
                    .on_hover_text("Use the default color")
                    .clicked()
                {
                    v.reset_color(p);
                }
            });
        });
        if close {
            self.view3d.sel.color = None;
        }
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/select.rs"]
mod tests;
