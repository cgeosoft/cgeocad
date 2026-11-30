//! Draws the closed widget tree of a plugin (`cgeocad_plugin_api::Widget`) with the look of `ui.rs`, and gives
//! the events of the frame. The plugin gets them through `plugin_tabs.rs`.
//!
//! Tables, lists and inner tabs are in `plugin_table.rs`. Images are in `plugin_image.rs`. The drawing is in
//! `plugin_drawing.rs`.

use super::{plugin_drawing, plugin_image, plugin_table};
use crate::ui;
use cgeocad_plugin_api::widget::NumberStyle;
use cgeocad_plugin_api::{Event, EventKind, Level, Widget};
use eframe::egui::{self, Color32, Margin, RichText, Stroke, vec2};
use serde_json::{Value, json};

/// The state of one draw of a widget tree.
pub(crate) struct Frame {
    /// The base of the egui ids of the widgets: one for each panel.
    pub salt: egui::Id,
    /// Changes when the tree changes. The drawing and the image keep their parsed data until then.
    pub generation: u64,
    /// The events of this frame.
    pub events: Vec<Event>,
    /// The title of the card that is drawn now. The window of a full table has it as its title.
    pub card: Option<String>,
    /// The settings of the plugin of a tab: the key, and true when the value is the value of the settings
    /// page (`cgeocad_plugin_host::shared`). A card tells which of its values are such values.
    pub settings: Vec<(String, bool)>,
}

impl Frame {
    /// A frame for the panel with this salt.
    pub fn new(salt: egui::Id, generation: u64) -> Frame {
        Frame {
            salt,
            generation,
            events: Vec::new(),
            card: None,
            settings: Vec::new(),
        }
    }

    /// The egui id of a widget id.
    pub fn id(&self, id: &str) -> egui::Id {
        self.salt.with(id)
    }

    /// Adds an event.
    pub fn push(&mut self, id: &str, kind: EventKind) {
        self.events.push(Event {
            id: id.to_string(),
            kind,
        });
    }

    fn change(&mut self, id: &str, value: Value) {
        self.push(id, EventKind::Change { value });
    }
}

/// Draws a widget tree and gives the events of this frame.
pub(crate) fn show(
    ui: &mut egui::Ui,
    root: &Widget,
    salt: egui::Id,
    generation: u64,
) -> Vec<Event> {
    show_tab(ui, root, salt, generation, Vec::new())
}

/// `show` for the tab of a plugin with these settings (`Frame::settings`).
pub(crate) fn show_tab(
    ui: &mut egui::Ui,
    root: &Widget,
    salt: egui::Id,
    generation: u64,
    settings: Vec<(String, bool)>,
) -> Vec<Event> {
    let mut f = Frame::new(salt, generation);
    f.settings = settings;
    widget(ui, root, &mut f);
    f.events
}

/// The id and the label of a widget of a card that can be a setting: a row with a value that the user
/// changes, or a toggle with a label.
fn value_of(w: &Widget) -> Option<(&str, &str)> {
    match w {
        Widget::Row { label, item } => match item.as_ref() {
            Widget::Number { id, .. }
            | Widget::Choice { id, .. }
            | Widget::Toggle { id, .. }
            | Widget::Color { id, .. }
            | Widget::Text { id: Some(id), .. } => Some((id.as_str(), label.as_str())),
            _ => None,
        },
        Widget::Toggle {
            id,
            label: Some(label),
            ..
        } => Some((id.as_str(), label.as_str())),
        _ => None,
    }
}

/// The line of a card that tells which of its values are the values of the settings page. `labels` are the
/// labels of these values, `count` is the number of settings in the card. `None` for a card without a
/// setting. The line is there in each state, so that a change of a value does not move the rows below.
pub(crate) fn shared_text(labels: &[&str], count: usize) -> Option<String> {
    match labels.len() {
        _ if count == 0 => None,
        0 if count == 1 => Some("This model has its own value.".into()),
        0 => Some("This model has its own values.".into()),
        1 if count == 1 => Some("This value is from Settings > Plugins.".into()),
        n if n == count => Some("These values are from Settings > Plugins.".into()),
        _ => Some(format!("From Settings > Plugins: {}", labels.join(", "))),
    }
}

/// Draws `shared_text` for the widgets `list` of a card, in one line. The pointer shows the full text.
fn shared_note(ui: &mut egui::Ui, list: &[Widget], f: &Frame) {
    let settings: Vec<(&str, bool)> = (list.iter().filter_map(value_of))
        .filter_map(|(id, label)| {
            let shared = f.settings.iter().find(|(key, _)| key == id)?.1;
            Some((label, shared))
        })
        .collect();
    let labels: Vec<&str> = (settings.iter().filter(|s| s.1).map(|s| s.0)).collect();
    let Some(text) = shared_text(&labels, settings.len()) else {
        return;
    };
    let hover = format!(
        "{text}.\nSettings > Plugins has the values for all models. \
         A change here is for this model only."
    );
    // The tooltip has the full text: the label does not show a second one.
    let label = egui::Label::new(ui::dim(text).size(12.0))
        .truncate()
        .show_tooltip_when_elided(false);
    ui.add(label).on_hover_text(hover.replace("..", "."));
}

/// Draws a list of widgets one below the other. Buttons next to each other are a group: two buttons of the
/// same width in each line, so that the lines of a group are even. A button alone has the width of its text.
pub(crate) fn items(ui: &mut egui::Ui, list: &[Widget], f: &mut Frame) {
    let mut i = 0;
    while i < list.len() {
        if matches!(list[i], Widget::Button { .. }) {
            let start = i;
            while i < list.len() && matches!(list[i], Widget::Button { .. }) {
                i += 1;
            }
            let group = &list[start..i];
            const GAP: f32 = 6.0;
            let width = (group.len() > 1).then(|| (ui.available_width() - GAP) / 2.0);
            let before = ui.spacing().item_spacing;
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            // A button of half the width of a card has less padding, so
            // that a label of two words fits.
            let padding = ui.spacing().button_padding;
            if width.is_some() {
                ui.spacing_mut().button_padding.x = 4.0;
            }
            for (line, pair) in group.chunks(2).enumerate() {
                ui.horizontal(|ui| {
                    for (n, w) in pair.iter().enumerate() {
                        if let Widget::Button {
                            id,
                            label,
                            action,
                            off,
                        } = w
                        {
                            // The accent is for a button that has work to do.
                            let accent =
                                line == 0 && n == 0 && action.is_none() && off.is_none();
                            button(ui, id, label, accent, width, off.as_deref(), f);
                        }
                    }
                });
            }
            ui.spacing_mut().item_spacing = before;
            ui.spacing_mut().button_padding = padding;
        } else {
            widget(ui, &list[i], f);
            i += 1;
        }
    }
}

/// Draws one widget.
pub(crate) fn widget(ui: &mut egui::Ui, w: &Widget, f: &mut Frame) {
    match w {
        Widget::Column { items: list } => {
            ui.spacing_mut().item_spacing.y = 10.0;
            items(ui, list, f);
        }
        Widget::Card {
            title,
            note,
            items: list,
        } => card(ui, title, note.as_deref(), list, f),
        Widget::Row { label, item } => row(ui, label, item, f),
        Widget::Number { .. } => number(ui, w, f),
        Widget::Choice { id, value, options } => choice(ui, id, value, options, f),
        Widget::Toggle { id, value, label } => {
            ui.horizontal(|ui| {
                if let Some(l) = label {
                    ui.label(RichText::new(l).size(14.0));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    toggle(ui, id, *value, f);
                });
            });
        }
        Widget::Text {
            id,
            value,
            multiline,
        } => match id {
            Some(id) => text_field(ui, id, value, *multiline, f),
            None => {
                ui.add(egui::Label::new(RichText::new(value).size(14.0)).wrap());
            }
        },
        Widget::Color { id, value } => color(ui, id, value, f),
        Widget::Button {
            id,
            label,
            action,
            off,
        } => {
            let accent = action.is_none() && off.is_none();
            button(ui, id, label, accent, None, off.as_deref(), f)
        }
        Widget::Notice { level, text } => notice(ui, *level, text),
        Widget::Table { .. } | Widget::List { .. } => plugin_table::table(ui, w, f),
        Widget::Tabs { id, tabs, selected } => plugin_table::tabs(ui, id, tabs, *selected, f),
        Widget::Image { id, png, size } => plugin_image::image(ui, id.as_deref(), png, *size, f),
        Widget::Drawing { id, page } => plugin_drawing::drawing(ui, id, page, f),
    }
}

/// A card with a title that folds, as the cards of the app.
fn card(ui: &mut egui::Ui, title: &str, note: Option<&str>, list: &[Widget], f: &mut Frame) {
    ui::card(ui, |ui| {
        let id = f.salt.with(("card", title));
        if !crate::app::fold::plugin_card_head(ui, id, title, note.unwrap_or("")) {
            return;
        }
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        let outer = f.card.replace(title.to_string());
        // The note about the values of the settings page is below the last
        // of these values.
        let last = (list.iter())
            .rposition(|w| value_of(w).is_some_and(|(id, _)| f.settings.iter().any(|s| s.0 == id)));
        let cut = last.map_or(list.len(), |k| k + 1);
        items(ui, &list[..cut], f);
        shared_note(ui, list, f);
        items(ui, &list[cut..], f);
        f.card = outer;
    });
}

/// A label at the left and a widget at the right. A number gets a second line with the slider, as the
/// parameters of the app. A shown text gets the look of an info row.
fn row(ui: &mut egui::Ui, label: &str, item: &Widget, f: &mut Frame) {
    match item {
        Widget::Number { .. } => {
            ui.scope(|ui| {
                let sp = ui.spacing_mut();
                sp.item_spacing.y = 2.0;
                sp.interact_size.y = 20.0;
                number_lines(ui, Some(label), item, f);
            });
        }
        Widget::Text {
            id: None, value, ..
        } => {
            // A long value goes to a line of its own, so that it does not
            // cover the label.
            let width = |t: &str, size: f32| {
                let font = egui::FontId::proportional(size);
                ui.fonts_mut(|f| f.layout_no_wrap(t.to_string(), font, ui::c().text).size().x)
            };
            let need = width(label, 14.5) + width(value, 14.0) + ui.spacing().item_spacing.x;
            if need > ui.available_width() {
                ui.label(ui::dim(label));
            }
            ui.horizontal(|ui| {
                if need <= ui.available_width() {
                    ui.label(ui::dim(label));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(value).size(14.0));
                });
            });
        }
        Widget::Choice { options, .. } if segmented_fits(options) => {
            ui.label(RichText::new(label).size(14.0));
            widget(ui, item, f);
        }
        Widget::Toggle { id, value, .. } => {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).size(14.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    toggle(ui, id, *value, f);
                });
            });
        }
        _ => {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).size(14.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    widget(ui, item, f);
                });
            });
        }
    }
}

fn decimals(step: f64) -> usize {
    if step <= 0.0 || step >= 1.0 {
        return 0;
    }
    ((-step.log10()).ceil() as usize).min(6)
}

fn number(ui: &mut egui::Ui, w: &Widget, f: &mut Frame) {
    number_lines(ui, None, w, f);
}

/// The most steps that a slider can show: with more, a move of one point of the pointer is more than one
/// step, and the user cannot set each value.
const SLIDER_STEPS: f64 = 300.0;

/// True when a slider from `lo` to `hi` can set each value of the step. A number without a step fits.
pub(crate) fn slider_fits(lo: f64, hi: f64, step: f64) -> bool {
    step <= 0.0 || (hi - lo) / step <= SLIDER_STEPS
}

/// Line 1: the label and a drag field with the unit. Line 2: the slider, when the number has limits and the
/// style is not `drag`. Without a style, a number with more steps than `SLIDER_STEPS` has only the field: it
/// is a value that the user knows and types, as the length of a raw beam.
fn number_lines(ui: &mut egui::Ui, label: Option<&str>, w: &Widget, f: &mut Frame) {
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
fn segmented_fits(options: &[(String, String)]) -> bool {
    let longest = options.iter().map(|o| o.1.chars().count()).max().unwrap_or(0);
    options.len() <= 3 && longest <= 14 && options.len() * longest <= 30
}

fn choice(ui: &mut egui::Ui, id: &str, value: &str, options: &[(String, String)], f: &mut Frame) {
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

fn toggle(ui: &mut egui::Ui, id: &str, value: bool, f: &mut Frame) {
    let mut v = value;
    if ui::toggle(ui, &mut v).changed() {
        f.change(id, json!(v));
    }
}

/// A text field. The text that the user types stays in the memory of egui until the field loses the focus or
/// the user presses Enter. Then the event goes out.
fn text_field(ui: &mut egui::Ui, id: &str, value: &str, multiline: bool, f: &mut Frame) {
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

fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.trim().strip_prefix('#')?;
    let b = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        6 => Some(Color32::from_rgb(b(0)?, b(2)?, b(4)?)),
        8 => Some(Color32::from_rgba_unmultiplied(b(0)?, b(2)?, b(4)?, b(6)?)),
        _ => None,
    }
}

fn color(ui: &mut egui::Ui, id: &str, value: &str, f: &mut Frame) {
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
fn button(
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

fn notice(ui: &mut egui::Ui, level: Level, text: &str) {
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

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/plugin_ui.rs"]
mod tests;
