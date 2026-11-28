//! The plugins of a project.
//!
//! - The project lists its plugins with version ranges (`plugins:`). A
//!   single model lists them with exact versions in its data.
//! - Opening a file never runs a plugin that the user did not accept.
//!   A project file can come from another person, so its plugins are
//!   included only after `accept_plugins`: the window asks, the command line
//!   needs `--include-plugins`. The lock file does not accept plugins: it
//!   can come in a package from another person too. It only tells which
//!   versions the project used.
//! - The data of a single model includes its plugins.
//! - An included plugin puts its SCAD library on the library path of
//!   OpenSCAD and analyzes the facts of the objects.
//! - `save` writes `<name>.cgeocad.lock` with the versions of the included
//!   plugins and a SHA-256 of each package (for a builtin plugin: of its
//!   manifest and its SCAD library files).

use crate::plugin_store::{Available, Origin, available, newest_in, package_of};
use crate::project::{Note, ProjectSession, write_atomic};
use anyhow::Result;
use cgeocad_plugin_host::{Included, Layers, Package, PluginHost, write_libraries};
use cgeocad_scene::Version;
use cgeocad_scene::lock::{Lock, Locked, lock_file_name};
use std::path::PathBuf;

/// The plugin state of a session.
#[derive(Default)]
pub(crate) struct Plugins {
    /// The user accepted the plugins of the project.
    accepted: bool,
    /// For a single model: the plugins of its entry.
    model: Option<Included>,
    /// The lock file at the open.
    lock: Option<Lock>,
    lock_notes: Vec<Note>,
}

impl Plugins {
    pub(crate) fn read_model(&mut self, def: &cgeocad_params::definition::Definition) {
        self.model = Some(crate::plugins::included(def));
    }

    /// The plugin state of the builder of the scene: the plugins of the
    /// data of each model in `models` are included.
    pub(crate) fn of_models(models: &cgeocad_scene::Nested) -> Plugins {
        let mut all = Included::new();
        for entry in models.values() {
            if let serde_json::Value::Object(e) = entry {
                let def = cgeocad_params::definition::parse_entry(e);
                for (id, v) in crate::plugins::included(&def) {
                    all.entry(id).or_insert(v);
                }
            }
        }
        Plugins {
            model: Some(all),
            ..Plugins::default()
        }
    }
}

/// The state of one plugin of the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginState {
    /// The plugin is included: its library is on the path and it analyzes.
    Included { id: String, version: String },
    /// The project lists the plugin and CgeoCAD has a version in the range,
    /// but the user did not accept it yet.
    NotAccepted {
        id: String,
        version: String,
        /// "This project uses Slotted angle 0.1. Include it?"
        notice: String,
    },
    /// CgeoCAD has a version that is not in the range of the project.
    OtherVersion {
        id: String,
        wanted: String,
        have: String,
    },
    /// CgeoCAD does not know the plugin.
    Unknown { id: String },
}

impl PluginState {
    pub fn id(&self) -> &str {
        match self {
            PluginState::Included { id, .. }
            | PluginState::NotAccepted { id, .. }
            | PluginState::OtherVersion { id, .. }
            | PluginState::Unknown { id } => id,
        }
    }
}

/// The SHA-256 of a package for the lock file, in 64 hex digits: of the
/// manifest and the SCAD library files, in name order.
pub fn package_sha256(p: &Package) -> String {
    let mut h = cgeocad_plugin_sdk::hash::Sha256::new();
    h.update(p.manifest_text.as_bytes());
    let mut files = p.library_files();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    for (path, bytes) in files {
        h.update(&[0]);
        h.update(path.as_bytes());
        h.update(&[0]);
        h.update(&bytes);
    }
    cgeocad_plugin_sdk::hash::hex(&h.finish())
}

/// The folder where the SCAD libraries of the plugins go.
fn library_base() -> PathBuf {
    cgeocad_store::cache_dir()
        .map(|c| c.join("lib"))
        .unwrap_or_else(|| std::env::temp_dir().join("cgeocad-lib"))
}

impl ProjectSession {
    /// The user accepts the plugins of the project. The window calls
    /// it after the user says yes. The command line calls it for
    /// `--include-plugins`.
    pub fn accept_plugins(&mut self) {
        self.plugins.accepted = true;
        self.cache.clear();
    }

    /// True when the plugins are accepted, or for a single model, where the
    /// data includes them.
    pub fn plugins_accepted(&self) -> bool {
        self.plugins.accepted || self.plugins.model.is_some()
    }

    /// The state of each plugin of the project, in file order. The versions
    /// that CgeoCAD has are the builtin and the installed ones
    /// (`plugin_store::available`).
    pub fn plugin_states(&self) -> Vec<PluginState> {
        if let Some(model) = &self.plugins.model {
            return (model.iter())
                .map(|(id, v)| {
                    let have = available(id);
                    if have.iter().any(|a| a.version.to_string() == *v) {
                        PluginState::Included {
                            id: id.clone(),
                            version: v.clone(),
                        }
                    } else if let Some(last) = have.last() {
                        PluginState::OtherVersion {
                            id: id.clone(),
                            wanted: v.clone(),
                            have: last.version.to_string(),
                        }
                    } else {
                        PluginState::Unknown { id: id.clone() }
                    }
                })
                .collect();
        }
        (self.project.plugins.iter())
            .map(|(id, range)| {
                let have = available(id);
                let Some(last) = have.last() else {
                    return PluginState::Unknown { id: id.clone() };
                };
                let locked = (self.plugins.lock.as_ref())
                    .and_then(|l| l.get(id))
                    .map(|l| l.version)
                    .filter(|v| range.matches(v) && have.iter().any(|a| a.version == *v));
                let Some(chosen) = locked.or_else(|| newest_in(id, range).map(|a| a.version))
                else {
                    return PluginState::OtherVersion {
                        id: id.clone(),
                        wanted: range.to_string(),
                        have: last.version.to_string(),
                    };
                };
                let version = chosen.to_string();
                if self.plugins.accepted {
                    PluginState::Included {
                        id: id.clone(),
                        version,
                    }
                } else {
                    let name = package_of(id, &version)
                        .map(|p| p.manifest.name.clone())
                        .unwrap_or_else(|| id.clone());
                    let notice = format!(
                        "This project uses {name} {}. Include it?",
                        cgeocad_plugin_host::short_version(&version)
                    );
                    PluginState::NotAccepted {
                        id: id.clone(),
                        version,
                        notice,
                    }
                }
            })
            .collect()
    }

    /// The included plugins: id and version.
    pub fn included_plugins(&self) -> Included {
        (self.plugin_states().into_iter())
            .filter_map(|s| match s {
                PluginState::Included { id, version } => Some((id, version)),
                _ => None,
            })
            .collect()
    }

    /// The notes about the plugins and the lock file.
    pub(crate) fn plugin_notes(&self) -> Vec<Note> {
        let mut out = self.plugins.lock_notes.clone();
        for s in self.plugin_states() {
            match s {
                PluginState::Included { .. } => {}
                PluginState::NotAccepted { notice, .. } => out.push(Note::info(None, notice)),
                PluginState::OtherVersion { id, wanted, have } => out.push(Note::warning(
                    None,
                    format!("the project needs {id} {wanted}, but CgeoCAD has {have}"),
                )),
                PluginState::Unknown { id } => {
                    out.push(Note::warning(None, format!("CgeoCAD has no plugin `{id}`")))
                }
            }
        }
        out
    }

    /// The path of the lock file, `None` for a single model.
    pub fn lock_path(&self) -> Option<PathBuf> {
        let file = self.file.as_ref()?;
        let name = file.file_name()?.to_string_lossy().into_owned();
        Some(file.with_file_name(lock_file_name(&name)))
    }

    /// The problems of the lock file against the project and against the
    /// versions that CgeoCAD has. Empty when there is no lock file.
    pub fn lock_problems(&self) -> Vec<String> {
        let Some(lock) = &self.plugins.lock else {
            return Vec::new();
        };
        let mut out: Vec<String> = (lock.check(&self.project.plugins).iter())
            .map(|p| p.to_string())
            .collect();
        for l in &lock.plugins {
            if !available(&l.id).iter().any(|a| a.version == l.version) {
                out.push(format!(
                    "the lock file has `{}` {}, but CgeoCAD does not have this version",
                    l.id, l.version
                ));
            }
        }
        out
    }

    /// True when a lock file was there at the open.
    pub fn has_lock(&self) -> bool {
        self.plugins.lock.is_some()
    }

    pub(crate) fn read_lock(&mut self) {
        let Some(path) = self.lock_path() else { return };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        match Lock::parse(&text) {
            Ok(l) => self.plugins.lock = Some(l),
            Err(e) => self.plugins.lock_notes.push(Note::warning(
                None,
                format!("the lock file does not read: {}", e.message),
            )),
        }
        for p in self.lock_problems() {
            self.plugins.lock_notes.push(Note::warning(None, p));
        }
    }

    /// Writes the lock file with the included plugins. Nothing when no
    /// plugin is included.
    pub(crate) fn write_lock(&mut self) -> Result<()> {
        let included = self.included_plugins();
        let Some(path) = self.lock_path() else {
            return Ok(());
        };
        if included.is_empty() {
            return Ok(());
        }
        let mut lock = Lock::default();
        for (id, version) in &included {
            let Ok(v) = version.parse::<Version>() else {
                continue;
            };
            let sha256 = match available(id).into_iter().find(|a| a.version == v) {
                Some(Available {
                    origin: Origin::Installed { sha256, .. },
                    ..
                }) => sha256,
                Some(_) => match package_of(id, version) {
                    Some(p) => package_sha256(&p),
                    None => continue,
                },
                None => continue,
            };
            lock.plugins.push(Locked {
                id: id.clone(),
                version: v,
                sha256,
            });
        }
        write_atomic(&path, lock.to_text().as_bytes())?;
        self.plugins.lock = Some(lock);
        self.plugins.lock_notes.clear();
        Ok(())
    }

    /// Writes the SCAD libraries of the included plugins and gives their
    /// folders for the library path of OpenSCAD.
    pub fn library_dirs(&self) -> Vec<PathBuf> {
        let included = self.included_plugins();
        if included.is_empty() {
            return Vec::new();
        }
        let pkgs: Vec<Package> = (included.iter())
            .filter_map(|(id, v)| package_of(id, v))
            .collect();
        let refs: Vec<&Package> = pkgs.iter().collect();
        write_libraries(&library_base(), &refs).unwrap_or_default()
    }

    /// A plugin host with the included plugins and the plugin settings of
    /// the project. `object` gives the settings of one object too.
    pub fn plugin_host(&self, object: Option<&str>) -> PluginHost {
        let mut host = PluginHost::builtin();
        host.add_package_source(std::sync::Arc::new(crate::plugin_store::installed_package));
        let included = self.included_plugins();
        let obj = object.and_then(|id| self.project.object(id));
        for id in included.keys() {
            let get = |m: &cgeocad_scene::Nested| match m.get(id) {
                Some(serde_json::Value::Object(o)) => o.clone(),
                _ => serde_json::Map::new(),
            };
            host.set_layers(
                id,
                Layers {
                    object: obj.map(|o| get(&o.settings)).unwrap_or_default(),
                    project: get(&self.project.settings),
                    ..Layers::default()
                },
            );
        }
        host.set_included(included);
        host
    }
}
