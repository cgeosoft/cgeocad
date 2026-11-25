//! Which plugins a model uses, and which of them it includes.
//!
//! A model uses a plugin when its source has `use <cgeocad/NAME.scad>` or `include <cgeocad/NAME.scad>`. It
//! includes a plugin when its `.yml` lists it under `plugins:` with a version. Opening a file never includes
//! a plugin by itself: these functions only tell the state. The app shows the notice, and on a click it writes
//! the version into the `.yml` with [`include_plugin`].

use crate::registry::Registry;
use std::collections::BTreeMap;

/// The plugins of a model `.yml`: id and exact version.
pub type Included = BTreeMap<String, String>;

/// The names `NAME` of `use <cgeocad/NAME.scad>` and `include <cgeocad/NAME.scad>` in an OpenSCAD source, in the
/// order of the text, each one time. `core` is not in the list: it is not a plugin. Comments do not count.
pub fn used_libraries(source: &str) -> Vec<String> {
    let text = strip_comments(source);
    let mut out: Vec<String> = Vec::new();
    for word in ["use", "include"] {
        let mut rest = text.as_str();
        while let Some(i) = rest.find(word) {
            let before = rest[..i].chars().next_back();
            let after = &rest[i + word.len()..];
            rest = after;
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let a = after.trim_start();
            let Some(a) = a.strip_prefix('<') else {
                continue;
            };
            let Some(end) = a.find('>') else { continue };
            let path = a[..end].trim().replace('\\', "/");
            let Some(name) = path
                .strip_prefix("cgeocad/")
                .and_then(|p| p.strip_suffix(".scad"))
            else {
                continue;
            };
            if name != "core" && !name.is_empty() && !name.contains('/') {
                out.push(name.to_string());
            }
        }
    }
    // The order of the text.
    let pos = |n: &String| {
        text.find(&format!("cgeocad/{n}.scad"))
            .unwrap_or(usize::MAX)
    };
    out.sort_by_key(pos);
    out.dedup();
    out
}

/// The text without `//` and `/* */` comments and without the text in strings: a string becomes `""`.
fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if in_str {
            if c == '\\' {
                i += 2;
                continue;
            }
            if c == '"' {
                in_str = false;
                out.push(c);
            }
            i += 1;
        } else if c == '"' {
            in_str = true;
            out.push(c);
            i += 1;
        } else if c == '/' && next == Some('/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i < b.len() && !(b[i] == '*' && b.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
            out.push(' ');
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// The `plugins:` map of a model `.yml` text: id and version. A missing key, or a text that does not read,
/// gives an empty map. A version can be a number in YAML (`0.1`): it becomes text.
pub fn included_in_yml(yml: &str) -> Included {
    let Ok(v) = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(yml) else {
        return Included::new();
    };
    let Some(map) = v.get("plugins").and_then(|p| p.as_mapping()) else {
        return Included::new();
    };
    let mut out = Included::new();
    for (k, v) in map {
        let Some(id) = k.as_str() else { continue };
        let version = match v {
            serde_yaml_ng::Value::String(s) => s.clone(),
            serde_yaml_ng::Value::Number(n) => n.to_string(),
            _ => continue,
        };
        out.insert(id.to_string(), version);
    }
    out
}

/// The state of one plugin for one model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IncludeState {
    /// The `.yml` lists the plugin and the host has this version.
    Included {
        /// The plugin id.
        id: String,
        /// The version of the `.yml`.
        version: String,
    },
    /// The model uses the library, the host knows the plugin, but the `.yml` does not list it.
    NotIncluded {
        /// The plugin id.
        id: String,
        /// The version that the host has.
        version: String,
        /// The notice for the user: "This model uses Slotted angle 0.1. Include it?"
        notice: String,
    },
    /// The `.yml` lists a version that the host does not have. Before the store exists, nothing can install it.
    OtherVersion {
        /// The plugin id.
        id: String,
        /// The version of the `.yml`.
        wanted: String,
        /// The version that the host has.
        have: String,
    },
    /// The host does not know the library or the plugin.
    Unknown {
        /// The library name or the plugin id.
        name: String,
    },
}

impl IncludeState {
    /// The plugin id or the library name.
    pub fn id(&self) -> &str {
        match self {
            IncludeState::Included { id, .. }
            | IncludeState::NotIncluded { id, .. }
            | IncludeState::OtherVersion { id, .. } => id,
            IncludeState::Unknown { name } => name,
        }
    }
}

/// `0.1.0` gives `0.1`.
pub fn short_version(v: &str) -> String {
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() >= 2 {
        format!("{}.{}", parts[0], parts[1])
    } else {
        v.to_string()
    }
}

/// The notice for a plugin that a model uses and does not include.
pub fn include_notice(name: &str, version: &str) -> String {
    format!(
        "This model uses {name} {}. Include it?",
        short_version(version)
    )
}

/// The states of the plugins of a model: first the libraries of the source, in their order, then the other
/// plugins of the `.yml`.
pub fn include_states(source: &str, included: &Included, registry: &Registry) -> Vec<IncludeState> {
    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for name in used_libraries(source) {
        match registry.by_library(&name) {
            Some(p) => {
                seen.push(p.id().to_string());
                out.push(state_of(p.id(), included, registry));
            }
            None => out.push(match included.get(&name) {
                Some(_) => state_of(&name, included, registry),
                None => IncludeState::Unknown { name },
            }),
        }
    }
    for id in included.keys() {
        if !seen.contains(id) && !out.iter().any(|s| s.id() == id) {
            out.push(state_of(id, included, registry));
        }
    }
    out
}

fn state_of(id: &str, included: &Included, registry: &Registry) -> IncludeState {
    let Some(p) = registry.get(id) else {
        return IncludeState::Unknown { name: id.into() };
    };
    let have = p.manifest.version.clone();
    match included.get(id) {
        Some(v) if *v == have => IncludeState::Included {
            id: id.into(),
            version: v.clone(),
        },
        Some(v) => IncludeState::OtherVersion {
            id: id.into(),
            wanted: v.clone(),
            have,
        },
        None => IncludeState::NotIncluded {
            id: id.into(),
            notice: include_notice(&p.manifest.name, &have),
            version: have,
        },
    }
}

/// The `plugins:` map after the user includes a plugin: the id with the version that the host has. The app
/// writes it into the `.yml`.
pub fn include_plugin(included: &Included, id: &str, registry: &Registry) -> Option<Included> {
    let p = registry.get(id)?;
    let mut out = included.clone();
    out.insert(id.to_string(), p.manifest.version.clone());
    Some(out)
}

/// The ids of the included plugins that the host has in the right version.
pub fn active_plugins(included: &Included, registry: &Registry) -> Vec<String> {
    registry
        .packages()
        .iter()
        .filter(|p| included.get(p.id()) == Some(&p.manifest.version))
        .map(|p| p.id().to_string())
        .collect()
}
