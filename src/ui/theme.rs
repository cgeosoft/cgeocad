//! Dark and light color palettes, fonts, and egui visual styles.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, TextStyle, vec2,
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

pub(super) const DARK: Palette = Palette {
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
pub(super) const LIGHT: Palette = Palette {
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

/// The fill of a notice with a warning: the warning color, very light.
pub fn warning_tint() -> Color32 {
    let w = c().warning;
    Color32::from_rgba_unmultiplied(w.r(), w.g(), w.b(), 34)
}

pub fn dim(text: impl Into<String>) -> RichText {
    RichText::new(text).color(c().dim).size(12.5)
}

pub fn glass() -> Color32 {
    c().glass
}

pub(super) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// A color with alpha, premultiplied in linear space as in egui 0.31.
/// `Color32::from_rgba_unmultiplied` of egui 0.37 multiplies the gamma
/// values, which gives a fainter tint than version 0.8 had.
pub(super) fn tint(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    use egui::ecolor::{gamma_u8_from_linear_f32, linear_f32_from_gamma_u8};
    let k = a as f32 / 255.0;
    let c = |v: u8| gamma_u8_from_linear_f32(linear_f32_from_gamma_u8(v) * k);
    Color32::from_rgba_premultiplied(c(r), c(g), c(b), a)
}

pub(super) fn accent_tint() -> Color32 {
    tint(0xff, 0x93, 0x00, 42)
}
