//! Opens the file of a model outside the window: in a text editor, or in
//! the file manager. The model is a `.scad` file that the user changes in
//! another program, so the window gives the way to that program.
//!
//! - Edit source: the command of the settings (Settings > OpenSCAD > Text
//!   editor) with the file as its last word. Without a command: the text
//!   editor of the system. On Linux this is the program for plain text of
//!   the desktop, because the program for `.scad` files can be CgeoCAD
//!   itself.
//! - Show in folder: the file manager of the system.
//!
//! The commands run without a shell: the file is one argument.

use crate::app::App;
use crate::ui;
use eframe::egui::{self, RichText};
use std::path::Path;
use std::process::Command;
use std::time::Instant;

/// The system of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Os {
    Linux,
    Windows,
    Mac,
}

/// The system that this program runs on.
pub(crate) fn os() -> Os {
    if cfg!(target_os = "windows") {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::Mac
    } else {
        Os::Linux
    }
}

/// The command that opens `file` in a text editor: the program, then its
/// arguments. `setting` is the command of the settings. `text_app` is the
/// desktop entry for plain text on Linux, from `xdg-mime`.
pub(crate) fn editor_command(
    setting: &str,
    file: &Path,
    os: Os,
    text_app: Option<&str>,
) -> Vec<String> {
    let file = file.display().to_string();
    let words: Vec<String> = setting.split_whitespace().map(String::from).collect();
    if !words.is_empty() {
        return words.into_iter().chain([file]).collect();
    }
    let list: Vec<&str> = match (os, text_app) {
        (Os::Windows, _) => vec!["notepad.exe", &file],
        (Os::Mac, _) => vec!["open", "-t", &file],
        (Os::Linux, Some(app)) => vec!["gtk-launch", app, &file],
        (Os::Linux, None) => vec!["xdg-open", &file],
    };
    list.into_iter().map(String::from).collect()
}

/// The command that shows `file` in the file manager. On Linux it opens
/// the folder of the file.
pub(crate) fn folder_command(file: &Path, os: Os) -> Vec<String> {
    let text = file.display().to_string();
    match os {
        Os::Windows => vec!["explorer.exe".into(), format!("/select,{text}")],
        Os::Mac => vec!["open".into(), "-R".into(), text],
        Os::Linux => {
            let dir = file.parent().filter(|d| !d.as_os_str().is_empty());
            let dir = dir.unwrap_or(Path::new("."));
            vec!["xdg-open".into(), dir.display().to_string()]
        }
    }
}

/// The desktop entry of the program for plain text, from `xdg-mime`.
fn linux_text_app() -> Option<String> {
    let out = Command::new("xdg-mime")
        .args(["query", "default", "text/plain"])
        .output()
        .ok()?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !id.is_empty()).then_some(id)
}

/// Starts `command` and does not wait for its end.
fn start(command: &[String]) -> std::io::Result<()> {
    let (program, args) = command
        .split_first()
        .ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut child = Command::new(program).args(args).spawn()?;
    // The thread takes the end of the program, so that no dead process stays.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

impl App {
    /// Model > Edit source: opens the `.scad` file of the selected model in
    /// a text editor. The window builds the model again when the file
    /// changes on the disk.
    pub(crate) fn edit_source(&mut self) {
        let Some(file) = self.file.clone() else {
            return;
        };
        let app = match (os(), self.cfg.editor.trim().is_empty()) {
            (Os::Linux, true) => linux_text_app(),
            _ => None,
        };
        let command = editor_command(&self.cfg.editor, &file, os(), app.as_deref());
        if let Err(e) = start(&command) {
            let text = format!(
                "Cannot start the text editor ({}): {e}. Set it in Settings > OpenSCAD.",
                command[0]
            );
            self.toast = Some((text, Instant::now()));
        }
    }

    /// In the 3D view `rect`: why the model does not show, with the ways
    /// to the cause: the source in a text editor and the console with the
    /// text of OpenSCAD. It is in the middle of an empty view. With
    /// `corner`, the view shows other objects: the notice is at the top
    /// left, so that it does not cover them.
    pub(crate) fn view_error(
        &mut self,
        ctx: &egui::Context,
        rect: egui::Rect,
        text: &str,
        corner: bool,
    ) {
        let (mut edit, mut console) = (false, false);
        let (pivot, at) = if corner {
            (
                egui::Align2::LEFT_TOP,
                rect.left_top() + egui::vec2(16.0, 16.0),
            )
        } else {
            (egui::Align2::CENTER_CENTER, rect.center())
        };
        egui::Area::new(egui::Id::unique("view_error"))
            .order(egui::Order::Middle)
            .pivot(pivot)
            .fixed_pos(at)
            .constrain_to(rect)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(ui::glass())
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        let most = if corner { 320.0 } else { 560.0 };
                        ui.set_max_width((rect.width() - 64.0).clamp(160.0, most));
                        ui.add(egui::Label::new(RichText::new(text).size(15.0)).wrap());
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            edit = ui
                                .add(ui::secondary("Edit source"))
                                .on_hover_text("Open the .scad file in a text editor")
                                .clicked();
                            console = ui
                                .add(ui::secondary("Show details"))
                                .on_hover_text("Show the text of OpenSCAD in the Console tab")
                                .clicked();
                        });
                    });
            });
        if edit {
            self.edit_source();
        }
        if console {
            self.show_log = true;
            self.side_dock.set_open(true);
        }
    }

    /// Model > Show in folder: shows the file of the selected model, else
    /// the project file, in the file manager.
    pub(crate) fn show_in_folder(&mut self) {
        let Some(file) = self.file.clone().or_else(|| self.recent_key()) else {
            return;
        };
        self.show_file(&file);
    }

    /// Shows `file` in the file manager.
    pub(crate) fn show_file(&mut self, file: &Path) {
        let command = folder_command(file, os());
        if let Err(e) = start(&command) {
            let text = format!("Cannot start the file manager ({}): {e}", command[0]);
            self.toast = Some((text, Instant::now()));
        }
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/open_file.rs"]
mod tests;
