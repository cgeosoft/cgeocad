//! The settings page of a plugin: the settings of `describe` and the manifest as a widget tree.

use super::widgets as plugin_ui;
use cgeocad_plugin_api::{EventKind, Setting, Widget};
use cgeocad_plugin_host::{PluginHost, SettingChange, SettingType};
use eframe::egui;
use serde_json::Value;

/// The widget tree of a settings page: one row for each setting of the plugin.
pub(crate) fn settings_tree(list: &[Setting], values: &serde_json::Map<String, Value>) -> Widget {
    let items = list
        .iter()
        .map(|s| {
            let v = values.get(&s.key).unwrap_or(&s.default);
            let item = match SettingType::parse(&s.kind) {
                SettingType::Range { min, step, max } => Widget::Number {
                    id: s.key.clone(),
                    value: v.as_f64().unwrap_or(min),
                    min: Some(min),
                    max: Some(max),
                    step: Some(step),
                    unit: s.unit.clone(),
                    style: None,
                },
                SettingType::Choice(c) => Widget::Choice {
                    id: s.key.clone(),
                    value: v.as_str().unwrap_or("").to_string(),
                    options: (c.iter())
                        .map(|o| (o.clone(), s.option_text(o).to_string()))
                        .collect(),
                },
                SettingType::Bool => Widget::Toggle {
                    id: s.key.clone(),
                    value: v.as_bool().unwrap_or(false),
                    label: None,
                },
                _ => Widget::Text {
                    id: Some(s.key.clone()),
                    value: v.as_str().map_or_else(|| v.to_string(), String::from),
                    multiline: false,
                },
            };
            Widget::Row {
                label: s.label.clone(),
                item: Box::new(item),
            }
        })
        .collect();
    Widget::Column { items }
}

/// True when two values of a setting are the same for the user: two numbers with the same amount (`1` and
/// `1.0`), or two equal values.
fn same_value(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() <= 1e-9 * (1.0 + x.abs()),
        _ => a == b,
    }
}

/// Puts the change `c` into the changes that wait for the auto save. It takes the place of a waiting change of
/// the same setting. A change back to `now`, the value of the host, removes the waiting change: nothing is left
/// to save.
pub(crate) fn stage(staged: &mut Vec<SettingChange>, c: SettingChange, now: Option<&Value>) {
    staged.retain(|s| !(s.plugin == c.plugin && s.key == c.key));
    if !now.is_some_and(|v| same_value(v, &c.value)) {
        staged.push(c);
    }
}

/// The values of the plugin `plugin` with the changes that wait for the auto save.
pub(crate) fn with_staged(
    values: &serde_json::Map<String, Value>,
    plugin: &str,
    staged: &[SettingChange],
) -> serde_json::Map<String, Value> {
    let mut out = values.clone();
    for s in staged.iter().filter(|s| s.plugin == plugin) {
        out.insert(s.key.clone(), s.value.clone());
    }
    out
}

/// The settings page of a plugin: a row for each setting with the value of the host, or with the value that
/// waits for the auto save. A change goes into `staged`. The auto save of the Settings view writes the staged
/// changes into the user settings and gives the new layers to the host (`settings_save.rs`).
pub(crate) fn settings_page(
    ui: &mut egui::Ui,
    host: &mut PluginHost,
    plugin: &str,
    staged: &mut Vec<SettingChange>,
) {
    let (Ok(list), Ok(r)) = (host.setting_list(plugin), host.settings(plugin)) else {
        return;
    };
    let tree = settings_tree(&list, &with_staged(&r.values, plugin, staged));
    let salt = egui::Id::unique(("plugin-settings", plugin));
    for e in plugin_ui::show(ui, &tree, salt, 0) {
        if let EventKind::Change { value } = e.kind {
            let now = r.values.get(&e.id);
            let change = SettingChange {
                plugin: plugin.into(),
                key: e.id,
                value,
            };
            stage(staged, change, now);
        }
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/plugin_settings.rs"]
mod tests;
