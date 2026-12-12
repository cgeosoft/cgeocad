//! Surface containers: cards, scroll areas with edge shadows, fold headers, and glass groups.

use super::controls::{icon_button, pill};
use super::icons::{Icon, paint_info};
use super::nav::one_line;
use super::theme::{ACCENT, c, dim, glass, is_dark, tint};
use eframe::egui::{self, Align2, Color32, FontId, Margin, Rect, RichText, Sense, Stroke, vec2};

/// Space at the right of the content of a scroll area for the scroll bar.
const BAR_ROOM: i8 = 8;

/// Content of a scroll area that has no side padding: the content stops
/// before the scroll bar, so the bar does not cover it.
pub fn bar_room<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::NONE
        .inner_margin(Margin {
            right: BAR_ROOM,
            ..Margin::ZERO
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Rounded surface with padding.
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(c().card)
        .corner_radius(12)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Full-width row of height `h` with right-to-left centered alignment.
pub fn row_rtl<R>(ui: &mut egui::Ui, h: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let row = vec2(ui.available_width(), h);
    ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), add)
        .inner
}

/// Standard modal/dialog footer row with padded action buttons aligned right.
pub fn dialog_buttons<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    row_rtl(ui, 34.0, |ui| {
        ui.spacing_mut().button_padding = vec2(16.0, 7.0);
        add(ui)
    })
}

/// Accent-dot bullet item with wrapped text.
pub fn bullet(ui: &mut egui::Ui, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(12.0, 16.0), Sense::hover());
        ui.painter()
            .circle_filled(egui::pos2(rect.left() + 3.0, rect.center().y), 2.5, ACCENT);
        ui.add(egui::Label::new(text).wrap());
    });
}

/// A vertical scroll area that fills the space left. The content gets
/// `pad` on the left, the right and the bottom, so the scroll bar is in the
/// padding at the edge of the panel, not on the content. A soft shadow
/// shows at the top or the bottom when more content is above or below.
pub fn scroll<R>(ui: &mut egui::Ui, pad: i8, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let out = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // The bottom margin keeps the last card off the edge of the panel.
            egui::Frame::NONE
                .inner_margin(Margin {
                    left: pad,
                    right: pad,
                    top: 0,
                    bottom: pad,
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    add(ui)
                })
                .inner
        });
    let view = out.inner_rect;
    let top = out.state.clamped_offset().y;
    let below = out.content_size.y - view.height() - top;
    edge_shadow(ui, view, true, (top / 24.0).clamp(0.0, 1.0));
    edge_shadow(ui, view, false, (below / 24.0).clamp(0.0, 1.0));
    out.inner
}

/// A shadow at the top or the bottom edge of `rect`. `strength` from 0 to
/// 1 fades it in as the content scrolls.
fn edge_shadow(ui: &egui::Ui, rect: Rect, top: bool, strength: f32) {
    if strength <= 0.0 {
        return;
    }
    const HEIGHT: f32 = 14.0;
    let alpha = if is_dark() { 110.0 } else { 45.0 };
    let dark = Color32::from_black_alpha((alpha * strength) as u8);
    let clear = Color32::TRANSPARENT;
    let (y0, y1) = if top {
        (rect.top(), rect.top() + HEIGHT)
    } else {
        (rect.bottom(), rect.bottom() - HEIGHT)
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(egui::pos2(rect.left(), y0), dark);
    mesh.colored_vertex(egui::pos2(rect.right(), y0), dark);
    mesh.colored_vertex(egui::pos2(rect.right(), y1), clear);
    mesh.colored_vertex(egui::pos2(rect.left(), y1), clear);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// A shadow at the left or the right edge of `rect`, for content that
/// scrolls to the side. `strength` from 0 to 1 fades it in.
pub fn side_shadow(ui: &egui::Ui, rect: Rect, left: bool, strength: f32) {
    if strength <= 0.0 {
        return;
    }
    const WIDTH: f32 = 18.0;
    let alpha = if is_dark() { 140.0 } else { 55.0 };
    let dark = Color32::from_black_alpha((alpha * strength) as u8);
    let clear = Color32::TRANSPARENT;
    let (x0, x1) = if left {
        (rect.left(), rect.left() + WIDTH)
    } else {
        (rect.right(), rect.right() - WIDTH)
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(egui::pos2(x0, rect.top()), dark);
    mesh.colored_vertex(egui::pos2(x0, rect.bottom()), dark);
    mesh.colored_vertex(egui::pos2(x1, rect.bottom()), clear);
    mesh.colored_vertex(egui::pos2(x1, rect.top()), clear);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// Small upper-case section title.
pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(11.5)
            .color(c().dim)
            .extra_letter_spacing(1.2),
    );
}

/// Clickable group title with a chevron and a count of edited values.
/// `plugins` are the names of the plugins that use the values of the
/// group. Each name shows in a small label after the title.
pub fn group_header(
    ui: &mut egui::Ui,
    title: &str,
    open: bool,
    edited: usize,
    plugins: &[String],
) -> egui::Response {
    let (rect, resp, title_w) = fold_row(ui, title, open);
    let mut right = rect.right() - 26.0;
    if edited > 0 {
        let r = pill(
            ui.painter(),
            egui::pos2(right, rect.center().y),
            Align2::RIGHT_CENTER,
            &format!("{edited} edited"),
            FontId::proportional(11.0),
            ACCENT,
            tint(0xff, 0x93, 0x00, 30),
        );
        right = r.left() - 6.0;
    }
    let pad = vec2(6.0, 2.0);
    let mut x = rect.left() + title_w + 8.0;
    for (i, name) in plugins.iter().enumerate() {
        let max = right - x - pad.x * 2.0;
        if max < 24.0 {
            break;
        }
        let galley = one_line(ui, name, FontId::proportional(10.5), max);
        let size = galley.size() + pad * 2.0;
        let tag = Rect::from_min_size(egui::pos2(x, rect.center().y - size.y / 2.0), size);
        let p = ui.painter();
        p.rect_filled(tag, 5.0, c().input);
        p.galley(tag.min + pad, galley, c().dim);
        ui.interact(tag, resp.id.with(("plugin", i)), Sense::hover())
            .on_hover_text(format!("The plugin {name} uses these values"));
        x = tag.right() + 4.0;
    }
    resp
}

/// Clickable card title with a chevron, as `group_header`, and a short
/// dim `note` at the right, for example a value of a closed card. When
/// `info` is not empty, an info icon after the title shows it on hover.
pub fn fold_header(
    ui: &mut egui::Ui,
    title: &str,
    open: bool,
    note: &str,
    info: &str,
) -> egui::Response {
    fold_header_doc(ui, title, open, note, info, false).0
}

/// `fold_header` for a card with a page in the documentation (`doc`): the
/// tooltip of the info icon tells that a click opens the page. Gives the
/// response of the header, and true when the user clicked the info icon.
pub fn fold_header_doc(
    ui: &mut egui::Ui,
    title: &str,
    open: bool,
    note: &str,
    info: &str,
    doc: bool,
) -> (egui::Response, bool) {
    let (rect, resp, mut title_w) = fold_row(ui, title, open);
    let mut clicked = false;
    if !info.is_empty() {
        let center = egui::pos2(rect.left() + title_w + 13.0, rect.center().y);
        let hit = Rect::from_center_size(center, vec2(20.0, 20.0));
        // Click sense, so that a click on the icon does not fold the card.
        let mut icon = ui.interact(hit, resp.id.with("info"), Sense::click());
        paint_info(ui.painter(), center, icon.hovered());
        if doc {
            icon = icon.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        clicked = doc && icon.clicked();
        icon.on_hover_ui(|ui| {
            ui.set_max_width(260.0);
            ui.label(info);
            if doc {
                ui.label(dim("Click to open the documentation of this card."));
            }
        });
        title_w += 26.0;
    }
    if !note.is_empty() {
        let max = (rect.width() - title_w - 34.0).max(0.0);
        let galley = one_line(ui, note, FontId::proportional(12.5), max);
        let at = egui::pos2(
            rect.right() - 22.0 - galley.size().x,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(at, galley, c().dim);
    }
    (resp, clicked)
}

/// The header of a side panel: the name of the open tab, and at the right
/// a button that closes all cards of the tab (`any_open` true) or opens
/// them (false). No button when `any_open` is `None`. Returns true on a
/// click of the button.
pub fn panel_header(ui: &mut egui::Ui, title: &str, any_open: Option<bool>) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.set_min_height(26.0);
        ui.label(RichText::new(title).size(16.0).strong().color(c().text));
        let Some(open) = any_open else { return };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (icon, hover) = if open {
                (Icon::Collapse, "Close all cards")
            } else {
                (Icon::Expand, "Open all cards")
            };
            clicked = icon_button(ui, icon, 26.0, false)
                .on_hover_text(hover)
                .clicked();
        });
    });
    ui.add_space(8.0);
    clicked
}

/// A row with an upper-case title and a chevron: down when open, right
/// when closed. Returns the row, its response and the title width.
fn fold_row(ui: &mut egui::Ui, title: &str, open: bool) -> (Rect, egui::Response, f32) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::click());
    let p = ui.painter();
    let color = if resp.hovered() { c().text } else { c().dim };
    let galley = p.layout_no_wrap(title.to_uppercase(), FontId::proportional(11.5), color);
    let title_w = galley.size().x;
    p.galley(
        egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    // Chevron: down when open, right when closed.
    let c = egui::pos2(rect.right() - 8.0, rect.center().y);
    let pts = if open {
        vec![
            c + vec2(-5.0, -2.5),
            c + vec2(0.0, 2.5),
            c + vec2(5.0, -2.5),
        ]
    } else {
        vec![
            c + vec2(-2.5, -5.0),
            c + vec2(2.5, 0.0),
            c + vec2(-2.5, 5.0),
        ]
    };
    p.add(egui::Shape::line(pts, Stroke::new(1.6_f32, color)));
    (
        rect,
        resp.on_hover_cursor(egui::CursorIcon::PointingHand),
        title_w,
    )
}

/// A row of buttons on glass, as in the bars at the bottom of the 3D view.
pub fn glass_group<R>(
    ui: &mut egui::Ui,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    egui::Frame::NONE
        .fill(glass())
        .corner_radius(10)
        .inner_margin(Margin::same(4))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding = vec2(8.0, 5.0);
            ui.horizontal(add).inner
        })
}
