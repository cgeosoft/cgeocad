//! The windows that the app shows by itself: the question about the data
//! that the app sends, the notice about OpenSCAD, the notice of a new
//! version, the list of changes, and About and shortcuts.

use crate::app::settings_pages::install_step;
use crate::app::*;

impl App {
    /// Asks at the first start and when the notice changes. At the first start
    /// both boxes are clear, and a clear box is a valid answer. The window has
    /// no close button, so that the user makes a choice. Each answer goes through
    /// the same button, so yes and no have the same weight.
    pub(crate) fn consent_window(&mut self, ctx: &egui::Context) {
        let Some(mut prompt) = self.consent.take() else {
            return;
        };
        let mut save = false;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line));
        egui::Modal::new(egui::Id::unique("consent"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.heading("Your privacy");
                ui.add_space(6.0);
                ui.label(
                    "CgeoCAD can send two kinds of data. Both are optional. Each one stays \
                     off until you select it. CgeoCAD never sends your models, file names or \
                     parameter values.",
                );
                if prompt.source == Source::UpdatePrompt {
                    ui.add_space(6.0);
                    ui.label(UPDATE_NOTE);
                }
                ui.add_space(12.0);
                ui.checkbox(&mut prompt.analytics, "Send usage analytics");
                ui.indent("analytics_note", |ui| {
                    ui.label(ui::dim(ANALYTICS_NOTE).size(12.5))
                });
                ui.add_space(10.0);
                ui.checkbox(&mut prompt.errors, "Send error reports");
                ui.indent("errors_note", |ui| {
                    ui.label(ui::dim(ERRORS_NOTE).size(12.5))
                });
                ui.add_space(12.0);
                ui.label(ui::dim(VENDOR_NOTE).size(12.5));
                ui.label(ui::dim("You can change this at any time in File > Settings.").size(12.5));
                ui.hyperlink_to("Privacy Notice", telemetry::PRIVACY_URL);
                ui.add_space(12.0);
                let row = Vec2::new(ui.available_width(), 34.0);
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, rtl, |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    save = ui.add(ui::primary("Save choice")).clicked();
                });
            });
        if !save {
            self.consent = Some(prompt);
            return;
        }
        if let Err(e) = telemetry::set_consent(prompt.analytics, prompt.errors, prompt.source) {
            self.toast = Some((format!("Cannot save your choice: {e}"), Instant::now()));
        }
        telemetry::event(Event::AppStarted {
            view: tabs::screen_of(&self.tab),
            first_run: prompt.source == Source::Setup,
        });
    }

    /// The notice when the OpenSCAD binary has no Manifold backend: what
    /// CgeoCAD found and how to get a development snapshot. CgeoCAD does not
    /// build while it shows. It waits while the Settings window is open.
    pub(crate) fn openscad_notice(&mut self, ctx: &egui::Context) {
        let Some((binary, probe)) = self.no_manifold.clone() else {
            return;
        };
        if self.cfg_edit.is_some() {
            return;
        }
        let (mut settings, mut again, mut pick) = (false, false, false);
        let missing = probe.version == "not found";
        let is_file = Path::new(&binary).is_file();
        // The variable of the system wins over the program of the settings.
        let from_env = std::env::var("OPENSCAD").is_ok_and(|b| !b.is_empty());
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line));
        let room = (ctx.content_rect().height() - 330.0).max(120.0);
        egui::Modal::new(egui::Id::unique("openscad_notice"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.heading(match (missing, is_file) {
                    (true, true) => "CgeoCAD cannot run OpenSCAD",
                    (true, false) => "CgeoCAD did not find OpenSCAD",
                    (false, _) => "CgeoCAD needs OpenSCAD with Manifold",
                });
                ui.add_space(6.0);
                ui.label(
                    "CgeoCAD builds the models with the Manifold backend of OpenSCAD. The \
                     development snapshots (nightly builds) of OpenSCAD have it. The release \
                     2021.01 does not. CgeoCAD does not build a model until it finds a snapshot.",
                );
                ui.add_space(8.0);
                info_row(ui, "Found", &openscad::found_text(&probe, is_file));
                info_row(ui, "Binary", &binary);
                if from_env {
                    ui.label(ui::dim(
                        "The variable $OPENSCAD of your system sets this binary. Remove the \
                         variable to select another program here.",
                    ));
                }
                ui.add_space(8.0);
                // The ways to get a snapshot. The first one needs no terminal.
                egui::ScrollArea::vertical()
                    .max_height(room)
                    .show(ui, |ui| {
                        ui::bar_room(ui, |ui| {
                            for way in openscad::install_ways() {
                                ui::section(ui, way.title);
                                for (i, (step, line)) in way.steps.into_iter().enumerate() {
                                    install_step(ui, i + 1, step, line);
                                }
                                ui.add_space(6.0);
                            }
                        });
                    });
                ui.add_space(4.0);
                ui.hyperlink_to(
                    "OpenSCAD downloads: development snapshots",
                    openscad::SNAPSHOTS_URL,
                );
                ui.add_space(12.0);
                let row = Vec2::new(ui.available_width(), 34.0);
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, rtl, |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    again = ui.add(ui::primary("Check again")).clicked();
                    pick = ui
                        .add_enabled(!from_env, ui::secondary("Select the program…"))
                        .on_hover_text("Select the OpenSCAD program or its AppImage file")
                        .on_disabled_hover_text("The variable $OPENSCAD sets the binary")
                        .clicked();
                    settings = ui
                        .add(ui::secondary("OpenSCAD settings"))
                        .on_hover_text("Set the binary and its arguments")
                        .clicked();
                });
            });
        if settings {
            self.open_settings();
            self.settings_page = SettingsPage::OpenScad;
        }
        if pick && let Some(p) = rfd::FileDialog::new().pick_file() {
            // The selected program is the binary of the settings from now on.
            self.cfg.binary = p.display().to_string();
            if let Err(e) = self.cfg.save() {
                self.toast = Some((format!("Cannot save settings: {e}"), Instant::now()));
            }
            again = true;
        }
        if again {
            self.check_openscad();
            if self.no_manifold.is_some() {
                self.toast = Some(("No OpenSCAD with Manifold yet".to_string(), Instant::now()));
            }
        }
    }

    /// A small notice at the bottom right. A click opens the list of changes.
    /// It waits while another window covers the app.
    pub(crate) fn update_notice(&mut self, ctx: &egui::Context) {
        let covered = self.consent.is_some()
            || self.no_manifold.is_some()
            || self.copy_notice.is_some()
            || self.tour.is_some()
            || self.cfg_edit.is_some()
            || self.show_changes
            || self.view3d.colors_open;
        if covered || !self.cfg.update_check {
            return;
        }
        let Some(latest) = self.update.offer() else {
            return;
        };
        let mut dismiss = false;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .stroke(egui::Stroke::new(1.5_f32, ui::ACCENT))
            .shadow(ctx.global_style().visuals.popup_shadow);
        let notice = egui::Area::new(egui::Id::unique("update_notice"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-14.0, -40.0])
            .sense(egui::Sense::click())
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let title = format!("CgeoCAD {latest} is available");
                            ui.add(egui::Label::new(title).selectable(false));
                            let hint = ui::dim("Click to see the changes").size(12.5);
                            ui.add(egui::Label::new(hint).selectable(false));
                        });
                        ui.add_space(10.0);
                        let close = RichText::new("×").size(18.0).color(ui::c().dim);
                        dismiss = ui
                            .add(egui::Button::new(close).frame(false))
                            .on_hover_text("Do not show this version again")
                            .clicked();
                    });
                });
            });
        let notice = notice
            .response
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if dismiss {
            self.update.dismiss();
        } else if notice.clicked() {
            self.show_changes = true;
        }
    }

    /// Lists the new versions. The button opens the download part of the website.
    pub(crate) fn changes_window(&mut self, ctx: &egui::Context) {
        if !self.show_changes {
            return;
        }
        let installed = update::current();
        let mut close = false;
        let mut download = false;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line));
        let height = (ctx.content_rect().height() - 170.0).clamp(120.0, 420.0);
        let modal = egui::Modal::new(egui::Id::unique("changes"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.heading("A new version is available");
                ui.add_space(4.0);
                ui.label(ui::dim(format!("You have version {installed}.")));
                ui.add_space(10.0);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui::bar_room(ui, |ui| {
                            for release in self.update.releases() {
                                let mut title = release.version.to_string();
                                if release.version == installed {
                                    title.push_str(" (installed)");
                                }
                                ui.label(RichText::new(title).strong());
                                for change in &release.changes {
                                    ui.label(format!("•  {change}"));
                                }
                                if release.changes.is_empty() {
                                    ui.label(ui::dim("No notes for this version."));
                                }
                                ui.add_space(10.0);
                            }
                        });
                    });
                ui.add_space(8.0);
                let row = Vec2::new(ui.available_width(), 34.0);
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, rtl, |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    download = ui.add(ui::primary("Go to downloads")).clicked();
                    close = ui.add(ui::secondary("Close")).clicked();
                });
            });
        if download {
            ctx.open_url(egui::OpenUrl::new_tab(update::DOWNLOAD_URL));
        }
        if download || close || modal.should_close() {
            self.show_changes = false;
        }
    }

    pub(crate) fn about_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_about;
        egui::Window::new("About CgeoCAD")
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.label(ui::dim("MIT license"));
                ui.hyperlink(REPO);
                ui.add_space(8.0);
                ui::section(ui, "Shortcuts");
                // The list is long: it scrolls in a low window.
                let room = (ui.ctx().content_rect().height() - 220.0).max(160.0);
                egui::ScrollArea::vertical()
                    .max_height(room)
                    .show(ui, |ui| {
                        ui::bar_room(ui, |ui| {
                            egui::Grid::new("shortcuts")
                                .num_columns(2)
                                .spacing([24.0, 6.0])
                                .show(ui, |ui| {
                                    for (key, what) in SHORTCUTS {
                                        let key = RichText::new(key).monospace();
                                        ui.label(key.color(ui::c().dim));
                                        ui.label(what);
                                        ui.end_row();
                                    }
                                });
                        });
                    });
            });
        self.show_about = open;
    }
}

/// The boxes of the privacy question.
pub(crate) struct ConsentPrompt {
    pub(crate) analytics: bool,
    pub(crate) errors: bool,
    pub(crate) source: Source,
}

pub(crate) const ANALYTICS_NOTE: &str = "Send feature events, such as app started, with a random install \
    ID. This shows us which features people use.";
pub(crate) const ERRORS_NOTE: &str = "Send a crash report when the app fails. A report holds the error \
    type, the code location, the app version and your operating system. It holds no install ID \
    and no error message.";
pub(crate) const VENDOR_NOTE: &str = "PostHog receives this data for us. It sees your IP address and does \
    not store it.";
pub(crate) const UPDATE_NOTE: &str = "The Privacy Notice changed, so CgeoCAD asks you again. CgeoCAD now asks \
    GitHub for new versions. GitHub sees your IP address and the app version. You can turn this \
    off in File > Settings > General. Version 0.3.2 also changed the error report. CgeoCAD sends no \
    analytics and no error reports until you save your choice.";
