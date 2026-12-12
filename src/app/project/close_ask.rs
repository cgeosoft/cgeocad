//! The question at the close of a project with changes that are not in its
//! file: at the close of the window, and at File > Close project. The
//! answers are Save, Keep for later and Discard. The setting `close_ask`
//! turns the question off: the changes then stay in the working copy, and
//! the next open of the project offers them.

use crate::app::App;
use crate::ui;
use eframe::egui::{self, Vec2};
use std::time::Instant;

/// What goes on after the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseTo {
    /// The window closes.
    Quit,
    /// The start page shows.
    StartPage,
}

/// The answer to the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Save,
    Keep,
    Discard,
    Cancel,
}

/// The text of the question for the project `name` with the changes
/// `changes` (one line, or empty when the window cannot tell them).
pub(crate) fn question(name: &str, changes: &str) -> String {
    if changes.is_empty() {
        format!("{name} has changes that are not in its file.")
    } else {
        format!("{name} has changes that are not in its file: {changes}.")
    }
}

impl App {
    /// True when a close of the project must ask first: the setting is
    /// on, and a project with a file has changes that the file does not
    /// have. The values that wait go into the project first.
    pub(crate) fn asks_at_close(&mut self) -> bool {
        if !self.cfg.close_ask || self.project.is_none() {
            return false;
        }
        self.flush_autosave();
        self.store_values();
        self.can_discard()
    }

    /// The close of the window: asks first when the project has changes.
    /// Gives true when the window can close now.
    pub(crate) fn window_can_close(&mut self) -> bool {
        if self.close_ok || !self.asks_at_close() {
            return true;
        }
        self.close_question = Some(CloseTo::Quit);
        false
    }

    /// The window with the question. It closes the project after Save,
    /// Keep for later or Discard, and stays in the project after Cancel.
    pub(crate) fn close_window(&mut self, ctx: &egui::Context) {
        let Some(to) = self.close_question else {
            return;
        };
        if !self.can_discard() {
            // The project has no changes any more, for example after Undo.
            self.close_question = None;
            self.close_now(ctx, to);
            return;
        }
        let name = self.data_label();
        let changes = (self.project.as_ref()).map_or(String::new(), |s| s.unsaved_changes());
        let mut answer = None;
        let mut off = self.close_ask_off;
        egui::Modal::new(egui::Id::unique("close_ask"))
            .frame(Self::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.heading("Close with changes");
                ui.add_space(4.0);
                ui.add(egui::Label::new(question(&name, &changes)).wrap());
                ui.add_space(6.0);
                for line in [
                    "Save writes the changes to the project file.",
                    "Keep for later keeps them in a working copy. The next open of the project \
                     offers them.",
                    "Discard takes them away. Undo cannot bring them back.",
                ] {
                    ui.add(egui::Label::new(ui::dim(line)).wrap());
                }
                ui.add_space(8.0);
                ui.checkbox(&mut off, "Do not ask again: keep the changes for later")
                    .on_hover_text("File > Settings > General turns the question on again");
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(14.0, 7.0);
                    if ui.add(ui::primary("Save")).clicked() {
                        answer = Some(Answer::Save);
                    }
                    if ui.add(ui::secondary("Keep for later")).clicked() {
                        answer = Some(Answer::Keep);
                    }
                    if ui.add(ui::danger("Discard")).clicked() {
                        answer = Some(Answer::Discard);
                    }
                    let ltr = egui::Layout::left_to_right(egui::Align::Center);
                    ui.with_layout(ltr, |ui| {
                        if ui.add(ui::secondary("Cancel")).clicked() {
                            answer = Some(Answer::Cancel);
                        }
                    });
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(Answer::Cancel);
                }
            });
        self.close_ask_off = off;
        let Some(answer) = answer else { return };
        self.close_question = None;
        if answer == Answer::Cancel {
            self.close_ask_off = false;
            return;
        }
        // The choice not to ask again is for the answers that close.
        if std::mem::take(&mut self.close_ask_off) {
            self.cfg.close_ask = false;
            if let Err(e) = self.cfg.save() {
                self.toast = Some((format!("Cannot save settings: {e}"), Instant::now()));
            }
        }
        match answer {
            Answer::Save => {
                self.save_project();
                // A save that failed keeps the project open.
                if self.can_discard() {
                    return;
                }
            }
            Answer::Discard => self.discard_changes(),
            Answer::Keep | Answer::Cancel => {}
        }
        self.close_now(ctx, to);
    }

    /// Closes the window or shows the start page, without a question.
    pub(crate) fn close_now(&mut self, ctx: &egui::Context, to: CloseTo) {
        match to {
            CloseTo::Quit => {
                self.close_ok = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            CloseTo::StartPage => self.close_to_start_now(),
        }
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/close_ask.rs"]
mod tests;
