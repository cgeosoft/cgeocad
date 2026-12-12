//! The tabs of the panel at the left of the 3D view: Project, Parameters,
//! Parts and Checks. They are about the selected object. The Model tab at
//! the right is about its selected part (`part_card.rs`). Their strip is at
//! the left edge of the window and has the style of the tab strip at the
//! right edge: the tabs show only an icon, and the tooltip gives the name.
//!
//! - Project: the project card, the Objects list, and the title, the
//!   description and the data of the model of the selected object
//!   (`project_panel.rs`).
//! - Parameters: the offers of plugins, the parameter sets and the
//!   Customizer parameters. The bar at the bottom has the figures of the
//!   build, Auto build and Build.
//! - Parts: Part colors and Explode for all parts of the object, then the
//!   Parts list of a model with marks (`marks_ui.rs`).
//! - Checks: the checks of a model with marks (`marks_ui.rs`).
//!
//! The plugins that the models of the project need show above each tab
//! (`plugin_notices.rs`).
//!
//! The open tab persists with the egui memory, as the width of the panel.
//! A model that is open alone keeps its own open tab, and starts on the
//! Parameters tab. A project starts on the Project tab.

use crate::app::short_text::{is_link, link_field, path_field};
use crate::app::{App, humanize};
use crate::ui;
use eframe::egui::{self, RichText};

/// A tab of the panel at the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeftTab {
    Project,
    Params,
    Parts,
    Checks,
}

/// The tabs in the order of the strip.
const TABS: [LeftTab; 4] = [
    LeftTab::Project,
    LeftTab::Params,
    LeftTab::Parts,
    LeftTab::Checks,
];

/// The width of the names in the data of the Project tab.
const KEY_WIDTH: f32 = 88.0;

impl LeftTab {
    /// The name in the egui memory.
    pub(crate) fn name(self) -> &'static str {
        match self {
            LeftTab::Project => "project",
            LeftTab::Params => "params",
            LeftTab::Parts => "parts",
            LeftTab::Checks => "checks",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            LeftTab::Project => "Project",
            LeftTab::Params => "Parameters",
            LeftTab::Parts => "Parts",
            LeftTab::Checks => "Checks",
        }
    }

    /// The name below the icon in the strip. It is shorter than `label`
    /// when the full name does not fit the width of the tab.
    pub(crate) fn strip_label(self) -> &'static str {
        match self {
            LeftTab::Params => "Params",
            t => t.label(),
        }
    }

    pub(crate) fn icon(self) -> ui::Icon {
        match self {
            LeftTab::Project => ui::Icon::Folder,
            LeftTab::Params => ui::Icon::Sliders,
            LeftTab::Parts => ui::Icon::List,
            LeftTab::Checks => ui::Icon::Check,
        }
    }
}

/// The place of the open tab in the egui memory. A model that is open
/// alone (`single`) has its own place, so that it opens on its own tab.
fn memory_id(single: bool) -> egui::Id {
    egui::Id::unique(if single {
        "left-tab-single"
    } else {
        "left-tab"
    })
}

/// The tab when no tab is stored: Parameters for a model that is open
/// alone, the Project tab for a project.
fn default_tab(single: bool) -> LeftTab {
    if single {
        LeftTab::Params
    } else {
        LeftTab::Project
    }
}

/// The open tab. `single` is true for a model that is open alone.
fn open_tab(ctx: &egui::Context, single: bool) -> LeftTab {
    let name = ctx.data_mut(|d| d.get_persisted::<String>(memory_id(single)));
    (TABS.into_iter())
        .find(|t| name.as_deref() == Some(t.name()))
        .unwrap_or_else(|| default_tab(single))
}

/// The name of the open tab.
pub(crate) fn open_tab_name(ctx: &egui::Context, single: bool) -> &'static str {
    open_tab(ctx, single).name()
}

fn store_tab(ctx: &egui::Context, single: bool, tab: LeftTab) {
    ctx.data_mut(|d| d.insert_persisted(memory_id(single), tab.name().to_string()));
}

/// One row of data: the name at the left, the value wraps at the right.
pub(crate) fn field(ui: &mut egui::Ui, key: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_top(|ui| {
        let size = egui::vec2(KEY_WIDTH, 18.0);
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(size, ltr, |ui| {
            ui.set_width(KEY_WIDTH);
            ui.label(ui::dim(key));
        });
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    });
}

/// One row of data with a text. A web address shows as a short link
/// (`short_text::link_field`).
pub(crate) fn text_field(ui: &mut egui::Ui, key: &str, value: &str) {
    if is_link(value) {
        link_field(ui, key, value);
        return;
    }
    field(ui, key, |ui| {
        ui.add(egui::Label::new(value).wrap());
    });
}

impl App {
    /// The header of a card of the panel at the left: the title with a
    /// chevron, an info icon that shows `info` on hover, and a dim `note`
    /// at the right. A click opens or closes the card. Returns true when
    /// the card is open.
    pub(crate) fn left_card(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        note: &str,
        info: &str,
    ) -> bool {
        self.card_fold(ui, &format!("left/{title}"), title, note, info, true)
    }

    /// The strip at the left edge of the window. A click on a tab opens it
    /// and shows the panel when it is hidden.
    /// Opens the tab number `n` of the left panel (0 is the Project tab),
    /// as a click on the tab does. Without a project, the panel has no
    /// tabs.
    pub(crate) fn open_left_tab(&mut self, ctx: &egui::Context, n: usize) {
        let (Some(&tab), true) = (TABS.get(n), self.project.is_some()) else {
            return;
        };
        store_tab(ctx, self.single_model(), tab);
        self.params_dock.set_open(true);
    }

    pub(crate) fn left_strip(&mut self, ui: &mut egui::Ui) {
        let single = self.single_model();
        let open = open_tab(ui.ctx(), single);
        let warnings = cgeocad_session::marked::warnings(&self.shown_checks());
        ui.spacing_mut().item_spacing.y = 6.0;
        // The Settings tab is at the bottom of the strip, also without a
        // project. While the Settings view shows, no other tab is on.
        let settings = self.settings_shown;
        let tabs: &[LeftTab] = if self.project.is_some() { &TABS } else { &[] };
        for &t in tabs {
            // The tooltip has the key of the tab: 1 to 4.
            let key = TABS.iter().position(|x| *x == t).map_or(0, |i| i + 1);
            let name = match t {
                LeftTab::Checks if warnings > 0 => {
                    let n = crate::app::plural_of(warnings, "warning", "warnings");
                    format!("{} ({key}), {n}", t.label())
                }
                _ => format!("{} ({key})", t.label()),
            };
            let label = self.strip_names.then_some(t.strip_label());
            let on = t == open && !settings;
            let r = ui::left_strip_tab(ui, t.icon(), &name, label, on);
            if t == LeftTab::Checks && warnings > 0 {
                // A dot at the top right tells that the model has warnings.
                let at = r.rect.right_top() + egui::vec2(-8.0, 8.0);
                let p = ui.painter();
                p.circle_filled(at, 4.5, ui::c().bg);
                p.circle_filled(at, 3.5, ui::c().warning);
            }
            if t == LeftTab::Params && t != open && self.offers_wait() {
                // A dot tells that an offer of a plugin waits in the tab.
                let at = r.rect.right_top() + egui::vec2(-8.0, 8.0);
                let p = ui.painter();
                p.circle_filled(at, 4.5, ui::c().bg);
                p.circle_filled(at, 3.5, ui::ACCENT);
            }
            if r.clicked() {
                store_tab(ui.ctx(), single, t);
                self.params_dock.set_open(true);
                // A tab leaves the Settings view.
                self.settings_leave = settings;
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            let label = self.strip_names.then_some("Settings");
            let gear = ui::left_strip_tab(ui, ui::Icon::Gear, "Settings (Ctrl+,)", label, settings);
            if gear.clicked() {
                if settings {
                    self.settings_leave = true;
                } else {
                    self.open_settings();
                }
            }
        });
    }

    /// The content of the panel at the left: the header with the name of
    /// the open tab, then the tab.
    pub(crate) fn left_panel(&mut self, ui: &mut egui::Ui) {
        // The handle of the panel is at its right edge.
        ui.spacing_mut().scroll.bar_outer_margin = ui::BAR_INSET;
        let tab = open_tab(ui.ctx(), self.single_model());
        // The bar of the build at the bottom of the Parameters tab, before
        // the tab, so that the tab gets the height above it. It goes to the
        // edges of the panel.
        if tab == LeftTab::Params && (self.info.is_some() || self.file.is_some()) {
            let frame = egui::Frame::NONE
                .fill(ui::c().card)
                .inner_margin(egui::Margin::symmetric(ui::PANEL_PAD, 14));
            let r = egui::Panel::bottom("params_bar")
                .frame(frame)
                .show_separator_line(false)
                .show(ui, |ui| self.model_bar(ui))
                .response;
            let line = egui::Stroke::new(1.0_f32, ui::c().line);
            ui.painter().hline(r.rect.x_range(), r.rect.top(), line);
        }
        let key = format!("left/{}", tab.name());
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                self.fold_panel(ui, &key, tab.label(), |me, ui| {
                    // The plugins that the project needs show above each
                    // tab.
                    if me.needed_notices_wait() {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::symmetric(ui::PANEL_PAD, 0))
                            .show(ui, |ui| me.needed_notices(ui));
                    }
                    match tab {
                        LeftTab::Project => me.project_tab(ui),
                        LeftTab::Params => me.param_panel(ui),
                        LeftTab::Parts => me.parts_tab(ui),
                        LeftTab::Checks => me.checks_tab(ui),
                    }
                });
            });
    }

    /// The Project tab: the project card and the Objects list, then the
    /// selected object. A model shows its name and description, all fields
    /// of its data, its files and its counts. Without a title, the name is
    /// the file name.
    pub(crate) fn project_tab(&mut self, ui: &mut egui::Ui) {
        ui::scroll(ui, ui::PANEL_PAD, |ui| {
            self.project_card(ui);
            ui.add_space(4.0);
            self.objects_card(ui);
            ui.add_space(4.0);
            if self.file.is_some() {
                self.model_cards(ui);
            } else {
                self.object_card(ui);
            }
        });
    }

    /// The cards of the model of the selected `scad` object.
    pub(crate) fn model_cards(&mut self, ui: &mut egui::Ui) {
        let Some(file) = self.file.clone() else {
            return;
        };
        let meta = self.def.meta.clone();
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let name = meta.title.clone().unwrap_or_else(|| stem.into_owned());
        let plugins: Vec<String> = (self.def.plugins.iter())
            .map(|(id, version)| {
                let reg = self.plugins.host.registry();
                let title = reg.get(id).map_or(id.as_str(), |p| &p.manifest.name);
                format!("{title} {version}")
            })
            .collect();
        ui::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(egui::Label::new(RichText::new(&name).size(15.0).strong()).wrap());
            match &meta.description {
                Some(d) => {
                    let d = RichText::new(d).size(12.5).color(ui::c().dim);
                    ui.add(egui::Label::new(d).wrap())
                }
                None => ui.label(ui::dim("The model has no description.")),
            };
        });
        ui.add_space(4.0);
        let (mut edit, mut folder, mut copied) = (false, false, false);
        ui::card(ui, |ui| {
            if !self.left_card(ui, "Details", "", "") {
                return;
            }
            ui.spacing_mut().item_spacing.y = 8.0;
            for (k, v) in &meta.other {
                text_field(ui, &humanize(k), v);
            }
            text_field(ui, "Object", &self.object);
            copied = path_field(ui, "File", &file);
            // The two buttons use the width of the card: they do not fit
            // in the column of the values.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                edit = ui
                    .add(ui::secondary("Edit source"))
                    .on_hover_text("Open the .scad file in a text editor")
                    .clicked();
                folder = ui
                    .add(ui::secondary("Show in folder"))
                    .on_hover_text("Show the file in the file manager")
                    .clicked();
            });
            text_field(ui, "Data", &self.data_label());
            text_field(ui, "Parameters", &self.params.len().to_string());
            text_field(ui, "Sets", &self.sets.len().to_string());
            if !plugins.is_empty() {
                field(ui, "Plugins", |ui| {
                    for p in &plugins {
                        ui.add(egui::Label::new(p).wrap());
                    }
                });
            }
        });
        if edit {
            self.edit_source();
        }
        if folder {
            self.show_in_folder();
        }
        if copied {
            self.path_copied(&file);
        }
    }

    /// The message after a click on the copy button of a path.
    pub(crate) fn path_copied(&mut self, path: &std::path::Path) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let text = format!("Copied the path of {name}");
        self.toast = Some((text, std::time::Instant::now()));
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/left_tabs.rs"]
mod tests;
