//! Undo and redo in the window, on the undo stack of the project session
//! (`cgeocad_session::project_undo`). A step is one change of the project:
//! an object that came or went, the values and the set of an object, the
//! place of an object, and the data of a model (sets, units, plugins).
//!
//! The values of one parameter that change in a short time are one step,
//! for example while a slider moves (`store_values`). The message after
//! Remove and after a load of a set has an Undo button.

use super::App;
use crate::ui;
use eframe::egui::{self, RichText};
use std::time::{Duration, Instant};

/// The time that a message without Undo shows.
const TOAST: Duration = Duration::from_secs(4);
/// The time that a message with Undo shows.
const UNDO_TOAST: Duration = Duration::from_secs(8);

/// The time that the message `text` shows: longer when it is the message
/// `offer` that has the Undo button.
pub(super) fn toast_life(text: &str, offer: Option<&str>) -> Duration {
    if offer == Some(text) {
        UNDO_TOAST
    } else {
        TOAST
    }
}

impl App {
    pub(super) fn can_undo(&self) -> bool {
        self.project.as_ref().is_some_and(|s| s.can_undo())
    }

    pub(super) fn can_redo(&self) -> bool {
        self.project.as_ref().is_some_and(|s| s.can_redo())
    }

    /// Edit > Undo: takes the last change of the project back.
    pub(super) fn undo(&mut self) {
        self.history_step(false);
    }

    /// Edit > Redo: does the last undone change again.
    pub(super) fn redo(&mut self) {
        self.history_step(true);
    }

    /// Shows `text` as a message with an Undo button for the last change
    /// of the project.
    pub(super) fn offer_undo(&mut self, text: String) {
        self.undo_offer = Some(text.clone());
        self.recent_undo = None;
        self.toast = Some((text, Instant::now()));
    }

    /// File > Clear list: clears the list of recent files, and shows a
    /// message with an Undo button that puts the list back.
    pub(super) fn clear_recent(&mut self) {
        let list = std::mem::take(&mut self.recent);
        crate::recent::clear();
        let text = "Cleared the list of recent files".to_string();
        self.undo_offer = Some(text.clone());
        self.recent_undo = Some(list);
        self.toast = Some((text, Instant::now()));
    }

    /// True while the message `text` has the Undo button.
    pub(super) fn undo_offered(&self, text: &str) -> bool {
        self.undo_offer.as_deref() == Some(text) && (self.recent_undo.is_some() || self.can_undo())
    }

    /// The Undo button of a message: puts a cleared list of recent files
    /// back, else takes the last change of the project back.
    pub(super) fn undo_from_message(&mut self) {
        match self.recent_undo.take() {
            Some(list) => {
                self.recent = crate::recent::restore(&list);
                self.undo_offer = None;
                let text = "The list of recent files is back".to_string();
                self.toast = Some((text, Instant::now()));
            }
            None => self.undo(),
        }
    }

    fn history_step(&mut self, redo: bool) {
        // The values that wait go to the project first: they are the last
        // step.
        self.flush_autosave();
        self.store_values();
        self.value_step = None;
        self.undo_offer = None;
        self.recent_undo = None;
        let source_of = |me: &App| {
            let s = me.project.as_ref()?;
            s.project().object(&me.object).map(|o| o.source.clone())
        };
        let before = source_of(self);
        let Some(s) = &mut self.project else { return };
        let done = if redo { s.redo() } else { s.undo() };
        if !done {
            let text = if redo {
                "Nothing to do again"
            } else {
                "Nothing to undo"
            };
            self.toast = Some((text.into(), Instant::now()));
            return;
        }
        // The work file gets the project now. The writers of the data of a
        // model read that file: an old file would bring the change back.
        self.autosave_project();
        // The same model shows its values again and keeps the view. When
        // the selected object went away or is another one, it shows as
        // after a selection.
        if before.is_some() && source_of(self) == before && self.file.is_some() {
            self.show_values_again();
        } else {
            self.show_again();
        }
        let text = if redo {
            "The change is done again"
        } else {
            "The last change is undone"
        };
        self.toast = Some((text.into(), Instant::now()));
    }

    /// The Edit menu.
    pub(super) fn edit_menu(&mut self, ui: &mut egui::Ui) {
        if ui::menu_item(ui, "Undo", "Ctrl+Z", self.can_undo(), false)
            .on_hover_text("Take the last change of the project back")
            .clicked()
        {
            self.undo();
        }
        if ui::menu_item(ui, "Redo", "Ctrl+Shift+Z", self.can_redo(), false)
            .on_hover_text("Do the last undone change again")
            .clicked()
        {
            self.redo();
        }
    }

    /// The message `text` with an Undo button, above `at`. The click
    /// takes effect at the start of the next frame (`shortcuts`).
    pub(super) fn undo_toast(&mut self, ctx: &egui::Context, at: egui::Pos2, text: &str) {
        egui::Area::new(egui::Id::unique("undo_toast"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(at)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(ui::glass())
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(14, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.label(RichText::new(text).size(13.5));
                            if ui
                                .add(ui::ghost("Undo", true))
                                .on_hover_text("Ctrl+Z")
                                .clicked()
                            {
                                self.undo_wanted = true;
                            }
                        });
                    });
            });
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/undo.rs"]
mod tests;
