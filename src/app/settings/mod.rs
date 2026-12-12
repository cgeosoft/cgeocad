//! The Settings view: it fills the window. The panel at the left lists the
//! sections in groups, each section with an icon. The section Plugins adds
//! a second list of the printer and the plugins (`settings_plugins.rs`).
//! The rest of the window shows the page of the open section. There is no
//! Save button: a change saves itself, and its message has Undo
//! (`settings_save.rs`). The pages are in `settings_pages.rs`.

pub mod mcp;
pub mod pages;
pub mod plugins;
pub mod save;

use crate::app::settings_pages::*;
use crate::app::*;

/// A section of the list at the left.
pub(crate) struct Section {
    pub page: SettingsPage,
    pub icon: ui::Icon,
    pub name: &'static str,
    /// The color of a state dot at the right of the row.
    pub dot: Option<Color32>,
}

impl App {
    /// The groups of the list of sections: the title of each group and its
    /// sections.
    pub(crate) fn settings_groups(
        &self,
        probe: &Option<openscad::Probe>,
    ) -> Vec<(&'static str, Vec<Section>)> {
        let missing = probe.as_ref().is_some_and(|p| !p.manifold);
        let running = self.server.is_some();
        let section = |page, icon, name, dot| Section {
            page,
            icon,
            name,
            dot,
        };
        let app = vec![
            section(SettingsPage::General, ui::Icon::Sliders, "General", None),
            section(
                SettingsPage::OpenScad,
                ui::Icon::Console,
                "OpenSCAD",
                missing.then_some(ui::c().danger),
            ),
        ];
        let mut connections = vec![section(
            SettingsPage::Mcp,
            ui::Icon::Plug,
            "MCP server",
            running.then_some(ui::GOOD),
        )];
        if crate::telemetry::available() {
            connections.push(section(
                SettingsPage::Privacy,
                ui::Icon::Shield,
                "Privacy",
                None,
            ));
        }
        let extensions = vec![section(
            SettingsPage::Plugins,
            ui::Icon::Blocks,
            "Plugins",
            None,
        )];
        vec![
            ("App", app),
            ("Connections", connections),
            ("Extensions", extensions),
        ]
    }

    /// The Settings view. It fills the window below the menu bar: the tab
    /// strip at the left edge with the gear at its bottom, the sections in
    /// the panel at the left, and the page of the open section in the rest
    /// of the window. The gear of the strip, File > Settings and Ctrl+,
    /// open it. The gear again, another tab of the strip and Esc leave it.
    /// A change saves itself (`settings_autosave`).
    pub(crate) fn settings_view(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let Some(mut edit) = self.cfg_edit.take() else {
            return;
        };
        let (before, plugins_before) = (edit.clone(), self.plugin_edit.clone());
        let typing = ctx.egui_wants_keyboard_input();
        // Esc closes the install window first. In a text field, Esc only
        // leaves the field.
        let market = self.market.is_some();
        let mut close = !market && !typing && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        // Ctrl+Z takes the last save back. A text field has its own undo.
        let mut undo = !market
            && !typing
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
        let running = self.server.is_some();
        let line = egui::Stroke::new(1.0_f32, ui::c().line);
        let probe = settings_probe(ctx, &edit);
        let groups = self.settings_groups(&probe);
        let mut page = self.settings_page;
        let plugins = page == SettingsPage::Plugins;
        const PAD: i8 = ui::PANEL_PAD;

        // The tab strip, as in the window of a project. Its gear is on.
        let size = ctx.content_rect().size();
        let tabs = self.tabs().len().max(4) + 1;
        let lists = SETTINGS_NAV + if plugins { SETTINGS_SUB } else { 0.0 };
        self.strip_names =
            self.cfg.tab_names && ui::strip_names_fit(size, lists, VIEW_MIN, 34.0 + 28.0, tabs);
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
        ctx.layer_painter(egui::LayerId::background()).vline(
            strip.right() - 0.5,
            strip.y_range(),
            line,
        );
        // A tab of the strip, or the gear again, leaves the view.
        close |= std::mem::take(&mut self.settings_leave);

        // The sections, in the place of the panel at the left.
        let list_frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .inner_margin(egui::Margin::same(PAD));
        let nav = egui::Panel::left("settings_nav")
            .resizable(false)
            .exact_size(SETTINGS_NAV)
            .frame(list_frame)
            .show_separator_line(false)
            .show(root, |ui| {
                ui::panel_header(ui, "Settings", None);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (k, (title, sections)) in groups.iter().enumerate() {
                    ui::nav_group(ui, title, k == 0);
                    for s in sections {
                        if ui::nav_item(ui, s.icon, s.name, page == s.page, s.dot).clicked() {
                            page = s.page;
                        }
                    }
                }
            })
            .response
            .rect;
        ctx.layer_painter(egui::LayerId::background()).vline(
            nav.right() - 0.5,
            nav.y_range(),
            line,
        );

        // The list of the plugins, at the right of the sections.
        if plugins {
            let sub = egui::Panel::left("settings_sub")
                .resizable(false)
                .exact_size(SETTINGS_SUB)
                .frame(list_frame)
                .show_separator_line(false)
                .show(root, |ui| self.plugin_list(ui))
                .response
                .rect;
            ctx.layer_painter(egui::LayerId::background()).vline(
                sub.right() - 0.5,
                sub.y_range(),
                line,
            );
        }

        // The page, in the rest of the window.
        let title = match page {
            SettingsPage::Plugins => self.pick_title(),
            _ => (groups.iter().flat_map(|g| &g.1))
                .find(|s| s.page == page)
                .map_or(String::new(), |s| s.name.to_string()),
        };
        let area = egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(ui::c().panel)
                    .inner_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: PAD,
                        bottom: 0,
                    }),
            )
            .show(root, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(PAD, 0))
                    .show(ui, |ui| {
                        ui::panel_header(ui, &title, None);
                    });
                ui.spacing_mut().scroll.bar_outer_margin = ui::BAR_INSET;
                ui::scroll(ui, PAD, |ui| {
                    // The cards have a width that is easy to read in a wide
                    // window.
                    let width = ui.available_width().min(SETTINGS_PAGE);
                    let down = egui::Layout::top_down(egui::Align::Min);
                    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), down, |ui| {
                        ui.set_width(width);
                        self.settings_page_content(ui, page, &mut edit, &probe, running);
                        // Room below the last card: the message at the
                        // bottom right does not cover a control.
                        ui.add_space(64.0);
                    });
                });
            })
            .response
            .rect;
        self.settings_page = page;

        // The auto save, its message and its Undo.
        let changed = edit != before || self.plugin_edit != plugins_before;
        self.settings_autosave(ctx, &edit, changed, close);
        undo |= self.settings_message_box(ctx, area);
        if undo && !close {
            self.undo_settings(ctx, &mut edit);
        }
        self.market_window(ctx);
        if close {
            self.market = None;
        } else {
            self.cfg_edit = Some(edit);
        }
    }

    /// The cards of the page `page`.
    pub(crate) fn settings_page_content(
        &mut self,
        ui: &mut egui::Ui,
        page: SettingsPage,
        edit: &mut AppSettings,
        probe: &Option<openscad::Probe>,
        running: bool,
    ) {
        let gap = |ui: &mut egui::Ui| ui.add_space(8.0);
        match page {
            SettingsPage::General => {
                ui::card(ui, |ui| {
                    ui::section(ui, "Appearance");
                    ui.add_space(4.0);
                    theme_row(ui, edit);
                    text_size_row(ui, edit);
                });
                gap(ui);
                ui::card(ui, |ui| sets_settings(ui, edit));
                gap(ui);
                ui::card(ui, |ui| project_settings(ui, edit));
                gap(ui);
                ui::card(ui, |ui| update_settings(ui, edit));
            }
            SettingsPage::OpenScad => {
                ui::card(ui, |ui| openscad_settings(ui, edit, probe));
                gap(ui);
                ui::card(ui, |ui| editor_settings(ui, edit));
            }
            SettingsPage::Mcp => {
                crate::app::settings_mcp::mcp_page(ui, edit, running, &mut self.mcp_guide);
            }
            SettingsPage::Plugins => self.plugin_page(ui, edit),
            SettingsPage::Privacy => {
                ui::card(ui, |ui| privacy_settings(ui, &mut self.privacy));
            }
        }
    }
}

/// Pages of the Settings window. The page Plugins has a second list: the
/// printer and the plugins (`settings_plugins.rs`).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum SettingsPage {
    General,
    OpenScad,
    Mcp,
    Plugins,
    Privacy,
}

impl App {
    pub(crate) fn open_settings(&mut self) {
        self.cfg_edit = Some(self.cfg.clone());
        self.privacy = PrivacyEdit::current();
        self.mcp_guide.copied = None;
        // The auto save saved all changes at the last close.
        self.plugin_edit.clear();
        self.settings_save = settings_save::Autosave::default();
    }
}
