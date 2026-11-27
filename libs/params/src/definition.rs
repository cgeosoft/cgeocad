//! The model definition: `<model>.yml` next to `<model>.scad`. The `.scad`
//! file holds the OpenSCAD code. The definition holds the rest: the text
//! about the model, the names and colors of its parts, and the parameter
//! sets.
//!
//! ```yaml
//! # yaml-language-server: $schema=https://cad.cgeosoft.com/schema/model-1.json
//! cgeocad: 1
//! title: Lid box
//! description: A box with a lid.
//! author: cgeosoft
//! license: MIT
//! url: https://example.com/lid-box
//! parts:
//!   - id: box
//!     name: Box
//!   - id: lid
//!     name: Lid
//! sets:
//!   Large:
//!     description: For A5 cards.
//!     values:
//!       width: 80
//!       shape: round
//!       offset: [0, 5]
//! ```
//!
//! - `cgeocad` is the version of the format. CgeoCAD reads versions up to
//!   `VERSION`. The JSON Schema is `extras/website/public/schema/model-1.json`,
//!   published at `SCHEMA_URL`. Files of CoCAD 0.8 have the key `cocad`
//!   (`OLD_KEY`, old name). CgeoCAD reads it, and a save writes `cgeocad` in
//!   its place. The schema allows both keys.
//! - `parts` names the values of the part parameter (`part` by default, or
//!   `part_parameter`) other than `all`. See `part_param.rs`. With
//!   `multicolor: true`, the parts are the colors of one object.
//! - A model without a `.yml` file can have a `.json` file in the format of
//!   the OpenSCAD Customizer. CgeoCAD reads its text and its sets. The first
//!   save of a set writes the `.yml` file. The `.json` file stays.
//! - A save of a set writes only the `sets` block again. The other blocks
//!   and their comments stay as they are. A change of a unit value writes
//!   only the `units` block again in the same way.
//! - `plugins` (plugin id: exact version), `units` (unit id: key: value)
//!   and `settings` (plugin id: key: value) are optional. `units` gives the
//!   values of the units of the model (`cgeocad_unit` in the core SCAD
//!   library). The `.scad` file keeps its defaults.
//! - The same data can be an entry of the `models` block of a project file,
//!   without the key `cgeocad`. `parse_entry` reads an entry. `put_sets`,
//!   `put_units`, `put_plugins` and `put_settings` change one key of an
//!   entry, and `to_entry` gives a full entry.

use crate::params::{Param, Value};
use anyhow::{Result, bail};
use serde_json::{Map, Value as Json};
use std::path::{Path, PathBuf};

/// The format version that this CgeoCAD writes and the newest that it reads.
pub const VERSION: u64 = 1;
/// The published JSON Schema of version 1.
pub const SCHEMA_URL: &str = "https://cad.cgeosoft.com/schema/model-1.json";
/// The key of the version.
pub const KEY: &str = "cgeocad";
/// The key of the version in files of CoCAD 0.8 (old name). CgeoCAD reads it
/// for ever and writes `KEY` in its place.
pub const OLD_KEY: &str = "cocad";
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
    /// The `.json` file in the OpenSCAD format that the definition comes
    /// from, when the model has no `.yml` file.
    pub legacy: Option<PathBuf>,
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

/// The definition file of `scad`: `<model>.yml` next to it.
pub fn path_for(scad: &Path) -> PathBuf {
    scad.with_extension("yml")
}

/// True for a `.yml` or `.yaml` file.
pub fn is_yaml(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("yml") || e.eq_ignore_ascii_case("yaml"))
}

/// Parses a definition. `json` parses the text as JSON, else as YAML. A
/// file in the OpenSCAD Customizer format (`parameterSets`) is converted.
pub fn parse(text: &str, json: bool) -> Result<Definition> {
    let root: Json = if json {
        serde_json::from_str(text)?
    } else if text.trim().is_empty() {
        Json::Object(Map::new())
    } else {
        serde_yaml_ng::from_str(text)?
    };
    let root = match root {
        Json::Object(root) => root,
        // Only comments.
        Json::Null => Map::new(),
        _ => bail!("the file is not a mapping of keys and values"),
    };
    if !root.contains_key(KEY)
        && !root.contains_key(OLD_KEY)
        && (root.contains_key("parameterSets") || root.contains_key("fileFormatVersion"))
    {
        let mut def = from_openscad(&root);
        def.legacy = Some(PathBuf::new());
        return Ok(def);
    }
    from_root(&root)
}

fn from_root(root: &Map<String, Json>) -> Result<Definition> {
    let mut def = Definition::default();
    let w = &mut def.warnings;
    // The old key of 0.8 (old name). With both keys, the new one wins.
    if root.contains_key(KEY) && root.contains_key(OLD_KEY) {
        w.push(format!(
            "the file has `{KEY}` and the old `{OLD_KEY}`. CgeoCAD reads `{KEY}`"
        ));
    }
    match root.get(KEY).or_else(|| root.get(OLD_KEY)) {
        None => w.push(format!(
            "no `cgeocad` version. CgeoCAD reads it as version {VERSION}"
        )),
        Some(v) => match v.as_u64() {
            Some(n) if n > VERSION => bail!(
                "the definition has version {n}. This CgeoCAD reads version {VERSION}. \
                 Update CgeoCAD"
            ),
            Some(n) if n >= 1 => {}
            _ => bail!("`cgeocad` must be a version number, for example {VERSION}"),
        },
    }
    read_keys(root, &[KEY, OLD_KEY], &mut def);
    Ok(def)
}

/// Parses one entry of the `models` block of a project file: the data of
/// one `.scad` file. The keys are `ENTRY_KEYS`. Bad values and unknown keys
/// give warnings, and CgeoCAD skips them.
pub fn parse_entry(entry: &Map<String, Json>) -> Definition {
    let mut def = Definition::default();
    read_keys(entry, &[], &mut def);
    def
}

/// Reads the keys of a definition or of an entry into `def`. The keys in
/// `skip` are read by the caller.
fn read_keys(root: &Map<String, Json>, skip: &[&str], def: &mut Definition) {
    let w = &mut def.warnings;
    for (key, value) in root {
        match key.as_str() {
            k if skip.contains(&k) => {}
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

/// A value of a `.json` file in the OpenSCAD format. The Customizer writes
/// all values as text. Text that is a decimal number, a boolean or a vector
/// of numbers gets its type. Other text stays text.
fn typed(v: &Json) -> Json {
    let Json::String(s) = v else {
        return v.clone();
    };
    let t = s.trim();
    let decimal = |t: &str| {
        let digits = t.strip_prefix('-').unwrap_or(t);
        !digits.is_empty()
            && !digits.starts_with('.')
            && !digits.ends_with('.')
            && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
            && digits.matches('.').count() <= 1
    };
    let parsed: Option<Json> = match t {
        "true" => Some(Json::Bool(true)),
        "false" => Some(Json::Bool(false)),
        _ if t.starts_with('[') && t.ends_with(']') => {
            let items: Vec<&str> = t[1..t.len() - 1].split(',').map(str::trim).collect();
            items.iter().all(|i| decimal(i)).then(|| {
                Json::Array(
                    (items.iter())
                        .map(|i| json_of(&Value::Num(i.parse().unwrap_or(0.0))))
                        .collect(),
                )
            })
        }
        _ if decimal(t) => t.parse::<f64>().ok().map(|n| json_of(&Value::Num(n))),
        _ => None,
    };
    parsed.unwrap_or_else(|| v.clone())
}

/// The sets in the format of the OpenSCAD Customizer, for `openscad -p`.
/// The Customizer reads all values as text.
pub fn openscad_json(def: &Definition) -> Json {
    let sets: Map<String, Json> = (def.sets.iter())
        .map(|s| {
            let values: Map<String, Json> = (s.values.iter())
                .filter_map(|(k, v)| Some((k.clone(), Json::String(value_text(v)?))))
                .collect();
            (s.name.clone(), Json::Object(values))
        })
        .collect();
    serde_json::json!({ "fileFormatVersion": "1", "parameterSets": sets })
}

/// Converts a `.json` file of the OpenSCAD Customizer. String fields at the
/// root are the metadata. In a set, keys that start with `$` are metadata.
fn from_openscad(root: &Map<String, Json>) -> Definition {
    let mut def = Definition::default();
    let w = &mut def.warnings;
    def.meta = meta(root, &META_KEYS, w);
    for k in root.keys() {
        if !META_KEYS.contains(&k.as_str())
            && !matches!(k.as_str(), "fileFormatVersion" | "parameterSets")
        {
            w.push(format!("unknown key `{k}` is not used"));
        }
    }
    if let Some(sets) = root.get("parameterSets").and_then(Json::as_object) {
        for (name, set) in sets {
            let Some(set) = set.as_object() else { continue };
            def.sets.push(SetDef {
                name: name.clone(),
                description: set.get("$description").and_then(text),
                values: set
                    .iter()
                    .filter(|(k, _)| !k.starts_with('$'))
                    .map(|(k, v)| (k.clone(), typed(v)))
                    .collect(),
            });
        }
    }
    def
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

// ---- Write ----------------------------------------------------------------

/// The YAML value of `key: <out>` reads back as `want`.
fn reads_as(out: &str, want: &Json) -> bool {
    let doc = format!("k: {out}\n");
    serde_yaml_ng::from_str::<Json>(&doc)
        .ok()
        .and_then(|v| v.get("k").cloned())
        .is_some_and(|v| v == *want)
}

/// Text as a YAML scalar on one line: plain when it reads back the same,
/// else in double quotes.
fn scalar(s: &str) -> String {
    let want = Json::String(s.to_string());
    if !s.is_empty() && !s.contains(['\n', '\r', '\t']) && reads_as(s, &want) {
        return s.to_string();
    }
    Json::String(s.to_string()).to_string()
}

/// A mapping key.
fn key(k: &str) -> String {
    let plain = !k.is_empty()
        && !k.contains(['\n', '\r', '\t'])
        && serde_yaml_ng::from_str::<Json>(&format!("{k}: 0\n"))
            .ok()
            .and_then(|v| v.as_object().map(|o| o.len() == 1 && o.contains_key(k)))
            .unwrap_or(false);
    if plain {
        k.to_string()
    } else {
        Json::String(k.to_string()).to_string()
    }
}

/// Long text as a folded block (`>-`), with lines of at most `width`
/// characters. Other text as a scalar.
fn text_value(s: &str, indent: usize, width: usize) -> String {
    let one = scalar(s);
    if indent + one.len() <= width || s.contains("  ") || s != s.trim() || s.contains('\n') {
        return one;
    }
    let pad = " ".repeat(indent + 2);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in s.split(' ') {
        if !line.is_empty() && pad.len() + line.len() + 1 + word.len() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    lines.push(line);
    let block = format!(
        ">-\n{}",
        lines
            .iter()
            .map(|l| format!("{pad}{l}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    if reads_as(&block, &Json::String(s.to_string())) {
        block
    } else {
        one
    }
}

/// A set value: numbers, booleans and vectors as they are, text as a scalar.
fn value_yaml(v: &Json) -> String {
    match v {
        Json::String(s) => scalar(s),
        Json::Number(n) => num_text(n),
        Json::Bool(b) => b.to_string(),
        Json::Array(items) => format!(
            "[{}]",
            items.iter().map(value_yaml).collect::<Vec<_>>().join(", ")
        ),
        other => other.to_string(),
    }
}

const WIDTH: usize = 78;

/// The `sets` block, with a line break at the end. Empty for no sets.
fn sets_yaml(sets: &[SetDef]) -> String {
    if sets.is_empty() {
        return String::new();
    }
    let mut out = String::from("sets:\n");
    for s in sets {
        out += &format!("  {}:", key(&s.name));
        if s.description.is_none() && s.values.is_empty() {
            out += " {}\n";
            continue;
        }
        out += "\n";
        if let Some(d) = &s.description {
            out += &format!("    description: {}\n", text_value(d, 4, WIDTH));
        }
        if !s.values.is_empty() {
            out += "    values:\n";
            for (k, v) in &s.values {
                out += &format!("      {}: {}\n", key(k), value_yaml(v));
            }
        }
    }
    out
}

/// A block of `units` or `settings`, with a line break at the end. Empty
/// for no entries.
fn key_values_yaml(name: &str, list: &[KeyValues]) -> String {
    if list.is_empty() {
        return String::new();
    }
    let mut out = format!("{name}:\n");
    for u in list {
        out += &format!("  {}:", key(&u.id));
        if u.values.is_empty() {
            out += " {}\n";
            continue;
        }
        out += "\n";
        for (k, v) in &u.values {
            out += &format!("    {}: {}\n", key(k), value_yaml(v));
        }
    }
    out
}

/// The `plugins` block, with a line break at the end. Empty for no plugins.
fn plugins_yaml(list: &[(String, String)]) -> String {
    if list.is_empty() {
        return String::new();
    }
    let mut out = String::from("plugins:\n");
    for (id, v) in list {
        out += &format!("  {}: {}\n", key(id), scalar(v));
    }
    out
}

/// The full file.
pub fn to_yaml(def: &Definition) -> String {
    let mut out = format!("# yaml-language-server: $schema={SCHEMA_URL}\ncgeocad: {VERSION}\n");
    for k in META_KEYS {
        if let Some(v) = def.meta.get(k) {
            out += &format!("{k}: {}\n", text_value(v, 0, WIDTH));
        }
    }
    if let Some(p) = &def.part_parameter {
        out += &format!("part_parameter: {}\n", scalar(p));
    }
    if def.multicolor {
        out += "multicolor: true\n";
    }
    if !def.parts.is_empty() {
        out += "\nparts:\n";
        for p in &def.parts {
            out += &format!("  - id: {}\n", scalar(&p.id));
            if let Some(n) = &p.name {
                out += &format!("    name: {}\n", scalar(n));
            }
            if let Some(c) = &p.color {
                out += &format!("    color: {}\n", scalar(c));
            }
        }
    }
    for block in [
        plugins_yaml(&def.plugins),
        key_values_yaml("units", &def.units),
        key_values_yaml("settings", &def.settings),
        sets_yaml(&def.sets),
    ] {
        if !block.is_empty() {
            out += "\n";
            out += &block;
        }
    }
    out
}

/// A line at the start of the line, that is not blank and not a comment:
/// a top-level key or a document marker.
fn top_level(line: &str) -> bool {
    line.starts_with(|c: char| !c.is_whitespace() && c != '#')
}

/// `text` with the block of the root key `name` replaced by `block`. Blank
/// lines and comments at the start of the line after the block stay: they
/// belong to the next key. `None` when the file has no `<name>:` line at the
/// start of a line.
fn splice(text: &str, name: &str, block: &str) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let start = lines.iter().position(|l| {
        l.strip_prefix(name)
            .map(str::trim_start)
            .is_some_and(|r| r.starts_with(':'))
    })?;
    let mut end = (start + 1..lines.len())
        .find(|&i| top_level(lines[i]))
        .unwrap_or(lines.len());
    while end > start + 1 {
        let l = lines[end - 1];
        if l.trim().is_empty() || l.starts_with('#') {
            end -= 1;
        } else {
            break;
        }
    }
    let mut out: String = lines[..start].concat();
    out += block;
    out += &lines[end..].concat();
    Some(out)
}

/// The text of the definition file with the sets of `def`. `old` is the
/// text of the file, `None` when there is no file. An old `.yml` text keeps
/// all its other lines. A new file gets all of `def`.
pub fn sets_text(old: Option<&str>, def: &Definition) -> Result<String> {
    block_text(old, def, "sets", &sets_yaml(&def.sets), |a, b| {
        a.sets == b.sets
    })
}

/// The text of the definition file with the unit values of `def`, as
/// `sets_text` does it for the sets. All other lines stay.
pub fn units_text(old: Option<&str>, def: &Definition) -> Result<String> {
    block_text(
        old,
        def,
        "units",
        &key_values_yaml("units", &def.units),
        |a, b| a.units == b.units,
    )
}

/// The text of the definition file with the plugins of `def`, as
/// `sets_text` does it for the sets. All other lines stay.
pub fn plugins_text(old: Option<&str>, def: &Definition) -> Result<String> {
    block_text(old, def, "plugins", &plugins_yaml(&def.plugins), |a, b| {
        a.plugins == b.plugins
    })
}

/// The text of the definition file with the plugin settings of `def`, as
/// `sets_text` does it for the sets. All other lines stay.
pub fn settings_text(old: Option<&str>, def: &Definition) -> Result<String> {
    block_text(
        old,
        def,
        "settings",
        &key_values_yaml("settings", &def.settings),
        |a, b| a.settings == b.settings,
    )
}

/// The text of the file with the root block `name` replaced by `block`.
/// `same` tells when two definitions have the same block.
fn block_text(
    old: Option<&str>,
    def: &Definition,
    name: &str,
    block: &str,
    same: fn(&Definition, &Definition) -> bool,
) -> Result<String> {
    Ok(match old {
        Some(old) => {
            let old = &new_key(old);
            let spliced = splice(old, name, block).or_else(|| {
                if block.is_empty() {
                    return Some(old.to_string());
                }
                let mut t = old.to_string();
                if !t.is_empty() && !t.ends_with('\n') {
                    t.push('\n');
                }
                if !t.trim().is_empty() {
                    t.push('\n');
                }
                t += block;
                Some(t)
            });
            // The result must read back with the same blocks and the new
            // sets. If not (for example a file in the JSON style), all of
            // the file is written again.
            let mut full = parse(old, false)?;
            match name {
                "units" => full.units = def.units.clone(),
                "plugins" => full.plugins = def.plugins.clone(),
                "settings" => full.settings = def.settings.clone(),
                _ => full.sets = def.sets.clone(),
            }
            match spliced {
                Some(t)
                    if parse(&t, false).is_ok_and(|d| same(&d, def) && same_blocks(&d, &full)) =>
                {
                    t
                }
                _ => to_yaml(&full),
            }
        }
        None => to_yaml(def),
    })
}

/// True for a line `<key>: ...` at the start of the line.
fn is_key_line(line: &str, key: &str) -> bool {
    (line.strip_prefix(key))
        .map(str::trim_start)
        .is_some_and(|r| r.starts_with(':'))
}

/// The text with the version line of the old key `cocad` (old name) as a
/// line of `KEY`. All other lines stay as they are. With both keys, the old
/// line goes.
fn new_key(text: &str) -> String {
    let has_new = text.lines().any(|l| is_key_line(l, KEY));
    (text.split_inclusive('\n'))
        .filter_map(|l| {
            if !is_key_line(l, OLD_KEY) {
                Some(l.to_string())
            } else if has_new {
                None
            } else {
                Some(format!("{KEY}{}", &l[OLD_KEY.len()..]))
            }
        })
        .collect()
}

/// True when all blocks but the warnings and the source are equal.
fn same_blocks(a: &Definition, b: &Definition) -> bool {
    a.meta == b.meta
        && a.part_parameter == b.part_parameter
        && a.multicolor == b.multicolor
        && a.parts == b.parts
        && a.sets == b.sets
        && a.plugins == b.plugins
        && a.units == b.units
        && a.settings == b.settings
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/libs/params/src/definition.rs"]
mod tests;
