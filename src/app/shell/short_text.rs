//! Short texts for a file path and for a web address in a row of data
//! (`left_tabs::field`). A path shows its last folder and its file name,
//! in one line. The pointer shows the full path, and a button copies it.
//! A web address shows its host and its last part, and opens on a click.

use crate::app::left_tabs::field;
use crate::ui;
use eframe::egui;
use std::path::Path;

/// The size of the copy button of a path.
const COPY: f32 = 20.0;

/// The last folder and the file name of `path`: `storage-room/rack.scad`.
/// A path without a folder gives the file name.
pub(crate) fn short_path(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    let folder = (path.parent())
        .and_then(Path::file_name)
        .filter(|f| *f != ".." && *f != ".");
    match folder {
        Some(f) => Path::new(f).join(name).display().to_string(),
        None => name.to_string_lossy().into_owned(),
    }
}

/// A short text for the web address `url`: the host without `www.`, and
/// the last part of the path. Parts between them show as `…`:
/// `github.com/…/rack.scad`.
pub(crate) fn short_link(url: &str) -> String {
    let rest = (url.split_once("://")).map_or(url, |(_, r)| r);
    // The text after `?` or `#` is not a part of the path.
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let mut parts = rest.split('/').filter(|p| !p.is_empty());
    let host = parts.next().unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host);
    let path: Vec<&str> = parts.collect();
    match path.as_slice() {
        [] => host.to_string(),
        [one] => format!("{host}/{one}"),
        [.., last] => format!("{host}/…/{last}"),
    }
}

/// True for a text that is a web address.
pub(crate) fn is_link(text: &str) -> bool {
    text.starts_with("https://") || text.starts_with("http://")
}

/// A row with a web address: its short text is a link that opens the
/// address. The pointer shows the full address.
pub(crate) fn link_field(ui: &mut egui::Ui, key: &str, url: &str) {
    field(ui, key, |ui| {
        ui.add(egui::Hyperlink::from_label_and_url(short_link(url), url))
            .on_hover_text(url);
    });
}

/// A row with a file path: the short path in one line, and a button that
/// copies the full path. The pointer shows the full path. True when the
/// user copied the path.
pub(crate) fn path_field(ui: &mut egui::Ui, key: &str, path: &Path) -> bool {
    let full = path.display().to_string();
    let mut copied = false;
    field(ui, key, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let width = (ui.available_width() - COPY - 4.0).max(24.0);
            let size = egui::vec2(width, COPY);
            let ltr = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(size, ltr, |ui| {
                ui.set_width(width);
                // The name of the file is the important part: without
                // room for the folder, only the name shows.
                let font = egui::TextStyle::Body.resolve(ui.style());
                let mut text = short_path(path);
                if ui::one_line(ui, &text, font, width).elided {
                    text = (path.file_name().unwrap_or_default())
                        .to_string_lossy()
                        .into_owned();
                }
                ui.add(egui::Label::new(text).truncate())
                    .on_hover_text(&full);
            });
            if ui::icon_button(ui, ui::Icon::Copy, COPY, false)
                .on_hover_text("Copy the full path")
                .clicked()
            {
                ui.ctx().copy_text(full.clone());
                copied = true;
            }
        });
    });
    copied
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/short_text.rs"]
mod tests;
