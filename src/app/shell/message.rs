//! The message of the 3D view, above the bars at its bottom. A plain
//! message goes away after a short time. A message with a button stays
//! longer. A failure, and a message with a note, stay until the user
//! closes them: the user must not miss them. A failure shows in the danger
//! color.
//!
//! The text of the message is in `App::toast`. The fields `failure`,
//! `kept` and `export_shown` of the app hold the text that they are for,
//! as `undo_offer` does for the Undo button.

use crate::app::App;
use crate::ui;
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The time that a plain message shows.
pub(crate) const PLAIN: Duration = Duration::from_secs(4);
/// The time that a message with a button shows.
pub(crate) const WITH_BUTTON: Duration = Duration::from_secs(8);

/// True for a text that tells a failure by its first words. The messages
/// of the window that tell a failure start with these words.
pub(crate) fn tells_failure(text: &str) -> bool {
    ["Cannot ", "cannot ", "Export failed"]
        .iter()
        .any(|start| text.starts_with(start))
}

/// The time that a message shows. `None`: until the user closes it.
pub(crate) fn life(stays: bool, button: bool) -> Option<Duration> {
    match (stays, button) {
        (true, _) => None,
        (false, true) => Some(WITH_BUTTON),
        (false, false) => Some(PLAIN),
    }
}

/// How the message of this frame shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    pub text: String,
    /// The text is in the danger color.
    pub failure: bool,
    /// The message has a close button and no time limit.
    pub stays: bool,
    /// The message has the Undo button.
    pub undo: bool,
    /// The message has Show in folder for this file.
    pub folder: Option<PathBuf>,
}

impl App {
    /// Shows `text` as a failure: in the danger color, until the user
    /// closes it.
    pub(crate) fn fail(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.failure = Some(text.clone());
        self.toast = Some((text, Instant::now()));
    }

    /// Shows `text` until the user closes it.
    pub(crate) fn keep_message(&mut self, text: String) {
        self.kept = Some(text.clone());
        self.toast = Some((text, Instant::now()));
    }

    /// The message that shows now, or `None` when its time is over.
    pub(crate) fn shown_message(&self) -> Option<Shown> {
        let (text, at) = self.toast.as_ref()?;
        let failure = self.failure.as_deref() == Some(text) || tells_failure(text);
        let stays = failure || self.kept.as_deref() == Some(text);
        let undo = self.undo_offered(text);
        let folder = (self.export_shown.as_ref())
            .filter(|(t, _)| t == text)
            .map(|(_, p)| p.clone());
        if life(stays, undo || folder.is_some()).is_some_and(|l| at.elapsed() >= l) {
            return None;
        }
        Some(Shown {
            text: text.clone(),
            failure,
            stays,
            undo,
            folder,
        })
    }

    /// Draws the message `m` with its buttons, above `at`. The click on
    /// Undo takes effect at the start of the next frame (`shortcuts`).
    pub(crate) fn message_box(&mut self, ctx: &egui::Context, at: egui::Pos2, m: &Shown) {
        let (mut close, mut folder) = (false, false);
        egui::Area::new(egui::Id::unique("view_message"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(at)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(ui::glass())
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(14, 5))
                    .show(ui, |ui| {
                        ui.set_max_width(560.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let color = if m.failure {
                                ui::c().danger
                            } else {
                                ui::c().text
                            };
                            let text = RichText::new(&m.text).size(13.5).color(color);
                            ui.add(egui::Label::new(text).wrap());
                            if m.undo
                                && ui
                                    .add(ui::ghost("Undo", true))
                                    .on_hover_text("Ctrl+Z")
                                    .clicked()
                            {
                                self.undo_wanted = true;
                            }
                            if m.folder.is_some() {
                                folder = ui
                                    .add(ui::ghost("Show in folder", true))
                                    .on_hover_text("Show the file in the file manager")
                                    .clicked();
                            }
                            if m.stays {
                                close = ui
                                    .add(ui::ghost("×", false))
                                    .on_hover_text("Close this message")
                                    .clicked();
                            }
                        });
                    });
            });
        if folder && let Some(file) = &m.folder {
            self.show_file(file);
        }
        if close {
            self.toast = None;
        }
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/message.rs"]
mod tests;
