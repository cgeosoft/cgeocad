//! Interactive controls: pills, switches, segmented controls, sliders, buttons, and tabs.

use super::icons::{Icon, paint_icon, paint_info};
use super::theme::{ACCENT, accent_tint, c, lerp_color, tint};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke, vec2,
};

/// Text on a rounded translucent background, drawn straight on a painter.
pub fn pill(
    painter: &egui::Painter,
    anchor: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    fg: Color32,
    bg: Color32,
) -> Rect {
    let galley = painter.layout_no_wrap(text.to_owned(), font, fg);
    let pad = vec2(14.0, 9.0);
    let rect = align.anchor_size(anchor, galley.size() + pad * 2.0);
    painter.rect_filled(rect, 10.0, bg);
    painter.galley(rect.min + pad, galley, fg);
    rect
}

/// iOS-style switch.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let size = vec2(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let off = if resp.hovered() {
        c().input_hover
    } else {
        c().input
    };
    let fill = lerp_color(off, ACCENT, t);
    let p = ui.painter();
    p.rect_filled(rect, 11.0, fill);
    let x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    p.circle_filled(egui::pos2(x, rect.center().y), 8.0, Color32::WHITE);
    resp
}

/// A row of options in one rounded track; returns true when the value changed.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(c().input)
        .corner_radius(10)
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // Narrower options when the row does not fit.
            let n = options.len().max(1) as f32;
            let w = ((ui.available_width() - 2.0 * (n - 1.0)) / n).min(76.0);
            ui.horizontal(|ui| {
                for (v, label) in options {
                    let sel = *value == *v;
                    let text =
                        RichText::new(*label).color(if sel { Color32::BLACK } else { c().dim });
                    let b = egui::Button::new(text)
                        .fill(if sel { ACCENT } else { Color32::TRANSPARENT })
                        .corner_radius(8)
                        .min_size(vec2(w, 28.0));
                    if ui.add(b).clicked() && !sel {
                        *value = *v;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Vertical slider for `0..count`, drawn centred in `rect`. Bottom is 0.
/// Drag or click to set; the mouse wheel over it steps one value.
pub fn vertical_slider(ui: &mut egui::Ui, rect: Rect, value: usize, count: usize) -> usize {
    let max = count.saturating_sub(1);
    let mut value = value.min(max);
    let resp = ui.interact(rect, ui.scope_id().with("vslider"), Sense::click_and_drag());
    let track = rect.shrink2(vec2(0.0, 10.0));
    if let Some(p) = resp
        .interact_pointer_pos()
        .filter(|_| resp.is_pointer_button_down_on())
    {
        let t = ((track.bottom() - p.y) / track.height()).clamp(0.0, 1.0);
        value = (t * max as f32).round() as usize;
    }
    if resp.hovered() {
        let wheel: f32 = ui.input(|i| {
            (i.events.iter())
                .map(|e| match e {
                    egui::Event::MouseWheel { delta, .. } => delta.y,
                    _ => 0.0,
                })
                .sum()
        });
        if wheel > 0.0 {
            value = (value + 1).min(max);
        } else if wheel < 0.0 {
            value = value.saturating_sub(1);
        }
    }
    let x = rect.center().x;
    let t = if max == 0 {
        1.0
    } else {
        value as f32 / max as f32
    };
    let y = track.bottom() - t * track.height();
    let p = ui.painter();
    p.rect_filled(
        Rect::from_min_max(
            egui::pos2(x - 3.0, track.top()),
            egui::pos2(x + 3.0, track.bottom()),
        ),
        3.0,
        c().input,
    );
    p.rect_filled(
        Rect::from_min_max(egui::pos2(x - 3.0, y), egui::pos2(x + 3.0, track.bottom())),
        3.0,
        ACCENT,
    );
    let active = resp.hovered() || resp.dragged();
    p.circle_filled(
        egui::pos2(x, y),
        if active { 10.0 } else { 9.0 },
        Color32::WHITE,
    );
    p.circle_stroke(egui::pos2(x, y), 9.0, Stroke::new(2.0_f32, ACCENT));
    value
}

/// Filled accent button.
pub fn primary(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(Color32::BLACK))
        .fill(ACCENT)
        .corner_radius(8)
}

/// A button group: a wide accent button and a narrow accent button with
/// an arrow up, for a menu that opens above it. Returns (main, arrow).
pub fn split_button(
    ui: &mut egui::Ui,
    text: &str,
    main_enabled: bool,
    menu_enabled: bool,
) -> (egui::Response, egui::Response) {
    const H: f32 = 34.0;
    const ARROW_W: f32 = 38.0;
    const GAP: f32 = 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        let main_w = (ui.available_width() - ARROW_W - GAP).max(40.0);
        let main = ui.add_enabled(
            main_enabled,
            egui::Button::new(RichText::new(text.to_string()).color(Color32::BLACK))
                .fill(ACCENT)
                .corner_radius(egui::CornerRadius {
                    nw: 8,
                    sw: 8,
                    ne: 2,
                    se: 2,
                })
                .min_size(vec2(main_w, H)),
        );
        let arrow = ui.add_enabled(
            menu_enabled,
            egui::Button::new("")
                .fill(ACCENT)
                .corner_radius(egui::CornerRadius {
                    nw: 2,
                    sw: 2,
                    ne: 8,
                    se: 8,
                })
                .min_size(vec2(ARROW_W, H)),
        );
        let c = arrow.rect.center();
        let color = if menu_enabled {
            Color32::BLACK
        } else {
            Color32::from_black_alpha(100)
        };
        ui.painter().add(egui::Shape::line(
            vec![c + vec2(-5.0, 2.5), c + vec2(0.0, -2.5), c + vec2(5.0, 2.5)],
            Stroke::new(1.8_f32, color),
        ));
        (main, arrow)
    })
    .inner
}

/// A button for an action that removes work and has no way back: a filled
/// shape in the danger color. Use it for the last step of such an action,
/// after a question.
pub fn danger(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(Color32::BLACK))
        .fill(c().danger)
        .corner_radius(8)
}

/// A button for an action that is not the main action of its place: a
/// filled shape in the color of the fields, so that it reads as a button.
/// The main action of a card, a bar or a window uses `primary`.
pub fn secondary(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(c().text))
        .fill(c().input)
        .corner_radius(8)
}

/// A button without a shape: only its text, with the accent color when it
/// is `active`. Use it only in a group of buttons that has a shape of its
/// own, as the glass bars in the 3D view. A button alone uses `secondary`
/// or `primary`: text without a shape does not read as a button.
pub fn ghost(text: &str, active: bool) -> egui::Button<'static> {
    let color = if active { ACCENT } else { c().text };
    egui::Button::new(RichText::new(text.to_string()).color(color))
        .fill(if active {
            tint(0xff, 0x93, 0x00, 28)
        } else {
            Color32::TRANSPARENT
        })
        .corner_radius(8)
}

/// Full-width row of classic tabs; returns true when the value changed. Each
/// option has a value, a label and the index (in characters) of the letter
/// of its key. The tooltip shows that key. The selected tab has
/// the panel color and no bottom edge, so it joins the panel below it. Put
/// the row in a strip with the `bg` color, with no bottom margin.
pub fn tabs<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str, Option<usize>)],
) -> bool {
    const GAP: f32 = 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let n = options.len() as f32;
    let w = (rect.width() - GAP * (n - 1.0)) / n;
    let line = Stroke::new(1.0_f32, c().line);
    let base = rect.bottom() - 0.5;
    // The line below the tabs goes to the edges of the strip.
    ui.painter().hline(ui.clip_rect().x_range(), base, line);
    let top = CornerRadius {
        nw: 8,
        ne: 8,
        sw: 0,
        se: 0,
    };
    let mut changed = false;
    for (i, (v, label, key)) in options.iter().enumerate() {
        let cell = Rect::from_min_size(
            rect.min + vec2((w + GAP) * i as f32, 0.0),
            vec2(w, rect.height()),
        );
        let resp = ui.interact(cell, ui.scope_id().with(("tab", i)), Sense::click());
        let sel = *value == *v;
        if resp.clicked() && !sel {
            *value = *v;
            changed = true;
        }
        let p = ui.painter();
        if sel {
            // The accent fills the tab, and the face covers all but a band
            // at the top, so the band follows the round corners.
            p.rect_filled(cell, top, ACCENT);
            let face = Rect::from_min_max(
                egui::pos2(cell.left(), cell.top() + 2.5),
                egui::pos2(cell.right(), cell.bottom() + 1.0),
            );
            p.rect_filled(face, top, c().panel);
            let sides = (cell.top() + 8.0)..=base;
            p.vline(cell.left() + 0.5, sides.clone(), line);
            p.vline(cell.right() - 0.5, sides, line);
        } else {
            let t = if resp.hovered() { 0.85 } else { 0.45 };
            let cell = cell.with_min_y(cell.top() + 3.0);
            let fill = c().bg.lerp_to_gamma(c().input, t);
            p.rect_filled(cell.with_max_y(cell.bottom() - 1.0), top, fill);
        }
        let fg = if sel || resp.hovered() {
            c().text
        } else {
            c().dim
        };
        let font = FontId::proportional(14.5);
        let galley = ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), font, fg));
        let center = cell.center() + vec2(0.0, if sel { 0.0 } else { 1.5 });
        ui.painter()
            .galley(center - galley.size() / 2.0, galley, fg);
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if let Some(k) = key.and_then(|k| label.chars().nth(k)) {
            resp.on_hover_text(format!("Key {}", k.to_ascii_uppercase()));
        }
    }
    changed
}

/// Background and foreground of a filled button in its current state.
fn button_colors(ui: &egui::Ui, resp: &egui::Response, active: bool) -> (Color32, Color32) {
    let enabled = ui.is_enabled();
    let fill = if active {
        accent_tint()
    } else if enabled && resp.hovered() {
        c().input_hover
    } else {
        c().input
    };
    let fg = if !enabled {
        c().dim.gamma_multiply(0.6)
    } else if active {
        ACCENT
    } else {
        c().text
    };
    (fill, fg)
}

/// The small info icon of `fold_header` as a button, for example after the
/// name of a row.
pub fn info_button(ui: &mut egui::Ui) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    if ui.is_rect_visible(rect) {
        paint_info(ui.painter(), rect.center(), resp.hovered());
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Filled square button with a line icon. `active` shows it in the accent
/// color.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, size: f32, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let (fill, fg) = button_colors(ui, &resp, active);
        let p = ui.painter();
        p.rect_filled(rect, 8.0, fill);
        paint_icon(p, icon, rect.center(), fg);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
