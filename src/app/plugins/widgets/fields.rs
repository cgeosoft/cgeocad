use super::*;
use crate::app::decimals;

pub(super) fn number(ui: &mut egui::Ui, w: &Widget, f: &mut Frame) {
    number_lines(ui, None, w, f);
}

/// The most steps that a slider can show: with more, a move of one point of the pointer is more than one
/// step, and the user cannot set each value.
pub(super) const SLIDER_STEPS: f64 = 300.0;

/// True when a slider from `lo` to `hi` can set each value of the step. A number without a step fits.
pub(crate) fn slider_fits(lo: f64, hi: f64, step: f64) -> bool {
    step <= 0.0 || (hi - lo) / step <= SLIDER_STEPS
}

/// Line 1: the label and a drag field with the unit. Line 2: the slider, when the number has limits and the
/// style is not `drag`. Without a style, a number with more steps than `SLIDER_STEPS` has only the field: it
/// is a value that the user knows and types, as the length of a raw beam.
pub(super) fn number_lines(ui: &mut egui::Ui, label: Option<&str>, w: &Widget, f: &mut Frame) {
    let Widget::Number {
        id,
        value,
        min,
        max,
        step,
        unit,
        style,
    } = w
    else {
        return;
    };
    let step = step.unwrap_or(0.0).max(0.0);
    let d = decimals(step);
    let lo = min.unwrap_or(f64::NEG_INFINITY);
    let hi = max.unwrap_or(f64::INFINITY);
    let slider = min.is_some()
        && max.is_some()
        && lo < hi
        && match style {
            Some(NumberStyle::Drag) => false,
            Some(NumberStyle::Slider) => true,
            None => slider_fits(lo, hi, step),
        };
    let mut v = *value;
    let mut changed = false;
    ui.horizontal(|ui| {
        if let Some(l) = label {
            ui.add(egui::Label::new(RichText::new(l).size(14.0)).truncate());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let suffix = unit.as_ref().map(|u| format!(" {u}")).unwrap_or_default();
            let speed = if step > 0.0 { step } else { 0.1 };
            let r = ui.add(
                egui::DragValue::new(&mut v)
                    .range(lo..=hi)
                    .speed(speed)
                    .max_decimals(d.max(1))
                    .min_decimals(d)
                    .suffix(suffix),
            );
            changed |= r.changed();
        });
    });
    if slider {
        ui.spacing_mut().slider_width = ui.available_width();
        let mut s = egui::Slider::new(&mut v, lo..=hi).show_value(false);
        if step > 0.0 {
            s = s.step_by(step);
        }
        changed |= ui.add(s).changed();
    }
    // A slider with a step can move a value off its grid by a rounding error
    // (7.8 gives 7.800000000000001) without a move of the user.
    if changed && (v - *value).abs() > 1e-9 * (1.0 + value.abs()) {
        f.change(id, json!(v));
    }
}

/// Segmented buttons fit for up to 3 short options.
/// Buttons in one line for two or three short options. The buttons have the width of the longest text, so three
/// buttons of 14 letters are wider than a side panel.
pub(super) fn segmented_fits(options: &[(String, String)]) -> bool {
    let longest = options
        .iter()
        .map(|o| o.1.chars().count())
        .max()
        .unwrap_or(0);
    options.len() <= 3 && longest <= 14 && options.len() * longest <= 30
}

pub(super) fn choice(
    ui: &mut egui::Ui,
    id: &str,
    value: &str,
    options: &[(String, String)],
    f: &mut Frame,
) {
    let mut at = options
        .iter()
        .position(|o| o.0 == value)
        .unwrap_or(usize::MAX);
    if segmented_fits(options) {
        let list: Vec<(usize, &str)> = options
            .iter()
            .enumerate()
            .map(|(i, o)| (i, o.1.as_str()))
            .collect();
        if ui::segmented(ui, &mut at, &list) {
            f.change(id, json!(options[at].0));
        }
        return;
    }
    let shown = options.get(at).map_or(value, |o| o.1.as_str());
    let before = at;
    egui::ComboBox::from_id_salt(f.id(id))
        .selected_text(shown)
        .width(ui.available_width().min(220.0))
        .truncate()
        .show_ui(ui, |ui| {
            for (i, o) in options.iter().enumerate() {
                ui.selectable_value(&mut at, i, &o.1);
            }
        });
    if at != before && at < options.len() {
        f.change(id, json!(options[at].0));
    }
}

pub(super) fn toggle(ui: &mut egui::Ui, id: &str, value: bool, f: &mut Frame) {
    let mut v = value;
    if ui::toggle(ui, &mut v).changed() {
        f.change(id, json!(v));
    }
}

/// A text field. The text that the user types stays in the memory of egui until the field loses the focus or
/// the user presses Enter. Then the event goes out.
pub(super) fn text_field(ui: &mut egui::Ui, id: &str, value: &str, multiline: bool, f: &mut Frame) {
    let key = f.id(id).with("text");
    let mut text: String = ui
        .data(|d| d.get_temp::<String>(key))
        .unwrap_or_else(|| value.to_string());
    let edit = if multiline {
        egui::TextEdit::multiline(&mut text).desired_rows(4)
    } else {
        egui::TextEdit::singleline(&mut text)
    };
    let r = ui.add(edit.desired_width(ui.available_width()));
    let enter = !multiline && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(key, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(key));
        if (r.lost_focus() || enter) && text != value {
            f.change(id, json!(text));
        }
    }
}

pub(super) fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.trim().strip_prefix('#')?;
    let b = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        6 => Some(Color32::from_rgb(b(0)?, b(2)?, b(4)?)),
        8 => Some(Color32::from_rgba_unmultiplied(b(0)?, b(2)?, b(4)?, b(6)?)),
        _ => None,
    }
}

pub(super) fn color(ui: &mut egui::Ui, id: &str, value: &str, f: &mut Frame) {
    let mut c = parse_hex(value).unwrap_or(Color32::GRAY);
    if ui.color_edit_button_srgba(&mut c).changed() {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        let text = if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        };
        f.change(id, json!(text));
    }
}

/// A button. The first button of a group without an action has the accent; the others are plain. With a
/// `width`, the button has this width, and a label that is too long is cut. With an `off` text, the button
/// is off and has no accent, and the pointer shows the text.
pub(super) fn button(
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    accent: bool,
    width: Option<f32>,
    off: Option<&str>,
    f: &mut Frame,
) {
    let b = if accent {
        ui::primary(label)
    } else {
        ui::secondary(label)
    };
    let resp = ui
        .add_enabled_ui(off.is_none(), |ui| match width {
            Some(w) => ui.add_sized(vec2(w, 30.0), b.truncate()),
            None => ui.add(b.min_size(vec2(0.0, 30.0))),
        })
        .inner;
    let resp = match off {
        Some(why) => resp.on_disabled_hover_text(why),
        None => resp.on_hover_text(label),
    };
    if resp.clicked() {
        f.push(id, EventKind::Click);
    }
}

pub(super) fn notice(ui: &mut egui::Ui, level: Level, text: &str) {
    let (fill, bar) = match level {
        Level::Warning => (ui::warning_tint(), ui::c().warning),
        Level::Note => (ui::c().input, ui::c().dim),
    };
    egui::Frame::NONE
        .fill(fill)
        .corner_radius(8)
        .inner_margin(Margin {
            left: 12,
            right: 10,
            top: 8,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let r = ui.add(egui::Label::new(RichText::new(text).size(13.5)).wrap());
            let x = r.rect.left() - 7.0;
            ui.painter().vline(
                x,
                (r.rect.top())..=(r.rect.bottom()),
                Stroke::new(2.5_f32, bar),
            );
        });
}
