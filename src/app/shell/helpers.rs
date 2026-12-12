//! Shared panel, card, numeric input, color swatch, and formatting helpers.

use crate::app::*;

pub(crate) const SWATCHES: [(&str, [u8; 3]); 8] = [
    ("Orange", [0xff, 0x93, 0x00]),
    ("CgeoFab", [0xeb, 0x6f, 0x40]),
    ("Grey", [0x8d, 0x93, 0x9c]),
    ("Black", [0x26, 0x27, 0x2a]),
    ("White", [0xee, 0xee, 0xec]),
    ("Red", [0xc8, 0x2a, 0x2a]),
    ("Blue", [0x1f, 0x5f, 0xc8]),
    ("Green", [0x2e, 0x9e, 0x52]),
];

impl App {
    /// True when the user closed the right panel card `name`.
    pub(crate) fn card_closed(&self, name: &str) -> bool {
        self.cfg.closed_cards.contains(name)
    }

    /// The header of the right panel card `name`. A click opens or closes
    /// the card, and the config file keeps the choice for all models.
    /// `note` shows in the header while the card is closed. Returns true
    /// when the card is open.
    pub(crate) fn card_head(&mut self, ui: &mut egui::Ui, name: &str, note: &str) -> bool {
        self.card_head_info(ui, name, note, "")
    }

    /// `card_head` with an info icon after the name. The icon shows `info`
    /// on hover.
    pub(crate) fn card_head_info(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        note: &str,
        info: &str,
    ) -> bool {
        self.card_fold(ui, name, name, note, info, false)
    }

    /// Closes (`closed`) or opens the cards `names` and saves the choice.
    pub(crate) fn set_cards_closed(&mut self, names: &[&str], closed: bool) {
        for n in names {
            if closed {
                self.cfg.closed_cards.insert(n.to_string());
            } else {
                self.cfg.closed_cards.remove(*n);
            }
        }
        if let Some(edit) = &mut self.cfg_edit {
            edit.closed_cards = self.cfg.closed_cards.clone();
        }
        if let Err(e) = self.cfg.save() {
            self.toast = Some((format!("Cannot save settings: {e}"), Instant::now()));
        }
    }
}

/// Section title on the left, a colored dot and a short state on the right.
pub(crate) fn card_header(ui: &mut egui::Ui, title: &str, color: Color32, state: &str) {
    let row = Vec2::new(ui.available_width(), 18.0);
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, rtl, |ui| {
        ui.label(ui::dim(state).size(12.5));
        let (r, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 4.0, color);
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        ui.with_layout(ltr, |ui| ui::section(ui, title));
    });
}

pub(crate) fn swatch_row(ui: &mut egui::Ui, current: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        for (name, c) in SWATCHES {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::click());
            let col = Color32::from_rgb(c[0], c[1], c[2]);
            ui.painter().circle_filled(r.center(), 12.0, col);
            // Outline, so black and white swatches show on both themes.
            ui.painter()
                .circle_stroke(r.center(), 12.0, egui::Stroke::new(1.0_f32, ui::c().line));
            if current == Some(c) {
                ui.painter().circle_stroke(
                    r.center(),
                    12.5,
                    egui::Stroke::new(2.0_f32, ui::c().text),
                );
            }
            if resp.on_hover_text(name).clicked() {
                out = Some(c);
            }
        }
        let mut color = current.unwrap_or(SWATCHES[0].1);
        if ui
            .color_edit_button_srgb(&mut color)
            .on_hover_text("Any color")
            .changed()
        {
            out = Some(color);
        }
    });
    out
}

/// Label and value on one row, full-width slider below. Returns true on change.
pub(crate) fn setting<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut N,
    range: std::ops::RangeInclusive<N>,
    step: f64,
    suffix: &str,
) -> bool {
    // The label row and the slider sit close together, as the parameters.
    ui.scope(|ui| {
        let sp = ui.spacing_mut();
        sp.item_spacing.y = 2.0;
        sp.interact_size.y = 20.0;
        setting_lines(ui, label, v, range, step, suffix)
    })
    .inner
}

pub(crate) fn setting_lines<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut N,
    range: std::ops::RangeInclusive<N>,
    step: f64,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(14.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let d = decimals(step);
            changed |= ui
                .add(
                    egui::DragValue::new(v)
                        .range(range.clone())
                        .speed(step)
                        .max_decimals(d)
                        .min_decimals(d)
                        .suffix(suffix),
                )
                .changed();
        });
    });
    ui.spacing_mut().slider_width = ui.available_width();
    changed |= ui
        .add(egui::Slider::new(v, range).step_by(step).show_value(false))
        .changed();
    changed
}

/// The figures of a tab at the top of its bottom bar: a main line and a
/// dim line.
pub(crate) fn stats(ui: &mut egui::Ui, main: &str, sub: &str) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(main).size(14.0));
        if !sub.is_empty() {
            ui.label(ui::dim(sub));
        }
    });
}

/// "1 copy", "3 copies".
pub(crate) fn plural_of(n: usize, one: &str, many: &str) -> String {
    crate::engine::plural(n, one, many)
}

/// Dim label on the left, value on the right.
pub(crate) fn info_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(ui::dim(label));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(value);
        });
    });
}

/// Row for a recent model: file name and folder. A missing file cannot be picked.
pub(crate) fn recent_row(ui: &mut egui::Ui, path: &std::path::Path, current: bool) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let dir = path
        .parent()
        .and_then(|d| d.file_name())
        .unwrap_or_default()
        .to_string_lossy();
    ui::menu_item(ui, &name, &dir, path.exists(), current)
        .on_hover_text(path.display().to_string())
        .clicked()
}

pub(crate) fn stat(ui: &mut egui::Ui, value: &str, label: &str) {
    ui.label(RichText::new(value).size(16.0));
    ui.label(ui::dim(label));
}

pub(crate) fn decimals(step: f64) -> usize {
    let mut d = 0;
    let mut s = step.abs();
    while d < 6 && (s - s.round()).abs() > 1e-9 {
        s *= 10.0;
        d += 1;
    }
    d
}

pub(crate) fn humanize(name: &str) -> String {
    let s = name.replace('_', " ");
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

pub(crate) fn fmt_duration(secs: f64) -> String {
    let m = (secs / 60.0).round() as u64;
    if m >= 60 {
        format!("{}h {:02}m", m / 60, m % 60)
    } else {
        format!("{m} min")
    }
}

pub(crate) fn rgb(c: [f32; 3]) -> Color32 {
    Color32::from_rgb(
        (c[0] * 255.0) as u8,
        (c[1] * 255.0) as u8,
        (c[2] * 255.0) as u8,
    )
}

pub(crate) fn mtime(p: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}
