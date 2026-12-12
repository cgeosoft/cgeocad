//! The section Plugins of the Settings view. A second list at the right of
//! the sections has the printer, the plugins that CgeoCAD has (in the app
//! and installed), and the button that opens the install window
//! (`plugin_market.rs`). The page shows the selected row of the list.
//! The changes of a plugin page wait in `plugin_edit` for the auto save
//! (`settings_save.rs`).

use crate::app::settings_pages::printer_settings;
use crate::app::*;
use cgeocad_plugin_host::PluginHost;
use cgeocad_session::plugin_store::{self as ps, Origin};
use cgeocad_session::plugins as sp;

/// A row of the list of the plugins.
#[derive(Clone, PartialEq)]
pub(crate) enum Pick {
    /// The default print area of the printer. It is a part of the app.
    Printer,
    /// A plugin, by id.
    Plugin(String),
}

/// A plugin of the list.
struct Row {
    id: String,
    name: String,
    description: String,
    licence: String,
    icon: ui::Icon,
    /// The versions that CgeoCAD has, the oldest first.
    versions: Vec<ps::Available>,
}

impl Row {
    /// The short line below the name: the newest version and its origin.
    pub(crate) fn note(&self) -> String {
        match self.versions.last() {
            Some(a) if a.origin == Origin::Builtin => format!("{} · in the app", a.version),
            Some(a) => format!("{} · installed", a.version),
            None => "No version".to_string(),
        }
    }
}

/// The icon of a plugin: the icon of its first tab, else the first letter
/// of its name.
fn icon_of(m: &cgeocad_plugin_api::Manifest) -> ui::Icon {
    (m.tabs.iter())
        .find_map(|t| ui::Icon::named(&t.icon))
        .unwrap_or_else(|| ui::Icon::Letter(m.name.chars().next().unwrap_or('?')))
}

/// The plugins that CgeoCAD has: the plugins of the app, then the plugins
/// that are only installed, by id.
fn rows(host: &PluginHost) -> Vec<Row> {
    let mut out: Vec<Row> = (host.registry().packages().iter())
        .map(|p| Row {
            id: p.id().to_string(),
            name: p.manifest.name.clone(),
            description: p.manifest.description.clone(),
            licence: p.manifest.license.clone(),
            icon: icon_of(&p.manifest),
            versions: Vec::new(),
        })
        .collect();
    if let Some(store) = ps::store() {
        for id in store.ids() {
            if out.iter().any(|r| r.id == id) {
                continue;
            }
            let Some(m) = store.versions(&id).last().map(|i| i.manifest.clone()) else {
                continue;
            };
            out.push(Row {
                id,
                icon: icon_of(&m),
                name: m.name,
                description: m.description,
                licence: m.license,
                versions: Vec::new(),
            });
        }
    }
    for r in &mut out {
        r.versions = ps::available(&r.id);
    }
    out
}

/// The first plugin of the list, else the printer: the row that the
/// command Plugin settings selects.
pub(crate) fn first_plugin(host: &PluginHost) -> Pick {
    (host.registry().packages().first()).map_or(Pick::Printer, |p| Pick::Plugin(p.id().to_string()))
}

impl App {
    /// The name of the selected row of the list, for the title of the page.
    pub(crate) fn pick_title(&self) -> String {
        match &self.settings_pick {
            Pick::Printer => "Printer".to_string(),
            Pick::Plugin(id) => (self.plugins.host.registry().get(id))
                .map(|p| p.manifest.name.clone())
                .or_else(|| {
                    let s = ps::store()?;
                    s.versions(id).last().map(|i| i.manifest.name.clone())
                })
                .unwrap_or_else(|| id.clone()),
        }
    }

    /// The second list of the section Plugins: the printer, the plugins,
    /// and Install plugins at the bottom.
    pub(crate) fn plugin_list(&mut self, ui: &mut egui::Ui) {
        let rows = rows(&self.plugins.host);
        let bar = egui::Panel::bottom("settings_sub_bar")
            .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                left: 0,
                right: 0,
                top: 10,
                bottom: 0,
            }))
            .show_separator_line(false)
            .show(ui, |ui| {
                let size = Vec2::new(ui.available_width(), 34.0);
                ui.add_sized(size, ui::secondary("Install plugins…"))
                    .on_hover_text("Install a plugin from a folder on this computer")
                    .clicked()
            });
        if bar.inner {
            self.open_market();
        }
        ui::panel_header(ui, "Plugins", None);
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui::nav_group(ui, "Print", true);
                let on = self.settings_pick == Pick::Printer;
                if ui::nav_item_note(ui, ui::Icon::Nozzle, "Printer", "Default print area", on)
                    .clicked()
                {
                    self.settings_pick = Pick::Printer;
                }
                ui::nav_group(ui, "Installed", false);
                for r in &rows {
                    let on = self.settings_pick == Pick::Plugin(r.id.clone());
                    let row = ui::nav_item_note(ui, r.icon, &r.name, &r.note(), on);
                    if row.on_hover_text(&r.description).clicked() {
                        self.settings_pick = Pick::Plugin(r.id.clone());
                    }
                }
            });
    }

    /// The page of the selected row of the list of the plugins.
    pub(crate) fn plugin_page(&mut self, ui: &mut egui::Ui, edit: &mut AppSettings) {
        let id = match self.settings_pick.clone() {
            Pick::Printer => {
                ui::card(ui, |ui| printer_settings(ui, edit));
                return;
            }
            Pick::Plugin(id) => id,
        };
        let Some(row) = rows(&self.plugins.host).into_iter().find(|r| r.id == id) else {
            ui.label(ui::dim("CgeoCAD does not have this plugin."));
            return;
        };
        ui::card(ui, |ui| about_card(ui, &row, &self.plugins.host));
        ui.add_space(8.0);
        let host = &mut self.plugins.host;
        if host.registry().get(&id).is_none() {
            ui::card(ui, |ui| {
                ui::section(ui, "Settings");
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(ui::dim(
                        "The settings of this plugin show when the open model includes it.",
                    ))
                    .wrap(),
                );
            });
            return;
        }
        // The user settings can have changed in another window.
        let mut l = host.layers(&id);
        if let Some(u) = sp::user_settings().get(&id).and_then(|v| v.as_object())
            && l.user != *u
        {
            l.user = u.clone();
            host.set_layers(&id, l);
        }
        let mut staged = std::mem::take(&mut self.plugin_edit);
        let none = host.setting_list(&id).map_or(true, |l| l.is_empty());
        ui::card(ui, |ui| {
            ui::section(ui, "Settings");
            ui.add_space(4.0);
            if none {
                ui.label(ui::dim("This plugin has no settings."));
                return;
            }
            ui.add(
                egui::Label::new(ui::dim(
                    "The values for all models. A model can have its own values in its data: \
                     they win.",
                ))
                .wrap(),
            );
            ui.add_space(4.0);
            crate::app::plugin_tabs::settings_page(ui, host, &id, &mut staged);
        });
        self.plugin_edit = staged;
    }
}

/// The card with the facts of a plugin: what it does, its versions, its
/// licence, and if the model of the selected object includes it.
fn about_card(ui: &mut egui::Ui, row: &Row, host: &PluginHost) {
    ui::section(ui, "About");
    ui.add_space(4.0);
    if !row.description.is_empty() {
        ui.add(egui::Label::new(&row.description).wrap());
        ui.add_space(6.0);
    }
    let versions: Vec<String> = (row.versions.iter())
        .map(|a| match a.origin {
            Origin::Builtin => format!("{} (in the app)", a.version),
            Origin::Installed { .. } => format!("{} (installed)", a.version),
        })
        .collect();
    let used = if host.active().contains(&row.id) {
        "Yes"
    } else {
        "No"
    };
    let facts = [
        ("Versions", versions.join(", ")),
        ("Licence", row.licence.clone()),
        ("Id", row.id.clone()),
        ("In the selected model", used.to_string()),
    ];
    egui::Grid::new(("plugin_facts", &row.id))
        .num_columns(2)
        .spacing(Vec2::new(16.0, 4.0))
        .show(ui, |ui| {
            for (name, value) in facts {
                if value.is_empty() {
                    continue;
                }
                ui.label(ui::dim(name));
                ui.label(RichText::new(value).size(13.0));
                ui.end_row();
            }
        });
}
