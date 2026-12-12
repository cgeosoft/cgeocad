//! The window Install plugins, from the button below the list of the
//! plugins in the Settings view. CgeoCAD has no download from the internet
//! yet: the window reads a folder on this computer with plugin packages,
//! with or without the index `index-1.json`. It lists each plugin of the
//! folder with its newest version for this CgeoCAD, and installs it with
//! the checks of the store (`cgeocad_session::plugin_store`). An install
//! includes the plugin in no model.

use crate::app::App;
use crate::app::short_text::short_path;
use crate::ui;
use cgeocad_plugin_api::CONTRACT_VERSION;
use cgeocad_plugin_store::{Index, IndexPlugin};
use cgeocad_scene::{Version, VersionReq};
use cgeocad_session::plugin_store as ps;
use eframe::egui::{self, RichText, Vec2};
use std::path::PathBuf;

/// The index of a folder and the folder of its packages, or why the
/// folder cannot be read.
type Read = Result<(Index, PathBuf), String>;

/// The state of the window.
#[derive(Default)]
pub(crate) struct Market {
    /// The selected folder, and its index and the folder of its packages,
    /// or why it cannot be read.
    source: Option<(PathBuf, Read)>,
    /// The file of the public key that the user selected. `None`: the key
    /// file in the settings folder.
    key: Option<PathBuf>,
    /// The text of the last install, and true when it failed.
    result: Option<(String, bool)>,
}

/// What the window can do with a plugin of the folder.
#[derive(PartialEq)]
enum State {
    /// The folder has no version for this CgeoCAD.
    NoVersion,
    /// CgeoCAD has this version or a newer one.
    Have,
    /// The version can be installed: `true` when CgeoCAD has an older one.
    Install(Version, bool),
}

/// The newest version of `p` for this CgeoCAD, and what the window can do.
fn state(p: &IndexPlugin) -> State {
    let Some(newest) = (p.newest(None, CONTRACT_VERSION)).and_then(|v| v.parsed().ok()) else {
        return State::NoVersion;
    };
    match ps::available(&p.id).last().map(|a| a.version) {
        Some(have) if have >= newest => State::Have,
        Some(_) => State::Install(newest, true),
        None => State::Install(newest, false),
    }
}

impl App {
    pub(crate) fn open_market(&mut self) {
        self.market = Some(Market::default());
    }

    /// The window Install plugins, while it is open.
    pub(crate) fn market_window(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.market.take() else {
            return;
        };
        let key_file = m.key.clone().or_else(ps::key_file);
        let key_found = key_file.as_ref().is_some_and(|k| k.is_file());
        let (mut close, mut pick_folder, mut pick_key) = (false, false, false);
        let mut install: Option<(String, Version)> = None;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line));
        let height = (ctx.content_rect().height() - 220.0).clamp(120.0, 420.0);
        let modal = egui::Modal::new(egui::Id::unique("plugin_market"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.horizontal(|ui| {
                    ui.heading("Install plugins");
                    let rtl = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(rtl, |ui| {
                        close = (ui.add(ui::ghost("×", false)))
                            .on_hover_text("Close (Esc)")
                            .clicked();
                    });
                });
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(ui::dim(
                        "CgeoCAD has no download from the internet yet. Select a folder on this \
                         computer with plugin packages (.cgeocad-plugin), with or without the \
                         index index-1.json. An install includes the plugin in no model.",
                    ))
                    .wrap(),
                );
                ui.add_space(10.0);
                let folder =
                    (m.source.as_ref()).map_or("No folder".to_string(), |s| short_path(&s.0));
                pick_folder = source_row(ui, "Folder", &folder, "Select a folder…");
                let key_text = match (&key_file, key_found) {
                    (Some(k), true) => short_path(k),
                    _ => "Not found: plugin-key.pub in the settings folder".to_string(),
                };
                pick_key = source_row(ui, "Public key", &key_text, "Select the key…");
                ui.add_space(8.0);
                match &m.source {
                    None => {}
                    Some((_, Err(e))) => {
                        ui.label(RichText::new(e).size(12.5).color(ui::c().danger));
                    }
                    Some((_, Ok((index, _)))) if index.plugins.is_empty() => {
                        ui.label(ui::dim("This folder has no plugin packages."));
                    }
                    Some((_, Ok((index, _)))) => {
                        egui::ScrollArea::vertical()
                            .max_height(height)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for p in &index.plugins {
                                    if let Some(v) = plugin_row(ui, p, key_found) {
                                        install = Some((p.id.clone(), v));
                                    }
                                    ui.add_space(6.0);
                                }
                            });
                    }
                }
                if let Some((text, failed)) = &m.result {
                    ui.add_space(6.0);
                    let color = if *failed { ui::c().danger } else { ui::GOOD };
                    ui.add(egui::Label::new(RichText::new(text).size(12.5).color(color)).wrap());
                }
            });
        if modal.should_close() {
            close = true;
        }
        if pick_folder && let Some(dir) = rfd::FileDialog::new().pick_folder() {
            let read = ps::local_index(&dir).map_err(|e| format!("Cannot read the folder: {e:#}"));
            m.source = Some((dir, read));
            m.result = None;
        }
        if pick_key
            && let Some(file) = rfd::FileDialog::new()
                .add_filter("Public key", &["pub"])
                .pick_file()
        {
            m.key = Some(file);
        }
        if let (Some((id, v)), Some((_, Ok((index, dir)))), Some(key)) =
            (install, &m.source, key_file)
        {
            let range = VersionReq::Exact(v);
            let r = ps::read_key(&key)
                .and_then(|k| ps::install_local(index, dir, &id, Some(&range), &k));
            m.result = Some(match r {
                Ok(i) => (
                    format!(
                        "Installed {} {}. No model uses it yet: a model that includes the plugin \
                         keeps its version until you change it.",
                        i.manifest.name, i.version
                    ),
                    false,
                ),
                Err(e) => (format!("Cannot install {id}: {e:#}"), true),
            });
        }
        if !close {
            self.market = Some(m);
        }
    }
}

/// A row with a name, a value and a button at the right. True on a click
/// of the button.
fn source_row(ui: &mut egui::Ui, name: &str, value: &str, button: &str) -> bool {
    let row = Vec2::new(ui.available_width(), 32.0);
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, rtl, |ui| {
        let clicked = ui.add(ui::secondary(button)).clicked();
        ui.add_space(8.0);
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        ui.with_layout(ltr, |ui| {
            ui.add_sized([90.0, 20.0], egui::Label::new(ui::dim(name)));
            ui.add(egui::Label::new(value).truncate());
        });
        clicked
    })
    .inner
}

/// A plugin of the folder: its name, what it does, its newest version and
/// the button. Gives the version to install on a click of the button.
fn plugin_row(ui: &mut egui::Ui, p: &IndexPlugin, key_found: bool) -> Option<Version> {
    let state = state(p);
    let entry = p.newest(None, CONTRACT_VERSION);
    let mut out = None;
    ui::card(ui, |ui| {
        let row = Vec2::new(ui.available_width(), 0.0);
        let rtl = egui::Layout::right_to_left(egui::Align::Min);
        ui.allocate_ui_with_layout(row, rtl, |ui| {
            match &state {
                State::NoVersion => {
                    ui.label(ui::dim("Not for this version of CgeoCAD"));
                }
                State::Have => {
                    ui.label(RichText::new("Installed").size(12.5).color(ui::GOOD));
                }
                State::Install(v, older) => {
                    let text = if *older {
                        format!("Update to {v}")
                    } else {
                        "Install".to_string()
                    };
                    let b = ui
                        .add_enabled(key_found, ui::primary(&text))
                        .on_disabled_hover_text("Select the public key of the store first");
                    if b.clicked() {
                        out = Some(*v);
                    }
                }
            }
            ui.add_space(10.0);
            let down = egui::Layout::top_down(egui::Align::Min);
            ui.with_layout(down, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let name = if p.name.is_empty() { &p.id } else { &p.name };
                ui.label(RichText::new(name).strong());
                if !p.description.is_empty() {
                    ui.add(egui::Label::new(ui::dim(&p.description)).wrap());
                }
                if let Some(e) = entry {
                    let mut facts = vec![e.version.clone()];
                    if !e.license.is_empty() {
                        facts.push(e.license.clone());
                    }
                    facts.push(format!("{:.1} MB", e.size as f64 / 1_000_000.0));
                    if e.signature.is_empty() {
                        facts.push("not signed".to_string());
                    }
                    ui.label(ui::dim(facts.join(" · ")).size(11.5));
                }
            });
        });
    });
    out
}
