//! Plugin settings.
//!
//! The order is: project object, project, model data, user settings, default of the plugin. The first layer
//! with a good value wins. A value of a wrong type or out of the limits is not used and gives a note. Keys that
//! `describe` does not list pass through in the same order, without a check.

use cgeocad_plugin_api::Setting;
use serde_json::{Map, Number, Value};

/// The values of one plugin in each layer. Each map has the keys of the settings of the plugin.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layers {
    /// The `settings` of the project object.
    pub object: Map<String, Value>,
    /// The `settings` of the project.
    pub project: Map<String, Value>,
    /// The `settings` of the data of the model.
    pub model: Map<String, Value>,
    /// The settings page of the user.
    pub user: Map<String, Value>,
}

impl Layers {
    /// The layers in order, with their names for the notes.
    pub fn ordered(&self) -> [(&'static str, &Map<String, Value>); 4] {
        [
            ("the project object", &self.object),
            ("the project", &self.project),
            ("the model data", &self.model),
            ("the user settings", &self.user),
        ]
    }
}

/// The type of a setting, from the text of `cgeocad_unit`.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingType {
    /// `min:step:max`.
    Range {
        /// The smallest value.
        min: f64,
        /// The step.
        step: f64,
        /// The largest value.
        max: f64,
    },
    /// `a,b,c`.
    Choice(Vec<String>),
    /// `bool`.
    Bool,
    /// `text`.
    Text,
    /// A type that the host does not know: each value passes.
    Other,
}

impl SettingType {
    /// Reads a type text.
    pub fn parse(kind: &str) -> SettingType {
        match cgeocad_model_tree::FieldType::parse(kind) {
            cgeocad_model_tree::FieldType::Range { min, step, max } => {
                SettingType::Range { min, step, max }
            }
            cgeocad_model_tree::FieldType::Choice(c) => SettingType::Choice(c),
            cgeocad_model_tree::FieldType::Bool => SettingType::Bool,
            cgeocad_model_tree::FieldType::Text => SettingType::Text,
            cgeocad_model_tree::FieldType::Other(_) => SettingType::Other,
        }
    }

    /// The value when it has this type and is in the limits, else a text that tells why not. A number in a
    /// text (`"1.5"`) becomes a number.
    pub fn check(&self, v: &Value) -> Result<Value, String> {
        match self {
            SettingType::Range { min, max, .. } => {
                let x = match v {
                    Value::Number(n) => n.as_f64(),
                    Value::String(s) => s.trim().parse::<f64>().ok(),
                    _ => None,
                }
                .filter(|x| x.is_finite())
                .ok_or_else(|| "is not a number".to_string())?;
                if x < *min - 1e-9 || x > *max + 1e-9 {
                    return Err(format!("is out of the limits {min} to {max}"));
                }
                Number::from_f64(x)
                    .map(Value::Number)
                    .ok_or_else(|| "is not a number".into())
            }
            SettingType::Choice(c) => match v.as_str() {
                Some(s) if c.iter().any(|o| o == s) => Ok(v.clone()),
                _ => Err(format!("is not one of {}", c.join(", "))),
            },
            SettingType::Bool => match v {
                Value::Bool(_) => Ok(v.clone()),
                _ => Err("is not true or false".into()),
            },
            SettingType::Text => match v {
                Value::String(_) => Ok(v.clone()),
                _ => Err("is not a text".into()),
            },
            SettingType::Other => Ok(v.clone()),
        }
    }
}

/// The settings of a plugin after the layers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resolved {
    /// The values, in the order of `describe`, then the other keys.
    pub values: Map<String, Value>,
    /// One note for each value that is not used.
    pub notes: Vec<String>,
}

/// The settings of a plugin: for each setting of `describe`, the first good value of the layers, else the
/// default. `name` is the name of the plugin for the notes.
pub fn resolve(name: &str, settings: &[Setting], layers: &Layers) -> Resolved {
    let mut out = Resolved::default();
    for s in settings {
        let t = SettingType::parse(&s.kind);
        let mut value = None;
        for (layer, map) in layers.ordered() {
            let Some(v) = map.get(&s.key) else { continue };
            match t.check(v) {
                Ok(v) => {
                    value = Some(v);
                    break;
                }
                Err(why) => out.notes.push(format!(
                    "{name}: the value {v} of {} in {layer} {why}. CgeoCAD does not use it.",
                    s.key
                )),
            }
        }
        out.values
            .insert(s.key.clone(), value.unwrap_or_else(|| s.default.clone()));
    }
    for (_, map) in layers.ordered().iter().rev() {
        for (k, v) in map.iter() {
            if !settings.iter().any(|s| s.key == *k) {
                out.values.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

/// For each setting of `describe`: its key, and true when its value does not come from the project. No
/// layer of the project (the project object, the project, the model data) has a good value for it, so the
/// value is the value of the settings page of the user, or the default.
pub fn shared(settings: &[Setting], layers: &Layers) -> Vec<(String, bool)> {
    let own = [&layers.object, &layers.project, &layers.model];
    settings
        .iter()
        .map(|s| {
            let t = SettingType::parse(&s.kind);
            let in_project = (own.iter()).any(|m| m.get(&s.key).is_some_and(|v| t.check(v).is_ok()));
            (s.key.clone(), !in_project)
        })
        .collect()
}

/// The settings of a plugin as entries of `$cgeocad_settings`: `[plugin, key, value]`. Only the settings of
/// `describe` with a number, bool or text value.
pub fn scad_entries(
    plugin: &str,
    settings: &[Setting],
    values: &Map<String, Value>,
) -> Vec<(String, String, cgeocad_model_tree::Value)> {
    settings
        .iter()
        .filter_map(|s| {
            let v = match values.get(&s.key)? {
                Value::Number(n) => cgeocad_model_tree::Value::Number(n.as_f64()?),
                Value::Bool(b) => cgeocad_model_tree::Value::Bool(*b),
                Value::String(t) => cgeocad_model_tree::Value::Text(t.clone()),
                _ => return None,
            };
            Some((plugin.to_string(), s.key.clone(), v))
        })
        .collect()
}

/// The `-D` argument `$cgeocad_settings=[...]` of entries.
pub fn scad_define(entries: &[(String, String, cgeocad_model_tree::Value)]) -> String {
    let list: Vec<(&str, &str, cgeocad_model_tree::Value)> = entries
        .iter()
        .map(|(p, k, v)| (p.as_str(), k.as_str(), v.clone()))
        .collect();
    cgeocad_model_tree::settings_define(&list)
}

/// The settings of `describe` and the settings of the manifest that `describe` does not have.
pub fn all_settings(describe: &[Setting], manifest: &[Setting]) -> Vec<Setting> {
    let mut out = describe.to_vec();
    for s in manifest {
        if !out.iter().any(|d| d.key == s.key) {
            out.push(s.clone());
        }
    }
    out
}

/// The changes between the settings that a panel had and the settings in its answer state: the keys with a
/// new value. The app writes them into the `settings` of the data of the model.
pub fn changes(before: &Map<String, Value>, after: &Value) -> Vec<(String, Value)> {
    let Some(after) = after.as_object() else {
        return Vec::new();
    };
    after
        .iter()
        .filter(|(k, v)| before.get(*k) != Some(*v) && !same_number(before.get(*k), v))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn same_number(a: Option<&Value>, b: &Value) -> bool {
    match (a.and_then(Value::as_f64), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-12,
        _ => false,
    }
}
