//! The data of a model: an entry of the `models` block of a project file
//! (`.cgeocad`). The key of the entry is the path of the `.scad` file. The
//! `.scad` file holds the OpenSCAD code. The entry holds the rest: the text
//! about the model, the names and colors of its parts, its plugins, the
//! values of its units, its plugin settings and the parameter sets.
//!
//! ```yaml
//! models:
//!   lid-box.scad:
//!     title: Lid box
//!     description: A box with a lid.
//!     author: cgeosoft
//!     license: MIT
//!     url: https://example.com/lid-box
//!     parts:
//!       - id: box
//!         name: Box
//!       - id: lid
//!         name: Lid
//!     sets:
//!       Large:
//!         description: For A5 cards.
//!         values: { width: 80, shape: round, offset: [0, 5] }
//! ```
//!
//! - The keys are `ENTRY_KEYS`. The JSON Schema of the project file is
//!   `extras/website/public/schema/project-1.json` (`$defs/model`).
//! - `parts` names the values of the part parameter (`part` by default, or
//!   `part_parameter`) other than `all`. See `part_param.rs`. With
//!   `multicolor: true`, the parts are the colors of one object.
//! - `plugins` (plugin id: exact version), `units` (unit id: key: value)
//!   and `settings` (plugin id: key: value) are optional. `units` gives the
//!   values of the units of the model (`cgeocad_unit` in the core SCAD
//!   library). The `.scad` file keeps its defaults.
//! - `parse_entry` reads an entry. `put_sets`, `put_units`, `put_plugins`
//!   and `put_settings` change one key of an entry, and `to_entry` gives a
//!   full entry. `cgeocad_scene::write::save` then writes only the changed
//!   keys of the entry again.
//! - CgeoCAD 0.9 kept this data in a file `<model>.yml` next to the model.
//!   CgeoCAD does not read these files.

use crate::params::{Param, Value};
use serde_json::{Map, Value as Json};

/// The default name of the parameter that selects a part.
pub const PART_PARAMETER: &str = "part";

/// Metadata keys at the root, in the order that CgeoCAD writes them.
const META_KEYS: [&str; 6] = [
    "title",
    "description",
    "author",
    "version",
    "license",
    "url",
];

/// The keys of an entry of the `models` block of a project file, in the
/// order that CgeoCAD writes them. Keys that start with `x-` are for other
/// tools.
pub const ENTRY_KEYS: [&str; 13] = [
    "title",
    "description",
    "author",
    "version",
    "license",
    "url",
    "part_parameter",
    "multicolor",
    "parts",
    "plugins",
    "units",
    "settings",
    "sets",
];

/// Text about the model or about one set.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meta {
    pub title: Option<String>,
    pub description: Option<String>,
    /// `author`, `version`, `license` and `url` as (key, value), in that order.
    pub other: Vec<(String, String)>,
}

impl Meta {
    pub fn get(&self, key: &str) -> Option<&str> {
        match key {
            "title" => self.title.as_deref(),
            "description" => self.description.as_deref(),
            _ => self
                .other
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str()),
        }
    }
}

/// One value of the part parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct PartDef {
    /// The value of the part parameter.
    pub id: String,
    /// The name that CgeoCAD shows. `None`: the id.
    pub name: Option<String>,
    /// A `#RRGGBB` value or a color name: the color of the part in the 3D
    /// view, and the filament color of a multicolor print.
    pub color: Option<String>,
}

/// One parameter set.
#[derive(Debug, Clone, PartialEq)]
pub struct SetDef {
    pub name: String,
    pub description: Option<String>,
    /// Parameter name and value, in file order.
    pub values: Vec<(String, Json)>,
}

/// The values of one unit, or the settings of one plugin, in file order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeyValues {
    /// The unit id or the plugin id.
    pub id: String,
    /// Key and value. A value is a number, a bool or a text.
    pub values: Vec<(String, Json)>,
}

impl KeyValues {
    pub fn get(&self, key: &str) -> Option<&Json> {
        self.values.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Definition {
    pub meta: Meta,
    /// The parameter that selects a part. `None`: `part`.
    pub part_parameter: Option<String>,
    /// The parts are the colors of one object, not separate print parts.
    pub multicolor: bool,
    pub parts: Vec<PartDef>,
    pub sets: Vec<SetDef>,
    /// The plugins of the model: id and exact library version.
    pub plugins: Vec<(String, String)>,
    /// The values of the units, by unit id.
    pub units: Vec<KeyValues>,
    /// The plugin settings of this model, by plugin id.
    pub settings: Vec<KeyValues>,
    /// Problems that did not stop the read. CgeoCAD skips the bad entries.
    pub warnings: Vec<String>,
}

impl Definition {
    /// The values of the unit `id`.
    pub fn unit(&self, id: &str) -> Option<&KeyValues> {
        self.units.iter().find(|u| u.id == id)
    }

    /// Sets a value of a unit. `None` removes the key, and a unit without
    /// keys goes away.
    pub fn set_unit_value(&mut self, id: &str, key: &str, value: Option<Json>) {
        let at = match self.units.iter().position(|u| u.id == id) {
            Some(i) => i,
            None => {
                self.units.push(KeyValues {
                    id: id.to_string(),
                    values: Vec::new(),
                });
                self.units.len() - 1
            }
        };
        let u = &mut self.units[at];
        match (u.values.iter().position(|(k, _)| k == key), value) {
            (Some(i), Some(v)) => u.values[i].1 = v,
            (None, Some(v)) => u.values.push((key.to_string(), v)),
            (Some(i), None) => {
                u.values.remove(i);
            }
            (None, None) => {}
        }
        if self.units[at].values.is_empty() {
            self.units.remove(at);
        }
    }

    pub fn set(&self, name: &str) -> Option<&SetDef> {
        self.sets.iter().find(|s| s.name == name)
    }

    pub fn set_names(&self) -> Vec<String> {
        self.sets.iter().map(|s| s.name.clone()).collect()
    }

    /// The name of the parameter that selects a part.
    pub fn part_parameter(&self) -> &str {
        self.part_parameter.as_deref().unwrap_or(PART_PARAMETER)
    }

    /// Gives the parts of the definition to the part parameter in `params`:
    /// its list then shows the part names. Without parts in the definition,
    /// the part list of the `.scad` file stays (see `part_param::mark_legacy`).
    /// Returns the problems.
    pub fn apply_parts(&self, params: &mut [Param]) -> Vec<String> {
        if self.parts.is_empty() {
            return Vec::new();
        }
        let name = self.part_parameter();
        let Some(i) = params.iter().position(|p| p.name == name) else {
            return vec![format!(
                "the model has no parameter `{name}` that selects a part. \
                 The parts of the definition are not used"
            )];
        };
        if !matches!(params[i].default, Value::Str(_)) {
            return vec![format!(
                "the parameter `{name}` is not text. The parts of the definition are not used"
            )];
        }
        let mut warnings = Vec::new();
        let choices = self
            .parts
            .iter()
            .map(|d| {
                let color = d.color.as_deref().and_then(|c| {
                    let rgb = crate::multicolor::parse_color(c);
                    if rgb.is_none() {
                        warnings.push(format!("part `{}`: unknown color `{c}`", d.id));
                    }
                    rgb
                });
                crate::part_param::Choice {
                    value: d.id.clone(),
                    label: d.name.clone().unwrap_or_else(|| d.id.clone()),
                    color,
                }
            })
            .collect();
        crate::part_param::mark(
            params,
            i,
            crate::part_param::PartList {
                multicolor: self.multicolor,
                choices,
            },
        );
        warnings
    }
}

/// Parses one entry of the `models` block of a project file: the data of
/// one `.scad` file. The keys are `ENTRY_KEYS`. Bad values and unknown keys
/// give warnings, and CgeoCAD skips them.
pub fn parse_entry(root: &Map<String, Json>) -> Definition {
    let mut def = Definition::default();
    let w = &mut def.warnings;
    for (key, value) in root {
        match key.as_str() {
            "parts" | "sets" | "plugins" | "units" | "settings" => {}
            k if META_KEYS.contains(&k) => {}
            "part_parameter" => match value.as_str().map(str::trim) {
                Some(s) if !s.is_empty() => def.part_parameter = Some(s.to_string()),
                _ => w.push("`part_parameter` must be a parameter name".into()),
            },
            "multicolor" => match value.as_bool() {
                Some(b) => def.multicolor = b,
                None => w.push("`multicolor` must be true or false".into()),
            },
            k if k.starts_with("x-") => {}
            k => w.push(format!("unknown key `{k}`")),
        }
    }
    def.meta = meta(root, &META_KEYS, w);

    match root.get("parts") {
        None | Some(Json::Null) => {}
        Some(Json::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                let Some(p) = part(item, i, w) else { continue };
                if def.parts.iter().any(|d| d.id == p.id) {
                    w.push(format!("parts[{i}]: the id is used two times"));
                } else {
                    def.parts.push(p);
                }
            }
        }
        Some(_) => w.push("`parts` must be a list".into()),
    }
    match root.get("sets") {
        None | Some(Json::Null) => {}
        Some(Json::Object(sets)) => {
            for (name, set) in sets {
                match set {
                    Json::Object(set) => def.sets.push(set_def(name, set, w)),
                    Json::Null => def.sets.push(SetDef {
                        name: name.clone(),
                        description: None,
                        values: Vec::new(),
                    }),
                    _ => w.push(format!("set `{name}` must be a mapping")),
                }
            }
        }
        Some(_) => w.push("`sets` must be a mapping of set names".into()),
    }
    match root.get("plugins") {
        None | Some(Json::Null) => {}
        Some(Json::Object(list)) => {
            for (id, v) in list {
                match text(v) {
                    Some(version) => def.plugins.push((id.clone(), version)),
                    None => w.push(format!("plugin `{id}` must have a version")),
                }
            }
        }
        Some(_) => w.push("`plugins` must be a mapping of plugin ids".into()),
    }
    def.units = key_values(root.get("units"), "units", "unit", w);
    def.settings = key_values(root.get("settings"), "settings", "plugin", w);
    def
}

/// A block `id: { key: value }` of `units` or `settings`.
fn key_values(v: Option<&Json>, block: &str, what: &str, w: &mut Vec<String>) -> Vec<KeyValues> {
    let mut out = Vec::new();
    match v {
        None | Some(Json::Null) => {}
        Some(Json::Object(list)) => {
            for (id, item) in list {
                let mut kv = KeyValues {
                    id: id.clone(),
                    values: Vec::new(),
                };
                match item {
                    Json::Null => {}
                    Json::Object(values) => {
                        for (k, v) in values {
                            if matches!(v, Json::String(_) | Json::Number(_) | Json::Bool(_)) {
                                kv.values.push((k.clone(), v.clone()));
                            } else {
                                w.push(format!(
                                    "{what} `{id}`: `{k}` must be a number, a bool or a text"
                                ));
                            }
                        }
                    }
                    _ => {
                        w.push(format!("{what} `{id}` must be a mapping"));
                        continue;
                    }
                }
                out.push(kv);
            }
        }
        Some(_) => w.push(format!("`{block}` must be a mapping of {what} ids")),
    }
    out
}

/// Text of a scalar. Numbers and booleans become text. Empty text is `None`.
fn text(v: &Json) -> Option<String> {
    let t = match v {
        Json::String(s) => s.trim().to_string(),
        Json::Number(n) => n.to_string(),
        Json::Bool(b) => b.to_string(),
        _ => return None,
    };
    (!t.is_empty()).then_some(t)
}

fn meta(obj: &Map<String, Json>, keys: &[&str], w: &mut Vec<String>) -> Meta {
    let mut m = Meta::default();
    for key in keys {
        let Some(v) = obj.get(*key) else { continue };
        let Some(t) = text(v) else {
            if !v.is_null() && v.as_str().is_none_or(|s| !s.trim().is_empty()) {
                w.push(format!("`{key}` must be text"));
            }
            continue;
        };
        match *key {
            "title" => m.title = Some(t),
            "description" => m.description = Some(t),
            k => m.other.push((k.to_string(), t)),
        }
    }
    m
}

fn part(item: &Json, i: usize, w: &mut Vec<String>) -> Option<PartDef> {
    let empty = Map::new();
    let (id, obj) = match item {
        // The short form: only the id.
        Json::String(s) if !s.trim().is_empty() => (s.trim().to_string(), &empty),
        Json::Object(o) => {
            let Some(id) = o.get("id").and_then(text) else {
                w.push(format!("parts[{i}] must have an `id`"));
                return None;
            };
            (id, o)
        }
        _ => {
            w.push(format!("parts[{i}] must have an `id`"));
            return None;
        }
    };
    if id == crate::part_param::ALL {
        w.push(format!(
            "parts[{i}]: `all` is not a part. It shows all parts"
        ));
        return None;
    }
    for k in obj.keys() {
        if !["id", "name", "color"].contains(&k.as_str()) {
            w.push(format!("parts[{i}]: unknown key `{k}`"));
        }
    }
    Some(PartDef {
        id,
        name: obj.get("name").and_then(text),
        color: obj.get("color").and_then(text),
    })
}

fn set_def(name: &str, obj: &Map<String, Json>, w: &mut Vec<String>) -> SetDef {
    let mut values = Vec::new();
    match obj.get("values") {
        None | Some(Json::Null) => {}
        Some(Json::Object(v)) => {
            for (k, v) in v {
                if value_text(v).is_some() {
                    values.push((k.clone(), v.clone()));
                } else {
                    w.push(format!("set `{name}`: `{k}` is not a parameter value"));
                }
            }
        }
        Some(_) => w.push(format!("set `{name}`: `values` must be a mapping")),
    }
    for k in obj.keys() {
        if k != "values" && k != "description" {
            w.push(format!("set `{name}`: unknown key `{k}`"));
        }
    }
    SetDef {
        name: name.to_string(),
        description: obj.get("description").and_then(text),
        values,
    }
}

/// The value as the Customizer reads it: text bare, numbers and vectors as
/// source. `None` for a value that no parameter can take.
pub fn value_text(v: &Json) -> Option<String> {
    match v {
        Json::String(s) => Some(s.clone()),
        Json::Bool(b) => Some(b.to_string()),
        Json::Number(n) => Some(num_text(n)),
        Json::Array(items) => {
            let nums: Option<Vec<String>> =
                items.iter().map(|i| i.as_number().map(num_text)).collect();
            Some(format!("[{}]", nums?.join(", ")))
        }
        _ => None,
    }
}

fn num_text(n: &serde_json::Number) -> String {
    match n.as_f64() {
        Some(f) if n.is_f64() => crate::params::fmt_num(f),
        _ => n.to_string(),
    }
}

/// A set value of a parameter value: numbers, booleans and vectors keep
/// their type.
pub fn json_of(v: &Value) -> Json {
    let num = |n: f64| -> Json {
        let n = crate::params::clean(n);
        if n.fract() == 0.0 && n.abs() < 1e15 {
            Json::from(n as i64)
        } else {
            Json::from(n)
        }
    };
    match v {
        Value::Num(n) => num(*n),
        Value::Bool(b) => Json::Bool(*b),
        Value::Str(s) => Json::String(s.clone()),
        Value::Vec(v) => Json::Array(v.iter().map(|n| num(*n)).collect()),
    }
}

// ---- Entry ----------------------------------------------------------------
//
// The writers of an entry of the `models` block of a project file. Each
// writer changes one key of the entry and keeps the other keys and their
// order. `cgeocad_scene::write::save` then writes only the changed keys
// again, so the comments of the other keys stay.

/// The `parts` key. `None` for no parts.
fn parts_json(parts: &[PartDef]) -> Option<Json> {
    (!parts.is_empty()).then(|| {
        Json::Array(
            parts
                .iter()
                .map(|p| {
                    let mut m = Map::new();
                    m.insert("id".into(), Json::String(p.id.clone()));
                    if let Some(n) = &p.name {
                        m.insert("name".into(), Json::String(n.clone()));
                    }
                    if let Some(c) = &p.color {
                        m.insert("color".into(), Json::String(c.clone()));
                    }
                    Json::Object(m)
                })
                .collect(),
        )
    })
}

/// The `sets` key. `None` for no sets.
fn sets_json(sets: &[SetDef]) -> Option<Json> {
    (!sets.is_empty()).then(|| {
        let mut out = Map::new();
        for s in sets {
            let mut m = Map::new();
            if let Some(d) = &s.description {
                m.insert("description".into(), Json::String(d.clone()));
            }
            if !s.values.is_empty() {
                m.insert("values".into(), Json::Object(s.values.iter().cloned().collect()));
            }
            out.insert(s.name.clone(), Json::Object(m));
        }
        Json::Object(out)
    })
}

/// The `units` or `settings` key. `None` for no entries.
fn key_values_json(list: &[KeyValues]) -> Option<Json> {
    (!list.is_empty()).then(|| {
        Json::Object(
            list.iter()
                .map(|u| (u.id.clone(), Json::Object(u.values.iter().cloned().collect())))
                .collect(),
        )
    })
}

/// The `plugins` key. `None` for no plugins.
fn plugins_json(list: &[(String, String)]) -> Option<Json> {
    (!list.is_empty()).then(|| {
        Json::Object(
            list.iter()
                .map(|(id, v)| (id.clone(), Json::String(v.clone())))
                .collect(),
        )
    })
}

/// Sets the key `key` of `entry` to `value`. `None` removes the key. A key
/// that the entry has keeps its place. A new key goes before the first key
/// that comes after it in `ENTRY_KEYS`.
fn put(entry: &mut Map<String, Json>, key: &str, value: Option<Json>) {
    let Some(value) = value else {
        entry.shift_remove(key);
        return;
    };
    if let Some(slot) = entry.get_mut(key) {
        *slot = value;
        return;
    }
    let rank = |k: &str| ENTRY_KEYS.iter().position(|e| *e == k);
    let at = rank(key);
    let mut value = Some(value);
    let mut out = Map::new();
    for (k, v) in std::mem::take(entry) {
        if let (Some(a), Some(r)) = (at, rank(&k))
            && r > a
            && let Some(new) = value.take()
        {
            out.insert(key.to_string(), new);
        }
        out.insert(k, v);
    }
    if let Some(new) = value {
        out.insert(key.to_string(), new);
    }
    *entry = out;
}

/// Writes the sets of `def` into `entry`. The other keys stay.
pub fn put_sets(entry: &mut Map<String, Json>, def: &Definition) {
    put(entry, "sets", sets_json(&def.sets));
}

/// Writes the unit values of `def` into `entry`. The other keys stay.
pub fn put_units(entry: &mut Map<String, Json>, def: &Definition) {
    put(entry, "units", key_values_json(&def.units));
}

/// Writes the plugins of `def` into `entry`. The other keys stay.
pub fn put_plugins(entry: &mut Map<String, Json>, def: &Definition) {
    put(entry, "plugins", plugins_json(&def.plugins));
}

/// Writes the plugin settings of `def` into `entry`. The other keys stay.
pub fn put_settings(entry: &mut Map<String, Json>, def: &Definition) {
    put(entry, "settings", key_values_json(&def.settings));
}

/// The full entry of `def`, with the keys in the order of `ENTRY_KEYS`.
pub fn to_entry(def: &Definition) -> Map<String, Json> {
    let mut out = Map::new();
    for k in META_KEYS {
        if let Some(v) = def.meta.get(k) {
            out.insert(k.into(), Json::String(v.to_string()));
        }
    }
    if let Some(p) = &def.part_parameter {
        out.insert("part_parameter".into(), Json::String(p.clone()));
    }
    if def.multicolor {
        out.insert("multicolor".into(), Json::Bool(true));
    }
    for (k, v) in [
        ("parts", parts_json(&def.parts)),
        ("plugins", plugins_json(&def.plugins)),
        ("units", key_values_json(&def.units)),
        ("settings", key_values_json(&def.settings)),
        ("sets", sets_json(&def.sets)),
    ] {
        if let Some(v) = v {
            out.insert(k.into(), v);
        }
    }
    out
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/libs/params/src/definition.rs"]
mod tests;
