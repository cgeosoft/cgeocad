//! Side tab strips, navigation lists, dropdown menus, and single-line text truncation.

use super::containers::section;
use super::icons::{Icon, paint_icon, paint_icon_scaled};
use super::theme::{ACCENT, accent_tint, c};
use eframe::egui::{self, Color32, FontId, Margin, Pos2, Rect, Sense, Stroke, vec2};
use std::sync::Arc;

/// The width of the tab strips at the left and the right edge of the window.
pub const STRIP_WIDTH: f32 = 48.0;
/// The width of a tab strip that shows the names of its tabs.
pub const STRIP_WIDTH_NAMES: f32 = 72.0;
/// The space between the tabs of the strip and its edges.
pub const STRIP_PAD: i8 = 6;
/// The height of a tab with its name, and the space to the next tab.
pub const STRIP_TAB_NAMES: f32 = 50.0;
pub const STRIP_GAP: f32 = 6.0;

/// The width of a tab strip, with or without the names of its tabs.
pub fn strip_width(names: bool) -> f32 {
    if names {
        STRIP_WIDTH_NAMES
    } else {
        STRIP_WIDTH
    }
}

/// True when a window of `size` has the room for tab strips with names:
/// `panels` is the width of the open side panels, `view_min` the least
/// width of the 3D view, `bars` the height of the menu bar and the status
/// bar, and `tabs` the number of tabs of the longer strip, with the
/// console.
pub fn strip_names_fit(
    size: egui::Vec2,
    panels: f32,
    view_min: f32,
    bars: f32,
    tabs: usize,
) -> bool {
    let wide = size.x >= 2.0 * STRIP_WIDTH_NAMES + panels + view_min;
    // The margins of the strip, and a line between two groups of tabs.
    let need = tabs as f32 * (STRIP_TAB_NAMES + STRIP_GAP) + 28.0;
    wide && size.y - bars >= need
}

/// A tab of the strip at the right edge of the window: an icon, and its
/// `label` below the icon when the strip shows names. The selected tab has
/// the accent fill, a black icon and name, and a bar at the edge of the
/// panel. The tooltip shows
/// `name`.
pub fn strip_tab(
    ui: &mut egui::Ui,
    icon: Icon,
    name: &str,
    label: Option<&str>,
    selected: bool,
) -> egui::Response {
    strip_tab_at(ui, icon, name, label, selected, false)
}

/// A tab of the strip at the left edge of the window, as `strip_tab`. The
/// bar of the selected tab is at the right, at the edge of the panel.
pub fn left_strip_tab(
    ui: &mut egui::Ui,
    icon: Icon,
    name: &str,
    label: Option<&str>,
    selected: bool,
) -> egui::Response {
    strip_tab_at(ui, icon, name, label, selected, true)
}

/// A tab of a strip. `panel_right` is true when the panel of the strip is
/// at its right. Without a `label` the tab is a square with the icon.
fn strip_tab_at(
    ui: &mut egui::Ui,
    icon: Icon,
    name: &str,
    label: Option<&str>,
    selected: bool,
    panel_right: bool,
) -> egui::Response {
    let side = ui.available_width();
    let height = if label.is_some() {
        STRIP_TAB_NAMES
    } else {
        side
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(side, height), Sense::click());
    if ui.is_rect_visible(rect) {
        // The selected tab has the accent fill and a black icon and name,
        // as the accent buttons.
        let fill = if selected {
            ACCENT
        } else if resp.hovered() {
            c().input_hover
        } else {
            Color32::TRANSPARENT
        };
        let fg = if selected {
            Color32::BLACK
        } else if resp.hovered() {
            c().text
        } else {
            c().dim
        };
        let p = ui.painter();
        p.rect_filled(rect, 8.0, fill);
        if selected {
            let x = if panel_right {
                rect.right() + STRIP_PAD as f32 - 2.5
            } else {
                rect.left() - STRIP_PAD as f32
            };
            let bar = Rect::from_x_y_ranges(x..=x + 2.5, rect.y_range().shrink(8.0));
            p.rect_filled(bar, 1.0, ACCENT);
        }
        match label {
            Some(text) => {
                let at = Pos2::new(rect.center().x, rect.top() + 19.0);
                paint_icon_scaled(p, icon, at, fg, 1.25);
                // A name that is too long for the tab is cut.
                let font = FontId::proportional(10.5);
                let galley = one_line(ui, text, font, rect.width() - 4.0);
                let x = rect.center().x - galley.size().x / 2.0;
                p.galley(Pos2::new(x, rect.bottom() - 19.0), galley, fg);
            }
            None => paint_icon_scaled(p, icon, rect.center(), fg, 1.25),
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(name)
}

/// One line of `text` that is at most `max` wide: a longer text ends with
/// "…", and `elided` of the result is true. The color comes with the paint.
pub fn one_line(ui: &egui::Ui, text: &str, font: FontId, max: f32) -> Arc<egui::Galley> {
    let mut job =
        egui::text::LayoutJob::simple_singleline(text.to_owned(), font, Color32::PLACEHOLDER);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max);
    ui.fonts_mut(|f| f.layout_job(job))
}

/// The title of a group of rows in a side navigation list: small upper
/// case text, with space above it when it is not the first group.
pub fn nav_group(ui: &mut egui::Ui, text: &str, first: bool) {
    if !first {
        ui.add_space(14.0);
    }
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        section(ui, text);
    });
    ui.add_space(2.0);
}

/// Row of a side navigation list: an icon, the label, and an optional
/// state dot at the right.
pub fn nav_item(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    active: bool,
    dot: Option<Color32>,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    let (fill, fg, icon_fg) = nav_colors(&resp, active);
    let p = ui.painter();
    p.rect_filled(rect, 8.0, fill);
    paint_icon(p, icon, rect.left_center() + vec2(20.0, 0.0), icon_fg);
    let right = if dot.is_some() { 30.0 } else { 10.0 };
    let max = rect.width() - 40.0 - right;
    let galley = one_line(ui, label, FontId::proportional(14.5), max);
    let at = rect.left_center() + vec2(40.0, -galley.size().y / 2.0);
    ui.painter().galley(at, galley, fg);
    if let Some(color) = dot {
        ui.painter()
            .circle_filled(rect.right_center() - vec2(12.0, 0.0), 4.0, color);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Row of a side navigation list with two lines: an icon, the label, and
/// a dim `note` below the label, for example a version.
pub fn nav_item_note(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    note: &str,
    active: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    let (fill, fg, icon_fg) = nav_colors(&resp, active);
    let p = ui.painter();
    p.rect_filled(rect, 8.0, fill);
    paint_icon(p, icon, rect.left_center() + vec2(20.0, 0.0), icon_fg);
    let max = rect.width() - 50.0;
    let name = one_line(ui, label, FontId::proportional(14.0), max);
    let small = one_line(ui, note, FontId::proportional(11.5), max);
    let x = rect.left() + 40.0;
    let p = ui.painter();
    p.galley(
        egui::pos2(x, rect.center().y - name.size().y + 1.0),
        name,
        fg,
    );
    p.galley(egui::pos2(x, rect.center().y + 2.0), small, c().dim);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The fill, the text color and the icon color of a navigation row.
fn nav_colors(resp: &egui::Response, active: bool) -> (Color32, Color32, Color32) {
    let fill = if active {
        accent_tint()
    } else if resp.hovered() {
        c().card
    } else {
        Color32::TRANSPARENT
    };
    let fg = if active || resp.hovered() {
        c().text
    } else {
        c().dim
    };
    let icon = if active { ACCENT } else { fg };
    (fill, fg, icon)
}

/// Menu bar button. `open` marks the menu that is showing.
pub fn menu_trigger(ui: &mut egui::Ui, text: &str, open: bool) -> egui::Response {
    let galley = one_line(ui, text, FontId::monospace(12.5), f32::INFINITY);
    let size = vec2(galley.size().x + 20.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let (fg, bg) = if open {
        (Color32::from_rgb(0xff, 0xc4, 0x73), accent_tint())
    } else if resp.hovered() {
        (Color32::WHITE, c().input_hover)
    } else {
        (c().text, Color32::TRANSPARENT)
    };
    let p = ui.painter();
    p.rect_filled(rect, 6.0, bg);
    p.galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp
}

/// Dropdown surface of the menu bar.
pub fn menu_frame<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    menu_frame_width(ui, 320.0, add)
}

/// Menu surface with this width, for example a context menu.
pub fn menu_frame_width<R>(
    ui: &mut egui::Ui,
    width: f32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::NONE
        .fill(c().panel)
        .stroke(Stroke::new(1.0_f32, c().input_hover))
        .corner_radius(10)
        .inner_margin(Margin::same(6))
        .shadow(ui.visuals().popup_shadow)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_width(width);
            add(ui)
        })
        .inner
}

/// Menu row: check mark gutter, label, and dim text on the right.
pub fn menu_item(
    ui: &mut egui::Ui,
    label: &str,
    right: &str,
    enabled: bool,
    checked: bool,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 29.0), sense);
    let hot = enabled && resp.hovered();
    if hot {
        ui.painter().rect_filled(rect, 6.0, accent_tint());
    }
    let fg = if !enabled {
        c().dim.gamma_multiply(0.7)
    } else if hot {
        Color32::WHITE
    } else {
        c().text
    };
    let inner = rect.width() - 36.0;
    let side = one_line(ui, right, FontId::monospace(11.0), inner * 0.4);
    let main = one_line(
        ui,
        label,
        FontId::monospace(12.5),
        inner - side.size().x - 12.0,
    );
    let y = rect.center().y;
    let p = ui.painter();
    if checked {
        let at = egui::pos2(rect.left() + 12.0, y);
        p.add(egui::Shape::line(
            vec![
                at + vec2(-4.0, 0.0),
                at + vec2(-1.0, 3.5),
                at + vec2(5.0, -4.0),
            ],
            Stroke::new(1.8_f32, ACCENT),
        ));
    }
    p.galley(
        egui::pos2(rect.left() + 26.0, y - main.size().y / 2.0),
        main,
        fg,
    );
    p.galley(
        egui::pos2(rect.right() - 10.0 - side.size().x, y - side.size().y / 2.0),
        side,
        c().dim,
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Small title above a group of menu rows.
pub fn menu_header(ui: &mut egui::Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter();
    let g = p.layout_no_wrap(text.to_uppercase(), FontId::monospace(10.5), c().dim);
    p.galley(
        egui::pos2(rect.left() + 10.0, rect.bottom() - g.size().y - 4.0),
        g,
        c().dim,
    );
}

pub fn menu_separator(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 11.0), Sense::hover());
    ui.painter().hline(
        rect.x_range().shrink(4.0),
        rect.center().y,
        Stroke::new(1.0_f32, c().line),
    );
}
