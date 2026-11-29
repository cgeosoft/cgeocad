//! The Settings view: it fills the window. The panel at the left lists the
//! sections, the rest shows the page of the open section, and the bar at
//! the bottom has Save. The pages are in `settings_pages.rs`.

use super::*;
use super::settings_pages::*;

impl App {
    /// The pages of the Settings view: the page, its name, and the color of
    /// a state dot.
    pub(super) fn settings_pages(
        &self,
        probe: &Option<openscad::Probe>,
    ) -> Vec<(SettingsPage, &'static str, Option<Color32>)> {
        let missing = probe.as_ref().is_some_and(|p| !p.manifold);
        let running = self.server.is_some();
        let mut pages = vec![
            (SettingsPage::Appearance, "Appearance", None),
            (SettingsPage::Sets, "Parameter sets", None),
            (
                SettingsPage::OpenScad,
                "OpenSCAD",
                missing.then_some(ui::c().danger),
            ),
            (SettingsPage::Printer, "Printer", None),
            (SettingsPage::Mcp, "MCP server", running.then_some(ui::GOOD)),
            (SettingsPage::Updates, "Updates", None),
            (SettingsPage::Plugins, "Plugins", None),
        ];
        if crate::telemetry::available() {
            pages.push((SettingsPage::Privacy, "Privacy", None));
        }
        pages
    }

    /// The Settings view. It fills the window below the menu bar: the tab
    /// strip at the left edge with the gear at its bottom, the sections in
    /// the panel at the left, and the page of the open section in the rest
    /// of the window. The gear of the strip, File > Settings and Ctrl+,
    /// open it. The gear again, another tab of the strip, Close and Esc
    /// leave it. The changes of the app settings wait for Save.
    pub(super) fn settings_view(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let Some(mut edit) = self.cfg_edit.take() else {
            return;
        };
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut save = false;
        let dirty = edit != self.cfg || self.privacy.dirty() || !self.plugin_edit.is_empty();
        let running = self.server.is_some();
        let line = egui::Stroke::new(1.0_f32, ui::c().line);
        let probe = settings_probe(ctx, &edit);
        let pages = self.settings_pages(&probe);
        let mut page = self.settings_page;
        const PAD: i8 = ui::PANEL_PAD;

        // The tab strip, as in the window of a project. Its gear is on.
        let size = ctx.content_rect().size();
        let tabs = self.tabs().len().max(4) + 1;
        self.strip_names = self.cfg.tab_names
            && ui::strip_names_fit(size, SETTINGS_NAV, VIEW_MIN, 34.0 + 28.0, tabs);
        self.settings_shown = true;
        let strip = egui::Panel::left("left_strip")
            .resizable(false)
            .exact_size(ui::strip_width(self.strip_names))
            .frame(
                egui::Frame::NONE
                    .fill(ui::c().bg)
                    .inner_margin(egui::Margin::symmetric(ui::STRIP_PAD, 10)),
            )
            .show_separator_line(false)
            .show(root, |ui| self.left_strip(ui))
            .response
            .rect;
        self.settings_shown = false;
        ctx.layer_painter(egui::LayerId::background())
            .vline(strip.right() - 0.5, strip.y_range(), line);
        // A tab of the strip, or the gear again, leaves the view.
        close |= std::mem::take(&mut self.settings_leave);

        // The sections, in the place of the panel at the left.
        let nav = egui::Panel::left("settings_nav")
            .resizable(false)
            .exact_size(SETTINGS_NAV)
            .frame(egui::Frame::NONE.fill(ui::c().panel).inner_margin(egui::Margin {
                left: PAD,
                right: PAD,
                top: PAD,
                bottom: PAD,
            }))
            .show_separator_line(false)
            .show(root, |ui| {
                ui::panel_header(ui, "Settings", None);
                ui.spacing_mut().item_spacing.y = 2.0;
                for &(value, label, dot) in &pages {
                    if ui::nav_item(ui, label, page == value, dot).clicked() {
                        page = value;
                    }
                }
            })
            .response
            .rect;
        ctx.layer_painter(egui::LayerId::background())
            .vline(nav.right() - 0.5, nav.y_range(), line);

        // The page, in the rest of the window. The bar at its bottom has
        // Save and Close.
        let title = pages.iter().find(|p| p.0 == page).map_or("", |p| p.1);
        let rtl = egui::Layout::right_to_left(egui::Align::Center);
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(ui::c().panel))
            .show(root, |ui| {
                let bar = egui::Panel::bottom("settings_bar")
                    .frame(
                        egui::Frame::NONE
                            .fill(ui::c().card)
                            .inner_margin(egui::Margin::symmetric(PAD, 12)),
                    )
                    .show_separator_line(false)
                    .show(ui, |ui| {
                        // The buttons end at the right edge of the pages.
                        let row = Vec2::new(ui.available_width().min(SETTINGS_PAGE), 34.0);
                        ui.allocate_ui_with_layout(row, rtl, |ui| {
                            ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                            save = ui
                                .add_enabled(dirty, ui::primary("Save"))
                                .on_disabled_hover_text("No changes")
                                .clicked();
                            let leave = if dirty { "Cancel" } else { "Close" };
                            close |= ui
                                .add(ui::secondary(leave))
                                .on_hover_text("Leave the settings (Esc)")
                                .clicked();
                            if dirty {
                                ui.with_layout(ltr, |ui| {
                                    ui.label(ui::dim("Unsaved changes").size(12.5))
                                });
                            }
                        });
                    })
                    .response
                    .rect;
                ui.painter().hline(bar.x_range(), bar.top(), line);
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: PAD,
                        bottom: 0,
                    }))
                    .show(ui, |ui| {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::symmetric(PAD, 0))
                            .show(ui, |ui| {
                                ui::panel_header(ui, title, None);
                            });
                        ui.spacing_mut().scroll.bar_outer_margin = ui::BAR_INSET;
                        ui::scroll(ui, PAD, |ui| {
                            // The cards have a width that is easy to read
                            // in a wide window.
                            let width = ui.available_width().min(SETTINGS_PAGE);
                            let down = egui::Layout::top_down(egui::Align::Min);
                            ui.allocate_ui_with_layout(Vec2::new(width, 0.0), down, |ui| {
                            ui.set_width(width);
                            match page {
                                SettingsPage::Appearance => {
                                    ui::card(ui, |ui| {
                                        theme_row(ui, &mut edit);
                                        text_size_row(ui, &mut edit);
                                    });
                                }
                                SettingsPage::Sets => {
                                    ui::card(ui, |ui| sets_settings(ui, &mut edit));
                                    ui.add_space(8.0);
                                    ui::card(ui, |ui| project_settings(ui, &mut edit));
                                }
                                SettingsPage::OpenScad => {
                                    ui::card(ui, |ui| openscad_settings(ui, &mut edit, &probe));
                                    ui.add_space(8.0);
                                    ui::card(ui, |ui| editor_settings(ui, &mut edit));
                                }
                                SettingsPage::Printer => {
                                    ui::card(ui, |ui| printer_settings(ui, &mut edit));
                                }
                                SettingsPage::Mcp => {
                                    ui::card(ui, |ui| mcp_settings(ui, &mut edit, running));
                                }
                                SettingsPage::Updates => {
                                    ui::card(ui, |ui| update_settings(ui, &mut edit));
                                }
                                SettingsPage::Plugins => self.plugin_settings_pages(ui),
                                SettingsPage::Privacy => {
                                    ui::card(ui, |ui| privacy_settings(ui, &mut self.privacy));
                                }
                            }
                            });
                        });
                    });
            });
        self.settings_page = page;
        if save {
            if let Err(e) = edit.save() {
                self.toast = Some((format!("Cannot save settings: {e}"), Instant::now()));
            }
            let rerender = (&edit.binary, &edit.args) != (&self.cfg.binary, &self.cfg.args);
            self.cfg = edit;
            if self.privacy.dirty() {
                let p = &self.privacy;
                if let Err(e) = telemetry::set_consent(p.analytics, p.errors, Source::Settings) {
                    self.toast = Some((format!("Cannot save your choice: {e}"), Instant::now()));
                }
            }
            self.save_plugin_settings();
            self.sync_server(ctx);
            if rerender {
                self.check_openscad();
                self.start_render();
            }
            // The view stays open with the saved values.
            self.cfg_edit = Some(self.cfg.clone());
            self.privacy = PrivacyEdit::current();
        } else if !close {
            self.cfg_edit = Some(edit);
        }
    }
}
