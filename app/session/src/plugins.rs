//! The plugins of a model: the
//! include, the library path, the settings layers, the store and the facts.
//! The window, the command line and the MCP bridge call these functions.
//!
//! - `open` gives the host the `plugins` of the data of the model (only these get
//!   calls), the settings layers and the store of the model, and puts
//!   the SCAD folders of the included plugins on the library path.
//! - `with_settings` gives a copy of the definition whose `settings` have
//!   the values of the host. Then `$cgeocad_settings` of each OpenSCAD run
//!   has the defaults and the user values of the plugins too.
//! - `input` makes the facts and the core rows of a built model for
//!   `PluginHost::update`.
//! - `include` and `set_setting` write the data of the model. Opening a file never
//!   includes a plugin: only a click of the user does.

use crate::prices::ModelStore;
use anyhow::{Context, Result};
use cgeocad_geom::mesh::Mesh;
use cgeocad_geom::ops::transformed;
use cgeocad_model_tree::{Bounds, Finding, Model};
use cgeocad_params::definition::{Definition, KeyValues};
use cgeocad_store::DefPlace;
use cgeocad_plugin_host::{
    Callbacks, IncludeState, Included, Layers, ModelInput, PluginHost, core_findings, core_rows,
    facts_from_model, include_plugin, include_states, write_libraries,
};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The meshes of the shapes of the last build, by shape hash, in the frame
/// of their mark. The callback `shape_mesh` of the host reads them.
pub type ShapeMeshes = Arc<Mutex<HashMap<String, Mesh>>>;

/// A host with the builtin plugins, the installed plugins of the store and
/// the callback `shape_mesh`, which gives the meshes of `shapes`.
pub fn new_host(shapes: &ShapeMeshes) -> PluginHost {
    let mut host = PluginHost::builtin();
    host.add_package_source(Arc::new(crate::plugin_store::installed_package));
    let s = shapes.clone();
    host.set_callbacks(Callbacks {
        shape_mesh: Some(Box::new(move |hash: &str| {
            let map = s.lock().unwrap_or_else(|e| e.into_inner());
            let m = map.get(hash).ok_or_else(|| {
                cgeocad_plugin_host::api::Failure::new("no-mesh", "The shape is not built.")
            })?;
            Ok(cgeocad_plugin_host::api::Mesh {
                positions: m.vertices.iter().flat_map(|v| v.to_array()).collect(),
                triangles: m.triangles.iter().flatten().copied().collect(),
            })
        })),
        ..Callbacks::default()
    });
    host
}

/// The `plugins:` of a definition as the map of the host.
pub fn included(def: &Definition) -> Included {
    def.plugins.iter().cloned().collect()
}

/// The folder for the SCAD libraries of the plugins: `<cache>/lib`, else a
/// folder in the temp folder.
fn library_base() -> PathBuf {
    cgeocad_store::cache_dir()
        .map(|c| c.join("lib"))
        .unwrap_or_else(|| std::env::temp_dir().join("cgeocad-lib"))
}

/// Writes the SCAD folders of the included plugins and puts them on the
/// library path of each later OpenSCAD run. A model without plugins gets no
/// extra folder, as in version 0.8. Gives the folders.
pub fn apply_libraries(host: &PluginHost) -> Vec<PathBuf> {
    let active = host.active();
    let packages: Vec<_> = active
        .iter()
        .filter_map(|id| host.registry().get(id))
        .collect();
    let dirs = if packages.is_empty() {
        Vec::new()
    } else {
        write_libraries(&library_base(), &packages).unwrap_or_default()
    };
    cgeocad_openscad::library::set_extra_dirs(dirs.clone());
    dirs
}

/// The settings of the user for all plugins (Settings window), from
/// `<config>/plugins.json`: `{ plugin: { key: value } }`.
pub fn user_settings() -> Map<String, Value> {
    user_settings_path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn user_settings_path() -> Option<PathBuf> {
    Some(cgeocad_store::config_dir()?.join("plugins.json"))
}

/// Writes one user setting of a plugin into `<config>/plugins.json`.
pub fn save_user_setting(plugin: &str, key: &str, value: Value) -> Result<()> {
    let path = user_settings_path().context("no config folder")?;
    let mut all = user_settings();
    let entry = all
        .entry(plugin.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if let Some(m) = entry.as_object_mut() {
        m.insert(key.to_string(), value);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(&Value::Object(all))?;
    std::fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// Removes one user setting of a plugin from `<config>/plugins.json`: the
/// plugin then uses its default again. Undo of a change in the Settings
/// window.
pub fn remove_user_setting(plugin: &str, key: &str) -> Result<()> {
    let path = user_settings_path().context("no config folder")?;
    let mut all = user_settings();
    let Some(m) = all.get_mut(plugin).and_then(|v| v.as_object_mut()) else {
        return Ok(());
    };
    if m.remove(key).is_none() {
        return Ok(());
    }
    if m.is_empty() {
        all.remove(plugin);
    }
    let text = serde_json::to_string_pretty(&Value::Object(all))?;
    std::fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// The settings layers of a plugin: `settings.<id>` of the data of the model and the
/// user settings.
pub fn layers(def: &Definition, user: &Map<String, Value>, id: &str) -> Layers {
    let model = def
        .settings
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.values.iter().cloned().collect())
        .unwrap_or_default();
    let user = user
        .get(id)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    Layers {
        model,
        user,
        ..Layers::default()
    }
}

/// Gives the host the plugins, the settings and the store of the model
/// `file` with the definition `def`, and sets the library path.
pub fn open(host: &mut PluginHost, file: &Path, def: &Definition) -> ModelStore {
    configure(host, def);
    let store = ModelStore::open(file);
    host.set_store(Box::new(store.clone()));
    store
}

/// Gives the host the plugins and the settings of `def`, and sets the
/// library path. The store stays.
pub fn configure(host: &mut PluginHost, def: &Definition) {
    host.set_included(included(def));
    let user = user_settings();
    for id in host.active() {
        host.set_layers(&id, layers(def, &user, &id));
    }
    apply_libraries(host);
}

/// A copy of `def` whose `settings` have the values of the host for each
/// included plugin: the defaults, the user values and the values of the
/// data of the model. A model without plugins gets `def` as it is.
pub fn with_settings(host: &mut PluginHost, def: &Definition) -> Definition {
    let mut out = def.clone();
    for (plugin, key, value) in host.scad_settings() {
        let v = match value {
            cgeocad_model_tree::Value::Number(n) => serde_json::json!(n),
            cgeocad_model_tree::Value::Bool(b) => Value::Bool(b),
            cgeocad_model_tree::Value::Text(t) => Value::String(t),
        };
        let at = match out.settings.iter().position(|s| s.id == plugin) {
            Some(i) => i,
            None => {
                out.settings.push(KeyValues {
                    id: plugin.clone(),
                    values: Vec::new(),
                });
                out.settings.len() - 1
            }
        };
        let s = &mut out.settings[at];
        match s.values.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = v,
            None => s.values.push((key, v)),
        }
    }
    out
}

/// The date of today as `YYYY-MM-DD` (UTC). The plugins have no clock.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    // Civil date from days (H. Hinnant).
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The input of `PluginHost::update` for a built model: the facts with
/// their sizes, the core rows and the checks of the core.
pub fn input(model: &Model, sizes: &[Option<Bounds>], checks: &[Finding]) -> ModelInput {
    let facts = facts_from_model(model, Some(sizes), "");
    ModelInput {
        core_rows: core_rows(&facts).rows,
        facts,
        core_findings: core_findings(checks),
        today: Some(today()),
    }
}

/// The meshes of the sheet parts of a build, by shape hash, in the frame of
/// their mark: the panel drawings take their outline from them.
pub fn sheet_meshes(model: &Model, pieces: &[crate::tree::Piece]) -> HashMap<String, Mesh> {
    let mut out = HashMap::new();
    for p in pieces {
        let Some(f) = p.fact.and_then(|f| model.facts.get(f as usize)) else {
            continue;
        };
        if f.kind != "sheet" || f.shape.is_empty() || out.contains_key(&f.shape) {
            continue;
        }
        let m = crate::tree::matrix(&f.matrix);
        if m.determinant().abs() < 1e-9 {
            continue;
        }
        out.insert(f.shape.clone(), transformed(&p.mesh, m.inverse()));
    }
    out
}

/// The notices of the plugins that a model uses: one for each plugin that
/// the model does not include, and notes for the other states.
pub fn notices(source: &str, host: &PluginHost) -> Vec<IncludeState> {
    include_states(source, host.included(), host.registry())
        .into_iter()
        .filter(|s| !matches!(s, IncludeState::Included { .. }))
        .collect()
}

/// Includes the plugin `id`: writes its version to `plugins` of the data
/// of the model and gives the new definition. Only a click of the user
/// calls this.
pub fn include(
    host: &PluginHost,
    place: &DefPlace,
    def: &Definition,
    id: &str,
) -> Result<Definition> {
    let map = include_plugin(&included(def), id, host.registry())
        .with_context(|| format!("CgeoCAD has no plugin {id}"))?;
    let mut new = def.clone();
    new.plugins = map.into_iter().collect();
    cgeocad_store::definition::write_plugins(place, &new)?;
    Ok(new)
}

/// Writes one setting of a plugin to `settings.<plugin>.<key>` of the data
/// of the model. Gives the new definition.
pub fn set_setting(
    place: &DefPlace,
    def: &Definition,
    plugin: &str,
    key: &str,
    value: Value,
) -> Result<Definition> {
    let mut new = def.clone();
    let at = match new.settings.iter().position(|s| s.id == plugin) {
        Some(i) => i,
        None => {
            new.settings.push(KeyValues {
                id: plugin.to_string(),
                values: Vec::new(),
            });
            new.settings.len() - 1
        }
    };
    let s = &mut new.settings[at];
    match s.values.iter_mut().find(|(k, _)| k == key) {
        Some(e) => e.1 = value,
        None => s.values.push((key.to_string(), value)),
    }
    cgeocad_store::definition::write_settings(place, &new)?;
    Ok(new)
}

/// True when a setting of the plugin goes to OpenSCAD: then a change needs
/// a new build. The settings of plugins without a SCAD library do not.
pub fn library_setting(host: &PluginHost, plugin: &str) -> bool {
    host.registry()
        .get(plugin)
        .is_some_and(|p| p.library_name().is_some())
}
