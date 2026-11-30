//! Theme and small widgets: cards, pills, toggle switch, segmented control.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Margin, Pos2, Rect, RichText, Sense,
    Stroke, TextStyle, vec2,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0x93, 0x00);
/// The side margin of the right panel.
pub const PANEL_PAD: i8 = 18;
/// Status dots: all is well.
pub const GOOD: Color32 = Color32::from_rgb(0x3f, 0xb9, 0x50);

/// Colors of one theme.
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub input: Color32,
    pub input_hover: Color32,
    pub line: Color32,
    pub text: Color32,
    pub dim: Color32,
    /// An error: a model that does not build, a failed action, an action that loses work.
    pub danger: Color32,
    /// A warning: the work continues, but the user must look at it. It is not the red of an error and
    /// not the orange of the accent.
    pub warning: Color32,
    pub selection: Color32,
    pub glass: Color32,
    /// Viewport gradient, top and bottom.
    pub view: [Color32; 2],
}

const DARK: Palette = Palette {
    bg: Color32::from_rgb(0x0f, 0x11, 0x14),
    panel: Color32::from_rgb(0x15, 0x17, 0x1b),
    card: Color32::from_rgb(0x1c, 0x1f, 0x24),
    input: Color32::from_rgb(0x26, 0x2a, 0x31),
    input_hover: Color32::from_rgb(0x2f, 0x34, 0x3c),
    line: Color32::from_rgb(0x2a, 0x2e, 0x35),
    text: Color32::from_rgb(0xe8, 0xea, 0xed),
    dim: Color32::from_rgb(0x8d, 0x93, 0x9c),
    danger: Color32::from_rgb(0xff, 0x6b, 0x6b),
    warning: Color32::from_rgb(0xf2, 0xcc, 0x4d),
    selection: Color32::from_rgb(0x8a, 0x52, 0x08),
    glass: Color32::from_rgba_premultiplied(0x12, 0x14, 0x17, 215),
    view: [
        Color32::from_rgb(0x26, 0x29, 0x30),
        Color32::from_rgb(0x0e, 0x0f, 0x12),
    ],
};

/// Soft light theme: mid-light greys, no pure white, so it does not glare.
const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xd9, 0xdc, 0xe1),
    panel: Color32::from_rgb(0xe3, 0xe6, 0xea),
    card: Color32::from_rgb(0xed, 0xef, 0xf2),
    input: Color32::from_rgb(0xd6, 0xda, 0xe0),
    input_hover: Color32::from_rgb(0xcc, 0xd1, 0xd8),
    line: Color32::from_rgb(0xcb, 0xd0, 0xd7),
    text: Color32::from_rgb(0x22, 0x26, 0x2c),
    dim: Color32::from_rgb(0x5f, 0x66, 0x70),
    danger: Color32::from_rgb(0xc0, 0x36, 0x36),
    warning: Color32::from_rgb(0x7a, 0x55, 0x00),
    selection: Color32::from_rgb(0xf3, 0xc6, 0x8c),
    glass: Color32::from_rgba_premultiplied(0xd8, 0xdb, 0xe0, 225),
    view: [
        Color32::from_rgb(0xd2, 0xd6, 0xdc),
        Color32::from_rgb(0xa9, 0xb0, 0xba),
    ],
};

static IS_DARK: AtomicBool = AtomicBool::new(true);

pub fn is_dark() -> bool {
    IS_DARK.load(Ordering::Relaxed)
}

thread_local! {
    static FORCE_DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The palette of the current theme (dark inside `dark_scope`).
pub fn c() -> &'static Palette {
    if is_dark() || FORCE_DARK.with(|f| f.get()) {
        &DARK
    } else {
        &LIGHT
    }
}

/// Draws `add` with the dark theme, whatever the app theme is. For the header.
pub fn dark_scope<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.style_mut().visuals = visuals(true);
    FORCE_DARK.with(|f| f.set(true));
    let r = add(ui);
    FORCE_DARK.with(|f| f.set(false));
    r
}

/// Dark-theme colors, for parts that stay dark in both themes.
pub fn dark() -> &'static Palette {
    &DARK
}

/// System UI fonts to try, in order. The egui fonts stay as fallback for symbols.
const FONTS: &[&str] = &[
    "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
    "/usr/share/fonts/opentype/inter/Inter-Regular.otf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/opentype/cantarell/Cantarell-VF.otf",
];

/// Loads the UI font. Call once.
pub fn fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Some(bytes) = FONTS.iter().find_map(|p| std::fs::read(p).ok()) {
        fonts
            .font_data
            .insert("ui".into(), Arc::new(egui::FontData::from_owned(bytes)));
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "ui".into());
    }
    ctx.set_fonts(fonts);
}

/// Applies the dark or light theme.
pub fn apply(ctx: &egui::Context, dark: bool) {
    IS_DARK.store(dark, Ordering::Relaxed);
    ctx.set_theme(if dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.set_visuals(visuals(dark));
    style(ctx);
}

/// Widget colors for one theme.
pub fn visuals(dark: bool) -> egui::Visuals {
    let p = if dark { &DARK } else { &LIGHT };
    let r = |n: u8| CornerRadius::same(n);
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    // The text of 0.8: no hinting and whole pixel glyph positions.
    v.text_options.font_hinting = false;
    v.text_options.subpixel_binning = false;
    v.panel_fill = p.panel;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0_f32, p.line);
    v.window_corner_radius = r(14);
    v.menu_corner_radius = r(10);
    v.window_shadow = egui::Shadow {
        offset: [0, 10],
        blur: 30,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 140 } else { 40 }),
    };
    v.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 120 } else { 35 }),
    };
    v.extreme_bg_color = p.input;
    v.faint_bg_color = p.card;
    v.override_text_color = Some(p.text);
    v.selection.bg_fill = p.selection;
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.hyperlink_color = ACCENT;
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.striped = false;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.card;
    w.noninteractive.weak_bg_fill = p.card;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.noninteractive.corner_radius = r(8);
    for (s, fill) in [
        (&mut w.inactive, p.input),
        (&mut w.hovered, p.input_hover),
        (&mut w.active, p.input_hover),
        (&mut w.open, p.input_hover),
    ] {
        s.bg_fill = fill;
        s.weak_bg_fill = fill;
        s.bg_stroke = Stroke::NONE;
        s.corner_radius = r(8);
        s.expansion = 0.0;
        s.fg_stroke = Stroke::new(1.5_f32, p.text);
    }
    w.inactive.fg_stroke = Stroke::new(
        1.0_f32,
        if dark {
            Color32::from_rgb(0xc8, 0xcc, 0xd2)
        } else {
            Color32::from_rgb(0x3a, 0x40, 0x48)
        },
    );
    w.hovered.bg_stroke = Stroke::new(
        1.0_f32,
        if dark {
            Color32::from_rgb(0x44, 0x4a, 0x54)
        } else {
            Color32::from_rgb(0xc4, 0xc9, 0xd1)
        },
    );
    w.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v
}

fn style(ctx: &egui::Context) {
    ctx.global_style_mut(|s| {
        use FontFamily::{Monospace, Proportional};
        s.text_styles = [
            (TextStyle::Small, FontId::new(12.0, Proportional)),
            (TextStyle::Body, FontId::new(14.5, Proportional)),
            (TextStyle::Button, FontId::new(14.5, Proportional)),
            (TextStyle::Heading, FontId::new(19.0, Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, Monospace)),
        ]
        .into();
        let sp = &mut s.spacing;
        sp.item_spacing = vec2(10.0, 10.0);
        sp.button_padding = vec2(14.0, 7.0);
        sp.interact_size = vec2(40.0, 24.0);
        sp.combo_height = 300.0;
        sp.slider_rail_height = 5.0;
        sp.icon_width = 18.0;
        sp.icon_spacing = 8.0;
        sp.indent = 16.0;
        sp.window_margin = Margin::same(20);
        sp.menu_margin = Margin::same(8);
        sp.scroll = scroll_style();
        s.interaction.tooltip_delay = 0.35;
    });
}

/// Slim scroll bars without a track. The bar is a thin line while the
/// pointer is on the scroll area, and becomes a little wider on the bar.
fn scroll_style() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        bar_width: 6.0,
        floating_width: 2.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        ..egui::style::ScrollStyle::floating()
    }
}

/// Space between a scroll bar and the edge of a panel that has a resize
/// handle or a border at that edge. Set it in `spacing.scroll.bar_outer_margin`.
pub const BAR_INSET: f32 = 6.0;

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

/// The fill of a notice with a warning: the warning color, very light.
pub fn warning_tint() -> Color32 {
    let w = c().warning;
    Color32::from_rgba_unmultiplied(w.r(), w.g(), w.b(), 34)
}

pub fn dim(text: impl Into<String>) -> RichText {
    RichText::new(text).color(c().dim).size(12.5)
}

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

pub fn glass() -> Color32 {
    c().glass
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

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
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

/// Borderless icon-ish button for toolbars.
/// A color with alpha, premultiplied in linear space as in egui 0.31.
/// `Color32::from_rgba_unmultiplied` of egui 0.37 multiplies the gamma
/// values, which gives a fainter tint than version 0.8 had.
fn tint(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    use egui::ecolor::{gamma_u8_from_linear_f32, linear_f32_from_gamma_u8};
    let k = a as f32 / 255.0;
    let c = |v: u8| gamma_u8_from_linear_f32(linear_f32_from_gamma_u8(v) * k);
    Color32::from_rgba_premultiplied(c(r), c(g), c(b), a)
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

/// The CgeoCAD mark, as in packaging/cgeocad.svg without the tile: a cube with a
/// teardrop hole, tip up, in the left face. The teardrop is the hole shape
/// that prints without support (Optimize tab).
pub fn paint_app_mark(p: &egui::Painter, rect: egui::Rect) {
    // The cube in the SVG fills x 26..102 and y 22..106 of a 128 grid.
    let k = rect.height().min(rect.width() * 84.0 / 76.0) / 84.0;
    let at = |x: f32, y: f32| rect.center() + k * vec2(x - 64.0, y - 64.0);
    let top = [
        at(64.0, 22.0),
        at(102.0, 43.0),
        at(64.0, 64.0),
        at(26.0, 43.0),
    ];
    let left = [
        at(26.0, 43.0),
        at(64.0, 64.0),
        at(64.0, 106.0),
        at(26.0, 85.0),
    ];
    p.add(egui::Shape::convex_polygon(
        top.to_vec(),
        ACCENT.gamma_multiply(0.45),
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        left.to_vec(),
        ACCENT,
        Stroke::NONE,
    ));
    // The teardrop: a circle of radius 9 at (45, 74.4) and a tip r·√2 above
    // its center. The shear puts it in the plane of the left face, which
    // falls 21 units over 38.
    let face = |x: f32, y: f32| at(x, y + (x - 45.0) * 21.0 / 38.0);
    let mut drop = vec![face(45.0, 74.4 - 9.0 * std::f32::consts::SQRT_2)];
    const STEPS: usize = 24;
    for i in 0..=STEPS {
        let a = (-45.0 + 270.0 * i as f32 / STEPS as f32).to_radians();
        drop.push(face(45.0 + 9.0 * a.cos(), 74.4 + 9.0 * a.sin()));
    }
    p.add(egui::Shape::convex_polygon(drop, c().bg, Stroke::NONE));
    let s = Stroke::new((6.0 * k).max(1.2), ACCENT);
    let outline = [
        at(64.0, 22.0),
        at(102.0, 43.0),
        at(102.0, 85.0),
        at(64.0, 106.0),
        at(26.0, 85.0),
        at(26.0, 43.0),
    ];
    p.add(egui::Shape::closed_line(outline.to_vec(), s));
    p.line(vec![at(26.0, 43.0), at(64.0, 64.0), at(102.0, 43.0)], s);
    p.line_segment([at(64.0, 64.0), at(64.0, 106.0)], s);
}

/// Line icons for `icon_button` and `strip_tab`.
#[derive(Clone, Copy)]
pub enum Icon {
    /// A floppy disk.
    Save,
    /// A gear: more actions.
    Gear,
    /// An arrow that turns back.
    Reset,
    /// Two chevrons that point to each other.
    Collapse,
    /// Two chevrons that point away from each other.
    Expand,
    /// A box cut in two, with a dashed cut line: the split of a part.
    Split,
    /// A cube: the Model tab.
    Cube,
    /// A print nozzle above the bed: the Optimize tab.
    Nozzle,
    /// A camera: the Render tab.
    Camera,
    /// A prompt in a box: the OpenSCAD console.
    Console,
    /// A folder: the Project tab.
    Folder,
    /// Three sliders: the Parameters tab.
    Sliders,
    /// Three rows with a dot: the Parts list tab.
    List,
    /// A check mark in a circle: the Checks tab.
    Check,
    /// The section of an angle with two holes. Plugin icon `angle`.
    Angle,
    /// A sheet with cut lines. Plugin icon `sheet`.
    Sheet,
    /// A price tag. Plugin icon `tag`.
    Tag,
    /// A mushroom cap on a stem: a shape that a step changed. Plugin icon `sculpt`.
    Sculpt,
    /// Two sheets, one behind the other: copy.
    Copy,
    /// An eye: the thing shows.
    Eye,
    /// An eye with a line through it: the thing does not show.
    EyeOff,
    /// An electrical plug: the MCP server.
    Plug,
    /// A shield with a check mark: the privacy settings.
    Shield,
    /// Three squares and a fourth one that is turned: the plugins.
    Blocks,
    /// One letter: a plugin tab without a known icon.
    Letter(char),
}

impl Icon {
    /// The icons that a plugin tab can name in its manifest.
    pub fn named(name: &str) -> Option<Icon> {
        match name {
            "angle" => Some(Icon::Angle),
            "sheet" => Some(Icon::Sheet),
            "tag" => Some(Icon::Tag),
            "sculpt" => Some(Icon::Sculpt),
            _ => None,
        }
    }
}

/// Draws `icon` on a 16 × 16 grid around `center`.
fn paint_icon(p: &egui::Painter, icon: Icon, center: Pos2, color: Color32) {
    paint_icon_scaled(p, icon, center, color, 1.0);
}

/// Draws `icon` on a 16 × 16 grid around `center`, scaled by `k`.
fn paint_icon_scaled(p: &egui::Painter, icon: Icon, center: Pos2, color: Color32, k: f32) {
    let o = center - vec2(8.0, 8.0) * k;
    let at = |x: f32, y: f32| o + vec2(x, y) * k;
    let pts = |xy: &[(f32, f32)]| xy.iter().map(|&(x, y)| at(x, y)).collect::<Vec<_>>();
    let s = Stroke::new(1.5_f32.max(1.25 * k), color);
    let line = |xy: &[(f32, f32)]| {
        p.add(egui::Shape::line(pts(xy), s));
    };
    let closed = |xy: &[(f32, f32)]| {
        p.add(egui::Shape::closed_line(pts(xy), s));
    };
    match icon {
        Icon::Save => {
            closed(&[
                (2.25, 2.25),
                (11.0, 2.25),
                (13.75, 5.0),
                (13.75, 13.75),
                (2.25, 13.75),
            ]);
            line(&[(5.0, 2.25), (5.0, 5.75), (10.0, 5.75), (10.0, 2.25)]);
            line(&[(4.75, 13.75), (4.75, 9.5), (11.25, 9.5), (11.25, 13.75)]);
        }
        Icon::Gear => {
            // Six teeth: each tooth has two points on the outer circle and
            // two on the inner circle.
            let mut outline = Vec::new();
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::FRAC_PI_3;
                for (r, da) in [(5.0, -0.36), (7.0, -0.2), (7.0, 0.2), (5.0, 0.36)] {
                    let t: f32 = a + da;
                    outline.push(center + vec2(t.cos(), t.sin()) * r * k);
                }
            }
            p.add(egui::Shape::closed_line(outline, s));
            p.circle_stroke(center, 2.2 * k, s);
        }
        Icon::Reset => {
            // Three quarters of a circle from the top, clockwise, and an
            // arrow head at the top that points back.
            let c = center + vec2(0.0, 0.5) * k;
            let arc: Vec<Pos2> = (0..=18)
                .map(|i| {
                    let t =
                        -std::f32::consts::FRAC_PI_2 + i as f32 / 18.0 * 1.5 * std::f32::consts::PI;
                    c + vec2(t.cos(), t.sin()) * 5.25 * k
                })
                .collect();
            p.add(egui::Shape::line(arc, s));
            line(&[(9.75, 1.0), (7.25, 3.25), (9.75, 5.5)]);
        }
        Icon::Collapse => {
            line(&[(4.0, 2.5), (8.0, 6.0), (12.0, 2.5)]);
            line(&[(4.0, 13.5), (8.0, 10.0), (12.0, 13.5)]);
        }
        Icon::Expand => {
            line(&[(4.0, 6.0), (8.0, 2.5), (12.0, 6.0)]);
            line(&[(4.0, 10.0), (8.0, 13.5), (12.0, 10.0)]);
        }
        Icon::Split => {
            closed(&[(1.75, 4.25), (6.25, 4.25), (6.25, 11.75), (1.75, 11.75)]);
            closed(&[(9.75, 4.25), (14.25, 4.25), (14.25, 11.75), (9.75, 11.75)]);
            line(&[(8.0, 1.0), (8.0, 3.0)]);
            line(&[(8.0, 7.0), (8.0, 9.0)]);
            line(&[(8.0, 13.0), (8.0, 15.0)]);
        }
        Icon::Cube => {
            closed(&[
                (8.0, 1.5),
                (14.0, 4.75),
                (14.0, 11.25),
                (8.0, 14.5),
                (2.0, 11.25),
                (2.0, 4.75),
            ]);
            line(&[(2.0, 4.75), (8.0, 8.0), (14.0, 4.75)]);
            line(&[(8.0, 8.0), (8.0, 14.5)]);
        }
        Icon::Nozzle => {
            closed(&[(4.0, 1.75), (12.0, 1.75), (12.0, 5.0), (4.0, 5.0)]);
            closed(&[(5.75, 5.0), (10.25, 5.0), (8.75, 8.5), (7.25, 8.5)]);
            line(&[(3.5, 11.25), (8.0, 11.25)]);
            line(&[(1.5, 14.25), (14.5, 14.25)]);
        }
        Icon::Camera => {
            closed(&[
                (1.75, 4.75),
                (5.0, 4.75),
                (6.25, 2.75),
                (9.75, 2.75),
                (11.0, 4.75),
                (14.25, 4.75),
                (14.25, 13.25),
                (1.75, 13.25),
            ]);
            p.circle_stroke(at(8.0, 8.75), 2.6 * k, s);
        }
        Icon::Console => {
            closed(&[(1.75, 2.75), (14.25, 2.75), (14.25, 13.25), (1.75, 13.25)]);
            line(&[(4.5, 6.0), (6.75, 8.0), (4.5, 10.0)]);
            line(&[(8.25, 10.0), (11.5, 10.0)]);
        }
        Icon::Folder => {
            closed(&[
                (1.75, 2.75),
                (6.0, 2.75),
                (7.5, 4.5),
                (14.25, 4.5),
                (14.25, 13.25),
                (1.75, 13.25),
            ]);
            line(&[(1.75, 6.75), (14.25, 6.75)]);
        }
        Icon::Sliders => {
            // Each track has a gap at its knob.
            for (y, x) in [(3.25, 10.5), (8.0, 5.5), (12.75, 10.5)] {
                line(&[(1.75, y), (x - 2.0, y)]);
                line(&[(x + 2.0, y), (14.25, y)]);
                p.circle_stroke(at(x, y), 2.0 * k, s);
            }
        }
        Icon::List => {
            for y in [3.75, 8.0, 12.25] {
                p.circle_filled(at(2.75, y), 1.1 * k, color);
                line(&[(5.75, y), (14.25, y)]);
            }
        }
        Icon::Check => {
            p.circle_stroke(center, 6.25 * k, s);
            line(&[(5.0, 8.25), (7.25, 10.5), (11.25, 5.75)]);
        }
        Icon::Angle => {
            closed(&[
                (2.0, 1.75),
                (6.0, 1.75),
                (6.0, 10.0),
                (14.25, 10.0),
                (14.25, 14.25),
                (2.0, 14.25),
            ]);
            p.circle_filled(at(4.0, 5.5), 0.9 * k, color);
            p.circle_filled(at(10.5, 12.1), 0.9 * k, color);
        }
        Icon::Sculpt => {
            // The cap: an arc over a line that hangs down at its ends, then the stem.
            let mut cap: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    (1.75 + 12.5 * t, 9.5 - 7.25 * (std::f32::consts::PI * t).sin())
                })
                .collect();
            cap.extend([(13.0, 9.5), (8.0, 8.25), (3.0, 9.5)]);
            closed(&cap);
            line(&[(6.25, 8.75), (6.0, 14.25), (10.0, 14.25), (9.75, 8.75)]);
        }
        Icon::Sheet => {
            closed(&[(1.75, 3.25), (14.25, 3.25), (14.25, 12.75), (1.75, 12.75)]);
            line(&[(8.0, 3.25), (8.0, 12.75)]);
            line(&[(8.0, 8.0), (14.25, 8.0)]);
        }
        Icon::Tag => {
            closed(&[
                (2.0, 9.0),
                (9.0, 2.0),
                (14.0, 2.0),
                (14.0, 7.0),
                (7.0, 14.0),
            ]);
            p.circle_stroke(at(11.25, 4.75), 1.1 * k, s);
        }
        Icon::Copy => {
            closed(&[(5.75, 5.75), (13.25, 5.75), (13.25, 13.75), (5.75, 13.75)]);
            line(&[(10.25, 3.25), (10.25, 2.25), (2.75, 2.25), (2.75, 10.25), (3.5, 10.25)]);
        }
        Icon::Eye | Icon::EyeOff => {
            // Two arcs from corner to corner, and the pupil.
            let lid = |up: f32| -> Vec<Pos2> {
                (0..=12)
                    .map(|i| {
                        let t = i as f32 / 12.0;
                        let x = 1.5 + 13.0 * t;
                        let y = 8.0 + up * 9.0 * t * (1.0 - t) * 2.0;
                        at(x, y)
                    })
                    .collect()
            };
            p.add(egui::Shape::line(lid(-1.0), s));
            p.add(egui::Shape::line(lid(1.0), s));
            p.circle_stroke(center, 2.0 * k, s);
            if matches!(icon, Icon::EyeOff) {
                line(&[(3.0, 13.5), (13.0, 2.5)]);
            }
        }
        Icon::Plug => {
            line(&[(5.75, 1.5), (5.75, 4.5)]);
            line(&[(10.25, 1.5), (10.25, 4.5)]);
            closed(&[
                (3.25, 4.5),
                (12.75, 4.5),
                (12.75, 7.25),
                (10.0, 10.5),
                (6.0, 10.5),
                (3.25, 7.25),
            ]);
            line(&[(8.0, 10.5), (8.0, 14.5)]);
        }
        Icon::Shield => {
            closed(&[
                (8.0, 1.5),
                (13.5, 3.5),
                (13.25, 8.0),
                (11.5, 11.5),
                (8.0, 14.5),
                (4.5, 11.5),
                (2.75, 8.0),
                (2.5, 3.5),
            ]);
            line(&[(5.5, 8.0), (7.25, 9.75), (10.5, 6.25)]);
        }
        Icon::Blocks => {
            closed(&[(2.0, 2.0), (7.0, 2.0), (7.0, 7.0), (2.0, 7.0)]);
            closed(&[(2.0, 9.0), (7.0, 9.0), (7.0, 14.0), (2.0, 14.0)]);
            closed(&[(9.0, 9.0), (14.0, 9.0), (14.0, 14.0), (9.0, 14.0)]);
            closed(&[(11.5, 1.25), (14.75, 4.5), (11.5, 7.75), (8.25, 4.5)]);
        }
        Icon::Letter(ch) => {
            p.text(
                center,
                Align2::CENTER_CENTER,
                ch,
                FontId::proportional(15.0 * k),
                color,
            );
        }
    }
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

/// The small info icon: an "i" in a circle, brighter on hover.
fn paint_info(p: &egui::Painter, center: Pos2, hovered: bool) {
    let color = if hovered { c().text } else { c().dim };
    p.circle_stroke(center, 6.5, Stroke::new(1.2_f32, color));
    p.text(
        center + vec2(0.0, 0.5),
        Align2::CENTER_CENTER,
        "i",
        FontId::proportional(10.0),
        color,
    );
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
    let height = if label.is_some() { STRIP_TAB_NAMES } else { side };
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

fn accent_tint() -> Color32 {
    tint(0xff, 0x93, 0x00, 42)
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
    p.galley(egui::pos2(x, rect.center().y - name.size().y + 1.0), name, fg);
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

#[cfg(all(test, feature = "suite"))]
#[path = "../suite/inline/src/ui.rs"]
mod tests;
