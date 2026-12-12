//! The text field that gives a new name to an object or to a scene. It
//! shows at the place of the name. Enter or a click at another place gives
//! the name, Escape keeps the old name.

use eframe::egui;

/// The thing that gets a name, by its id.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Named {
    Object(String),
    Scene(String),
}

/// A rename that is open.
#[derive(Clone, Debug)]
pub(crate) struct Rename {
    pub(crate) what: Named,
    pub(crate) text: String,
    /// True until the field has the focus.
    focus: bool,
}

/// What the field did in this frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Typed {
    /// The user types.
    Open,
    /// The user gave this text.
    Done(String),
    /// The user pressed Escape.
    Cancel,
}

impl Rename {
    /// A rename of `what` that starts with the text `text`.
    pub(crate) fn new(what: Named, text: &str) -> Rename {
        Rename {
            what,
            text: text.to_string(),
            focus: true,
        }
    }

    /// The field, with the size `size`. In its first frame it takes the
    /// focus and selects all text.
    pub(crate) fn field(&mut self, ui: &mut egui::Ui, size: egui::Vec2, hint: &str) -> Typed {
        // The field is in a child of the row, so that its own size does
        // not move the rows below.
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(ltr));
        let mut out = egui::TextEdit::singleline(&mut self.text)
            .hint_text(hint)
            .font(egui::FontId::proportional(13.5))
            .desired_width(size.x)
            .min_size(size)
            .margin(egui::Margin::symmetric(6, 0))
            .align(egui::Align2::LEFT_CENTER)
            .show(&mut child);
        if self.focus {
            self.focus = false;
            out.response.request_focus();
            let end = egui::text::CCursor::new(self.text.chars().count());
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), end);
            out.state.cursor.set_char_range(Some(all));
            out.state.store(ui.ctx(), out.response.id);
            return Typed::Open;
        }
        if !out.response.lost_focus() {
            return Typed::Open;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            Typed::Cancel
        } else {
            Typed::Done(self.text.clone())
        }
    }
}
