//! The tab registry: the tabs of the tab strip at the right edge of the
//! window. Each tab has an id, a label, an icon, a key and an owner.
//!
//! The standard tabs come first: Model, Optimize and Render. The core owns
//! the Model tab. The core also owns the Optimize and the Render tab until
//! the print preparation and the photo become plugins. Their ids already
//! have the names of these plugins. The tabs of the included plugins come
//! after the standard tabs, in the order of the plugin registry.
//!
//! The id of a tab is `model` or `<plugin>/<tab>`. The names of the models
//! file, the CLI and the MCP tools stay: `model`, `optimize` and `render`,
//! and the old names `slice` and `photo` (before 0.7).

use crate::app::plugin_tabs::PluginTab;
use crate::telemetry::Screen;
use crate::ui;
use eframe::egui;

/// The id of the Model tab.
pub(crate) const MODEL: &str = "model";
/// The id of the Optimize tab: the print preparation and the slice preview.
pub(crate) const OPTIMIZE: &str = "print-prep/optimize";
/// The id of the Render tab: the path traced photo.
pub(crate) const RENDER: &str = "render/render";

/// What the 3D view shows while a tab is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabView {
    /// The model: the Model tab and the plugin tabs.
    Model,
    /// The print plate on the bed: the Optimize tab.
    Plate,
    /// The photo: the Render tab.
    Photo,
}

/// Who draws a tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    Core,
    /// A plugin, by plugin id.
    Plugin(String),
}

/// One tab of the strip.
#[derive(Clone)]
pub(crate) struct Entry {
    /// `model` or `<plugin>/<tab>`.
    pub id: String,
    /// The id of the tab in its owner, for example `beams`.
    pub tab: String,
    pub label: String,
    pub icon: ui::Icon,
    /// The key that opens the tab. The same key again goes back to the
    /// Model tab.
    pub key: Option<egui::Key>,
    pub owner: Owner,
    /// A tab of the standard set. The View menu lists it, and the strip
    /// shows it above the line.
    pub standard: bool,
}

impl Entry {
    /// The tooltip in the strip: the label, and the key in brackets.
    pub fn tooltip(&self) -> String {
        match self.key {
            Some(k) => format!("{} ({})", self.label, k.name()),
            None => self.label.clone(),
        }
    }
}

/// A tab of the standard set.
struct Standard {
    id: &'static str,
    /// The id of the tab in its owner.
    tab: &'static str,
    /// The name in `models.json`, the CLI and the MCP tools.
    name: &'static str,
    /// Old names that also give this tab.
    aliases: &'static [&'static str],
    label: &'static str,
    icon: ui::Icon,
    key: Option<egui::Key>,
    view: TabView,
    screen: Screen,
}

const STANDARD: [Standard; 3] = [
    Standard {
        id: MODEL,
        tab: "model",
        name: "model",
        aliases: &[],
        label: "Model",
        icon: ui::Icon::Cube,
        key: None,
        view: TabView::Model,
        screen: Screen::Model,
    },
    Standard {
        id: OPTIMIZE,
        tab: "optimize",
        name: "optimize",
        aliases: &["slice"],
        label: "Optimize",
        icon: ui::Icon::Nozzle,
        key: Some(egui::Key::O),
        view: TabView::Plate,
        screen: Screen::Optimize,
    },
    Standard {
        id: RENDER,
        tab: "render",
        name: "render",
        aliases: &["photo"],
        label: "Render",
        icon: ui::Icon::Camera,
        key: Some(egui::Key::R),
        view: TabView::Photo,
        screen: Screen::Render,
    },
];

fn standard(id: &str) -> Option<&'static Standard> {
    STANDARD.iter().find(|s| s.id == id)
}

/// The tabs of the strip: the standard tabs, then `plugins`, the tabs of
/// the included plugins.
pub(crate) fn registry(plugins: &[PluginTab]) -> Vec<Entry> {
    let core = STANDARD.iter().map(|s| Entry {
        id: s.id.to_string(),
        tab: s.tab.to_string(),
        label: s.label.to_string(),
        icon: s.icon,
        key: s.key,
        owner: Owner::Core,
        standard: true,
    });
    let extra = plugins.iter().map(|t| Entry {
        id: format!("{}/{}", t.plugin, t.id),
        tab: t.id.clone(),
        label: t.title.clone(),
        icon: icon_of(t),
        key: None,
        owner: Owner::Plugin(t.plugin.clone()),
        standard: false,
    });
    core.chain(extra).collect()
}

/// The icon of a plugin tab: the icon of its manifest, else the first
/// letter of its title.
fn icon_of(t: &PluginTab) -> ui::Icon {
    ui::Icon::named(&t.icon).unwrap_or_else(|| {
        let first = t.title.chars().next();
        ui::Icon::Letter(first.map_or('?', |c| c.to_ascii_uppercase()))
    })
}

/// The id of the standard tab with the name `name` of the models file, the
/// CLI or the MCP tools. The old names `slice` and `photo` give the
/// Optimize and the Render tab.
pub(crate) fn from_name(name: &str) -> Option<&'static str> {
    (STANDARD.iter())
        .find(|s| s.name == name || s.aliases.contains(&name))
        .map(|s| s.id)
}

/// True when `id` is a standard tab: Model, Optimize or Render.
pub(crate) fn is_standard(id: &str) -> bool {
    standard(id).is_some()
}

/// The name of tab `id` for the models file and the MCP tools. A plugin
/// tab shows the model, so its name is `model`, as before the registry.
pub(crate) fn name_of(id: &str) -> &'static str {
    standard(id).map_or("model", |s| s.name)
}

/// What the 3D view shows in tab `id`. A plugin tab shows the model.
pub(crate) fn view_of(id: &str) -> TabView {
    standard(id).map_or(TabView::Model, |s| s.view)
}

/// The screen of the analytics events for tab `id`. A plugin tab shows the
/// model and has the screen of the Model tab. Thus a change to or from a
/// plugin tab sends an event only when the screen changes, as before the
/// registry.
pub(crate) fn screen_of(id: &str) -> Screen {
    standard(id).map_or(Screen::Model, |s| s.screen)
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/tabs.rs"]
mod tests;

use crate::app::{App, Event, plugin_tabs, tabs, telemetry};

impl App {
    /// The tabs of the tab strip: the standard tabs and the tabs of the
    /// plugins that the models of the project include.
    pub(crate) fn tabs(&self) -> Vec<tabs::Entry> {
        tabs::registry(&plugin_tabs::plugin_tabs(
            &self.plugins.host,
            &self.plugins.project_ids,
        ))
    }

    /// The entry of the open tab. A tab that is not in the registry gives
    /// the Model tab.
    pub(crate) fn open_entry(&self) -> tabs::Entry {
        let mut all = self.tabs();
        match all.iter().position(|e| e.id == self.tab) {
            Some(i) => all.swap_remove(i),
            None => all.swap_remove(0),
        }
    }

    /// The id of the tab that the tab strip shows. `None` while the console
    /// shows: the console is not in the registry.
    pub(crate) fn shown_tab(&self) -> Option<&str> {
        (!self.show_log).then_some(self.tab.as_str())
    }

    /// What the 3D view shows: the view of the open tab, also while the
    /// console shows.
    pub(crate) fn tab_view(&self) -> TabView {
        tabs::view_of(&self.tab)
    }

    /// Opens tab `id` of the registry and closes the console.
    pub(crate) fn open_tab(&mut self, id: &str) {
        let screen = tabs::screen_of(id);
        if screen != tabs::screen_of(&self.tab) {
            telemetry::event(Event::ViewChanged { view: screen });
        }
        let plate = |v: TabView| v == TabView::Plate;
        let refit = plate(tabs::view_of(id)) != plate(self.tab_view());
        self.tab = id.to_string();
        self.show_log = false;
        self.side_dock.set_open(true);
        // The Optimize tab shows the bed, the other tabs the model.
        if refit {
            self.fit();
        }
    }
}
