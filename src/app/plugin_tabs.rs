//! The panels of the plugins in the window: tabs, cards and own windows. For each panel it keeps the last
//! widget tree and the plugin state, calls `panel` and `event` through the host, and shows a fault with a
//! Restart button.
//!
//! What the app must do after a frame comes out as [`Request`]s: open a window, save a document, run an
//! action, select facts in the 3D view, write settings and unit values into the data of the model.

// The widget code is in files next to this one, so that `app.rs` needs one `mod` line only.
#[path = "plugin_drawing.rs"]
mod plugin_drawing;
#[path = "plugin_image.rs"]
mod plugin_image;
#[path = "plugin_settings.rs"]
mod plugin_settings;
#[path = "plugin_table.rs"]
mod plugin_table;
#[path = "plugin_ui.rs"]
pub(crate) mod plugin_ui;

pub(crate) use plugin_settings::settings_page;

use crate::ui;
use cgeocad_plugin_api::{Event, EventKind, Level, Widget};
use cgeocad_plugin_host::{PluginHost, SettingChange, StepsChange, UnitChange};
use eframe::egui;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// What the app must do because of a panel.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Request {
    /// Open an own window of the plugin.
    OpenWindow { plugin: String, window: String },
    /// Make a document and save it (a save dialog, then `PluginHost::document` and `write_pages`).
    Document { plugin: String, id: String },
    /// Run an action of the manifest.
    Action { plugin: String, id: String },
    /// Select these facts in the 3D view.
    Select { facts: Vec<u32> },
    /// Write these settings into the `settings` of the data of the model.
    Settings(Vec<SettingChange>),
    /// Write these unit values into `units` of the data of the model and build again.
    Units(Vec<UnitChange>),
    /// Put these steps of a plugin into the steps of the selected object and build again.
    Steps(StepsChange),
}

/// One panel: a tab, a card or a window of a plugin.
#[derive(Default)]
struct View {
    state: Value,
    tree: Option<Widget>,
    generation: u64,
    error: Option<String>,
    stale: bool,
}

/// The panels of all plugins.
#[derive(Default)]
pub(crate) struct PluginPanels {
    views: BTreeMap<(String, String), View>,
    windows: Vec<(String, String)>,
    generation: u64,
    requests: Vec<Request>,
    /// The events of the last frames, newest last. The preview shows them.
    pub log: Vec<String>,
}

/// A tab of an included plugin.
pub(crate) struct PluginTab {
    pub plugin: String,
    pub id: String,
    pub title: String,
    /// The icon name of the manifest. Can be empty.
    pub icon: String,
}

/// The tabs of the included plugins, in the order of the registry. The tab registry (`tabs.rs`) puts
/// them after the standard tabs. `also` are the plugins of the other models of the project: their tabs
/// stay in the strip when the selected object does not include them, so that the strip does not change
/// with the selection.
pub(crate) fn plugin_tabs(host: &PluginHost, also: &[String]) -> Vec<PluginTab> {
    let active = host.active();
    let mut ids: Vec<&str> = Vec::new();
    for p in host.registry().packages() {
        let id = p.id();
        let wanted = active.iter().any(|a| a == id) || also.iter().any(|a| a == id);
        if wanted && !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids.into_iter()
        .filter_map(|id| host.registry().get(id))
        .flat_map(|p| {
            p.manifest.tabs.iter().map(|t| PluginTab {
                plugin: p.id().to_string(),
                id: t.id.clone(),
                title: t.title.clone(),
                icon: t.icon.clone(),
            })
        })
        .collect()
}

/// Finds a widget with an id in a tree.
fn find<'a>(w: &'a Widget, id: &str) -> Option<&'a Widget> {
    let own = match w {
        Widget::Number { id: i, .. }
        | Widget::Choice { id: i, .. }
        | Widget::Toggle { id: i, .. }
        | Widget::Color { id: i, .. }
        | Widget::Button { id: i, .. }
        | Widget::Table { id: i, .. }
        | Widget::List { id: i, .. }
        | Widget::Tabs { id: i, .. }
        | Widget::Drawing { id: i, .. } => Some(i.as_str()),
        Widget::Text { id: i, .. } | Widget::Image { id: i, .. } => i.as_deref(),
        _ => None,
    };
    if own == Some(id) {
        return Some(w);
    }
    match w {
        Widget::Column { items } | Widget::Card { items, .. } => {
            items.iter().find_map(|i| find(i, id))
        }
        Widget::Row { item, .. } => find(item, id),
        Widget::Tabs { tabs, .. } => tabs.iter().flat_map(|t| &t.items).find_map(|i| find(i, id)),
        _ => None,
    }
}

impl PluginPanels {
    /// Marks all panels as old: the next frame asks the plugins again. Call it after `PluginHost::update`.
    pub fn refresh(&mut self) {
        self.views.values_mut().for_each(|v| v.stale = true);
    }

    /// Sets one key of the state of a panel, for example the unit of the
    /// Cabinet card. A new value asks the plugin again.
    pub fn set_state(&mut self, plugin: &str, panel: &str, key: &str, value: Value) {
        let v = self
            .views
            .entry((plugin.to_string(), panel.to_string()))
            .or_default();
        if !v.state.is_object() {
            v.state = json!({});
        }
        if v.state.get(key) != Some(&value) {
            v.state[key] = value;
            v.stale = true;
        }
    }

    /// Opens an own window of a plugin.
    pub fn open_window(&mut self, plugin: &str, window: &str) {
        let k = (plugin.to_string(), window.to_string());
        if !self.windows.contains(&k) {
            self.windows.push(k);
        }
    }

    /// The requests of the last frames.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// Sends a click in the 3D view (`pick` with the fact) to all open panels.
    pub fn pick(&mut self, host: &mut PluginHost, fact: u32) {
        let keys: Vec<(String, String)> = self.views.keys().cloned().collect();
        for (plugin, panel) in keys {
            let e = Event {
                id: String::new(),
                kind: EventKind::Pick { fact },
            };
            self.send(host, &plugin, &panel, e);
        }
    }

    fn ask(&mut self, host: &mut PluginHost, plugin: &str, panel: &str) {
        self.generation += 1;
        let generation = self.generation;
        let v = self.views.entry((plugin.into(), panel.into())).or_default();
        match host.panel(plugin, panel, &v.state) {
            Ok(p) => {
                v.state = p.state;
                v.tree = Some(p.root);
                v.error = None;
            }
            Err(e) => v.error = Some(e.to_string()),
        }
        v.generation = generation;
        v.stale = false;
    }

    /// The requests of the host for an event, before the plugin gets it.
    fn requests_of(&mut self, host: &PluginHost, plugin: &str, tree: Option<&Widget>, e: &Event) {
        let Some(p) = host.registry().get(plugin) else {
            return;
        };
        let m = &p.manifest;
        let w = tree.and_then(|t| find(t, &e.id));
        match (&e.kind, w) {
            (
                EventKind::Click,
                Some(Widget::Button {
                    action: Some(a), ..
                }),
            ) => {
                if m.documents.iter().any(|d| d.id == *a) {
                    self.requests.push(Request::Document {
                        plugin: plugin.into(),
                        id: a.clone(),
                    });
                } else if m.actions.iter().any(|x| x.id == *a) {
                    self.requests.push(Request::Action {
                        plugin: plugin.into(),
                        id: a.clone(),
                    });
                }
            }
            (
                EventKind::Click,
                Some(Widget::Button {
                    id, action: None, ..
                }),
            ) => {
                if let Some(win) = id.strip_prefix("open-")
                    && m.windows.iter().any(|x| x.id == win)
                {
                    self.requests.push(Request::OpenWindow {
                        plugin: plugin.into(),
                        window: win.into(),
                    });
                    self.open_window(plugin, win);
                }
            }
            (
                EventKind::Select { row },
                Some(Widget::Table { facts, .. } | Widget::List { facts, .. }),
            ) => {
                if let Some(f) = facts.get(*row) {
                    self.requests.push(Request::Select { facts: f.clone() });
                }
            }
            _ => {}
        }
    }

    fn send(&mut self, host: &mut PluginHost, plugin: &str, panel: &str, e: Event) {
        let key = (plugin.to_string(), panel.to_string());
        let tree = self.views.get(&key).and_then(|v| v.tree.clone());
        if !matches!(e.kind, EventKind::Pick { .. }) {
            self.log.push(format!("{plugin}/{panel}: {}", e.to_value()));
            if self.log.len() > 50 {
                self.log.remove(0);
            }
        }
        self.requests_of(host, plugin, tree.as_ref(), &e);
        self.generation += 1;
        let generation = self.generation;
        let state = self
            .views
            .get(&key)
            .map(|v| v.state.clone())
            .unwrap_or(json!({}));
        let answer = host.event(plugin, panel, &e, &state).and_then(|mut p| {
            let c = host.absorb(plugin, &mut p)?;
            Ok((p, c))
        });
        let v = self.views.entry(key).or_default();
        match answer {
            Ok((p, c)) => {
                v.state = p.state;
                v.tree = Some(p.root);
                v.error = None;
                v.generation = generation;
                if !c.settings.is_empty() {
                    self.requests.push(Request::Settings(c.settings));
                }
                if !c.units.is_empty() {
                    self.requests.push(Request::Units(c.units));
                }
                if let Some(s) = c.steps {
                    self.requests.push(Request::Steps(s));
                }
            }
            Err(err) => v.error = Some(err.to_string()),
        }
        // The other panels of the plugin show the same data: ask them again.
        for ((p, id), v) in self.views.iter_mut() {
            if p == plugin && id != panel {
                v.stale = true;
            }
        }
    }

    /// Draws one panel of a plugin into `ui`. A tab gets it inside its scroll area.
    pub fn show(&mut self, ui: &mut egui::Ui, host: &mut PluginHost, plugin: &str, panel: &str) {
        if let Some(f) = host.fault(plugin).cloned() {
            if fault_view(ui, &f.message()) {
                host.restart(plugin);
            }
            if host.fault(plugin).is_none() {
                self.refresh();
            }
            return;
        }
        let key = (plugin.to_string(), panel.to_string());
        if self
            .views
            .get(&key)
            .is_none_or(|v| v.stale || (v.tree.is_none() && v.error.is_none()))
        {
            self.ask(host, plugin, panel);
        }
        let Some(v) = self.views.get(&key) else {
            return;
        };
        if let Some(e) = &v.error {
            notice(ui, Level::Warning, e);
        }
        let Some(tree) = v.tree.clone() else { return };
        let salt = egui::Id::unique(("plugin-panel", plugin, panel));
        // A card of the tab tells which of its values are the values of the
        // settings page.
        let settings = (host.setting_list(plugin))
            .map(|list| cgeocad_plugin_host::shared(&list, &host.layers(plugin)))
            .unwrap_or_default();
        let events = plugin_ui::show_tab(ui, &tree, salt, v.generation, settings);
        for e in events {
            self.send(host, plugin, panel, e);
        }
    }

    /// Draws the open own windows of the plugins as viewports of their own. Where the system has only one
    /// viewport, egui shows them as windows inside the main window.
    pub fn show_windows(&mut self, ctx: &egui::Context, host: &mut PluginHost) {
        let open = self.windows.clone();
        for (plugin, window) in open {
            let title = host
                .registry()
                .get(&plugin)
                .and_then(|p| p.manifest.windows.iter().find(|w| w.id == window))
                .map_or_else(|| window.clone(), |w| w.title.clone());
            let id = egui::ViewportId::from_hash_of(("plugin-window", &plugin, &window));
            let builder = egui::ViewportBuilder::default()
                .with_title(format!("{title} - CgeoCAD"))
                .with_inner_size([960.0, 640.0]);
            let mut close = false;
            ctx.show_viewport_immediate(id, builder, |ctx, class| {
                let body = |ui: &mut egui::Ui, me: &mut Self, host: &mut PluginHost| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            me.show(ui, host, &plugin, &window);
                        });
                };
                if class == egui::ViewportClass::EmbeddedWindow {
                    let mut open = true;
                    egui::Window::new(&title)
                        .id(egui::Id::unique(id))
                        .open(&mut open)
                        .default_size([720.0, 480.0])
                        .show(ctx, |ui| body(ui, self, host));
                    close = !open;
                } else {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE.fill(ui::c().panel).inner_margin(12))
                        .show(ctx, |ui| body(ui, self, host));
                    close = ctx.input(|i| i.viewport().close_requested());
                }
            });
            if close {
                self.windows
                    .retain(|w| *w != (plugin.clone(), window.clone()));
            }
        }
    }
}

fn notice(ui: &mut egui::Ui, level: Level, text: &str) {
    let w = Widget::Notice {
        level,
        text: text.into(),
    };
    plugin_ui::show(ui, &w, egui::Id::unique("plugin-notice"), 0);
}

/// The view of a plugin that stopped: the error and a Restart button. Gives true on a click of Restart.
fn fault_view(ui: &mut egui::Ui, text: &str) -> bool {
    ui::card(ui, |ui| {
        ui::section(ui, "Plugin stopped");
        ui.add_space(4.0);
        notice(ui, Level::Warning, text);
        ui.add_space(6.0);
        ui.label(ui::dim(
            "The model still builds: its geometry comes from OpenSCAD.",
        ));
        ui.add_space(6.0);
        ui.add(ui::primary("Restart")).clicked()
    })
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/plugin_tabs.rs"]
mod tests;
