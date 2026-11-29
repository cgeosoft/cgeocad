//! The settings page of a plugin: the settings of `describe` and the manifest as a widget tree.

use super::plugin_ui;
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

/// The settings page of a plugin: a row for each setting with the value of the host. Gives the changes; the
/// app writes them into the user settings and gives the new layers to the host.
pub(crate) fn settings_page(
    ui: &mut egui::Ui,
    host: &mut PluginHost,
    plugin: &str,
) -> Vec<SettingChange> {
    let (Ok(list), Ok(r)) = (host.setting_list(plugin), host.settings(plugin)) else {
        return Vec::new();
    };
    let tree = settings_tree(&list, &r.values);
    let salt = egui::Id::unique(("plugin-settings", plugin));
    plugin_ui::show(ui, &tree, salt, 0)
        .into_iter()
        .filter_map(|e| match e.kind {
            EventKind::Change { value } => Some(SettingChange {
                plugin: plugin.into(),
                key: e.id,
                value,
            }),
            _ => None,
        })
        .collect()
}
