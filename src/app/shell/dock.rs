//! The handle of a side panel: a grip at the middle of the panel edge at
//! the side of the 3D view, and a round button below the grip.
//!
//! - Drag the grip to change the width of the panel. Drag it near the
//!   window edge to hide the panel.
//! - Click the button, or double-click the grip, to hide the panel or to
//!   show it again with its last width.
//!
//! The width and the open state persist with the egui memory, as the
//! window position does.
//!
//! A panel can hide by itself when the window gets too narrow for the 3D
//! view (`auto_hide`). It shows again when the window is wide again. A
//! panel that the user shows in a narrow window stays.

use crate::ui;
use eframe::egui::{self, CursorIcon, Id, LayerId, Pos2, Rangef, Rect, Sense, Stroke, pos2, vec2};
use std::ops::RangeInclusive;

/// The side of the window that a panel is on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

/// The width of the grip and the diameter of the button below it.
const WIDTH: f32 = 14.0;
/// The height of the grip.
const HEIGHT: f32 = 44.0;
/// The grip and the button sense the pointer this far around them.
const PAD: f32 = 2.5;
/// The space between the grip and the button.
const GAP: f32 = 6.0;

/// The width and the open state of a side panel.
pub(crate) struct Dock {
    id: Id,
    side: Side,
    /// The outer width of the open panel, before the limits of the window.
    width: f32,
    open: bool,
    /// The width at the start of a drag. A drag that hides the panel keeps
    /// it, so that the panel shows again with the width before the drag.
    drag_from: Option<f32>,
    /// The least width that the content of the open tab needs, from the
    /// last frame in which it did not fit. 0 when it is not known. As with
    /// the egui panels, a panel does not get narrower than its content.
    fit: f32,
    /// The open tab that `fit` is for. Another tab starts with no `fit`,
    /// so that a wide tab does not keep the panel wide for the others.
    fit_tab: String,
    loaded: bool,
    /// The state changed and is not in the egui memory yet.
    dirty: bool,
    /// True while the panel is hidden by itself, because the window is too
    /// narrow for the 3D view.
    auto_hidden: bool,
    /// The window was too narrow in the last frame.
    was_narrow: bool,
}

impl Dock {
    pub(crate) fn new(name: &str, side: Side, width: f32) -> Self {
        Self {
            id: Id::unique(("dock", name)),
            side,
            width,
            open: true,
            drag_from: None,
            fit: 0.0,
            fit_tab: String::new(),
            loaded: false,
            dirty: false,
            auto_hidden: false,
            was_narrow: false,
        }
    }

    /// The width of the panel in `range` and the open state, for this frame.
    /// Reads the stored state on the first frame and stores the changes.
    pub(crate) fn state(
        &mut self,
        ctx: &egui::Context,
        range: &RangeInclusive<f32>,
    ) -> (f32, bool) {
        if !self.loaded {
            self.loaded = true;
            let stored = ctx.data_mut(|d| d.get_persisted::<(f32, bool)>(self.id));
            if let Some((w, open)) = stored {
                if w.is_finite() && w > 0.0 {
                    self.width = w;
                }
                self.open = open;
            }
        }
        if self.dirty {
            self.dirty = false;
            // A panel that is hidden by itself is open for the next start.
            let open = self.open || self.auto_hidden;
            ctx.data_mut(|d| d.insert_persisted(self.id, (self.width, open)));
        }
        let w = self.width.max(self.fit);
        (w.clamp(*range.start(), *range.end()), self.open)
    }

    /// Tells the panel its open tab, before `state`. A new tab forgets the
    /// width that the content of the last tab needed.
    pub(crate) fn tab(&mut self, tab: &str) {
        if self.fit_tab != tab {
            self.fit_tab = tab.to_string();
            self.fit = 0.0;
        }
    }

    /// Records `over`, the width by which the content of the panel is wider
    /// than the panel of width `w`: the panel gets wider in the next frame.
    pub(crate) fn fit(&mut self, w: f32, over: f32) {
        if over > 0.5 {
            self.fit = w + over;
        }
    }

    /// Shows or hides the panel, as the user wants it. The panel then
    /// stays as it is when the window gets wide again.
    pub(crate) fn set_open(&mut self, open: bool) {
        if self.auto_hidden {
            // The stored state of a panel that hid by itself is open.
            self.auto_hidden = false;
            self.dirty = true;
        }
        if self.open != open {
            self.open = open;
            self.dirty = true;
        }
    }

    /// Hides the open panel by itself when the window gets too narrow for
    /// the 3D view: `narrow` is true while the view has too little room
    /// with the panel open. Shows the panel again when the window is wide
    /// again. Call it after the first `state`, which reads the stored
    /// state.
    pub(crate) fn auto_hide(&mut self, narrow: bool) {
        if narrow && !self.was_narrow && self.open {
            self.open = false;
            self.auto_hidden = true;
            self.dirty = true;
        } else if !narrow && self.auto_hidden {
            self.auto_hidden = false;
            self.open = true;
            self.dirty = true;
        }
        self.was_narrow = narrow;
    }

    /// Draws the grip and the button and gets their input. Call it after
    /// the 3D view, so that the handle is on top of the panel and the view.
    /// `fixed` is the x of the edge that the panel is attached to, `edge`
    /// the x of the panel edge at the 3D view (`fixed` while the panel is
    /// hidden), `ys` the height of the panel and `range` its width limits.
    pub(crate) fn handle(
        &mut self,
        ui: &egui::Ui,
        fixed: f32,
        edge: f32,
        ys: Rangef,
        range: &RangeInclusive<f32>,
    ) {
        // +1 when the panel grows to the right, -1 to the left.
        let dir = if self.side == Side::Left { 1.0 } else { -1.0 };
        // On the panel edge, but not past the fixed edge: a hidden panel
        // keeps the full grip and button in the window.
        let inset = WIDTH / 2.0 + 2.0;
        let x = if dir > 0.0 {
            edge.max(fixed + inset)
        } else {
            edge.min(fixed - inset)
        };
        let grip = Rect::from_center_size(pos2(x, ys.center()), vec2(WIDTH, HEIGHT));
        let button = Rect::from_center_size(
            pos2(x, grip.bottom() + GAP + WIDTH / 2.0),
            vec2(WIDTH, WIDTH),
        );
        let g = ui.interact(
            grip.expand(PAD),
            self.id.with("grip"),
            Sense::click_and_drag(),
        );
        let b = ui.interact(button.expand(PAD), self.id.with("button"), Sense::click());

        if g.drag_started() {
            self.drag_from = Some(self.width);
            // Measure the content again at the new width.
            self.fit = 0.0;
        }
        if g.dragged()
            && let Some(p) = g.interact_pointer_pos()
        {
            let raw = dir * (p.x - fixed);
            let min = *range.start();
            // An open panel hides below half of its minimum width. A hidden
            // panel shows when the pointer gets to the minimum width, so
            // that the panel does not jump past the pointer.
            self.auto_hidden = false;
            let limit = if self.open { min * 0.5 } else { min };
            if raw < limit {
                self.open = false;
                self.width = self.drag_from.unwrap_or(self.width);
            } else {
                self.open = true;
                self.width = raw.clamp(min, *range.end());
            }
            self.dirty = true;
        }
        if g.drag_stopped() {
            self.drag_from = None;
        }
        if b.clicked() || g.double_clicked() {
            self.set_open(!self.open);
        }
        let (dragged, hovered, on_button) = (g.dragged(), g.hovered(), b.hovered());
        if hovered || dragged {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        g.on_hover_text("Drag to change the width");
        b.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if self.open {
                "Hide the panel"
            } else {
                "Show the panel"
            });

        let c = ui::c();
        let painter = ui.ctx().layer_painter(LayerId::background());
        // The grip: a pill with two columns of three dots.
        let (fill, line, dots) = if dragged {
            (ui::ACCENT, ui::ACCENT, ui::dark().bg)
        } else if hovered {
            (c.input_hover, c.dim, c.text)
        } else {
            (c.card, c.line, c.dim)
        };
        painter.rect(
            grip,
            WIDTH / 2.0,
            fill,
            Stroke::new(1.0_f32, line),
            egui::StrokeKind::Inside,
        );
        for i in [-1.0, 1.0] {
            for j in [-1.0, 0.0, 1.0] {
                let at = grip.center() + vec2(2.0 * i, 5.0 * j);
                painter.circle_filled(at, 1.2, dots);
            }
        }
        let (fill, line, fg) = if on_button {
            (c.input_hover, c.dim, c.text)
        } else {
            (c.card, c.line, c.dim)
        };
        painter.circle(
            button.center(),
            WIDTH / 2.0 - 0.5,
            fill,
            Stroke::new(1.0_f32, line),
        );
        // The arrow points to the side that the panel goes to.
        let to = if self.open { -dir } else { dir };
        chevron(&painter, button.center(), to, Stroke::new(1.3_f32, fg));
    }
}

/// A small arrow head at `at` that points left (`to` = -1) or right (+1).
fn chevron(p: &egui::Painter, at: Pos2, to: f32, stroke: Stroke) {
    let tip = at + vec2(1.5 * to, 0.0);
    let back = at.x - 1.5 * to;
    p.line_segment([pos2(back, at.y - 3.0), tip], stroke);
    p.line_segment([tip, pos2(back, at.y + 3.0)], stroke);
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/dock.rs"]
mod tests;
