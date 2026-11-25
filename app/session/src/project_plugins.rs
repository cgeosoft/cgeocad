//! The plugins of a project (PLAN.md, section 6 and P14).
//!
//! - The project lists its plugins with version ranges (`plugins:`). A
//!   single model lists them with exact versions in its `.yml`.
//! - P14: opening a file never runs a plugin that the user did not accept.
//!   A project file can come from another person, so its plugins are
//!   included only after `accept_plugins`: the window asks, the command line
//!   needs `--include-plugins`. The lock file does not accept plugins: it
//!   can come in a package from another person too. It only tells which
//!   versions the project used.
//! - The `.yml` of a single model includes its plugins, as in Phase 3.
//! - An included plugin puts its SCAD library on the library path of
//!   OpenSCAD and analyzes the facts of the objects.
//! - `save` writes `<name>.cocad.lock` with the versions of the included
//!   plugins and a SHA-256 of each package (for a builtin plugin: of its
//!   manifest and its SCAD library files).

use crate::project::{Note, ProjectSession, write_atomic};
use anyhow::Result;
use cocad_plugin_host::{Included, Layers, Package, PluginHost, Registry, write_libraries};
use cocad_scene::Version;
use cocad_scene::lock::{Lock, Locked, lock_file_name};
use std::path::{Path, PathBuf};

/// The plugin state of a session.
#[derive(Default)]
pub(crate) struct Plugins {
    /// The user accepted the plugins of the project (P14).
    accepted: bool,
    /// For a single model: the plugins of its `.yml`.
    model: Option<Included>,
    /// The lock file at the open.
    lock: Option<Lock>,
    lock_notes: Vec<Note>,
}

impl Plugins {
    pub(crate) fn read_model_yml(&mut self, scad: &Path) {
        let yml = cocad_params::definition::path_for(scad);
        let text = std::fs::read_to_string(yml).unwrap_or_default();
        self.model = Some(cocad_plugin_host::included_in_yml(&text));
    }
}

/// The state of one plugin of the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginState {
    /// The plugin is included: its library is on the path and it analyzes.
    Included { id: String, version: String },
    /// The project lists the plugin and CoCAD has a version in the range,
    /// but the user did not accept it yet.
    NotAccepted {
        id: String,
        version: String,
        /// "This project uses Slotted angle 0.1. Include it?"
        notice: String,
    },
    /// CoCAD has a version that is not in the range of the project.
    OtherVersion {
        id: String,
        wanted: String,
        have: String,
    },
    /// CoCAD does not know the plugin.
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
    let mut h = cocad_plugin_sdk::hash::Sha256::new();
    h.update(p.manifest_text.as_bytes());
    let mut files = p.library_files();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    for (path, bytes) in files {
        h.update(&[0]);
        h.update(path.as_bytes());
        h.update(&[0]);
        h.update(&bytes);
    }
    cocad_plugin_sdk::hash::hex(&h.finish())
}

/// The folder where the SCAD libraries of the plugins go.
fn library_base() -> PathBuf {
    cocad_store::cache_dir()
        .map(|c| c.join("lib"))
        .unwrap_or_else(|| std::env::temp_dir().join("cocad-lib"))
}

impl ProjectSession {
    /// The user accepts the plugins of the project (P14). The window calls
    /// it after the user says yes. The command line calls it for
    /// `--include-plugins`.
    pub fn accept_plugins(&mut self) {
        self.plugins.accepted = true;
        self.cache.clear();
    }

    /// True when the plugins are accepted, or for a single model, where the
    /// `.yml` includes them.
    pub fn plugins_accepted(&self) -> bool {
        self.plugins.accepted || self.plugins.model.is_some()
    }

    /// The state of each plugin of the project, in file order.
    pub fn plugin_states(&self) -> Vec<PluginState> {
        let registry = Registry::builtin();
        if let Some(model) = &self.plugins.model {
            return (model.iter())
                .map(|(id, v)| match registry.get(id) {
                    None => PluginState::Unknown { id: id.clone() },
                    Some(p) if p.manifest.version == *v => PluginState::Included {
                        id: id.clone(),
                        version: v.clone(),
                    },
                    Some(p) => PluginState::OtherVersion {
                        id: id.clone(),
                        wanted: v.clone(),
                        have: p.manifest.version.clone(),
                    },
                })
                .collect();
        }
        (self.project.plugins.iter())
            .map(|(id, range)| {
                let Some(p) = registry.get(id) else {
                    return PluginState::Unknown { id: id.clone() };
                };
                let have = p.manifest.version.clone();
                let fits = have
                    .parse::<Version>()
                    .is_ok_and(|v: Version| range.matches(&v));
                if !fits {
                    PluginState::OtherVersion {
                        id: id.clone(),
                        wanted: range.to_string(),
                        have,
                    }
                } else if self.plugins.accepted {
                    PluginState::Included {
                        id: id.clone(),
                        version: have,
                    }
                } else {
                    let notice = format!(
                        "This project uses {} {}. Include it?",
                        p.manifest.name,
                        cocad_plugin_host::short_version(&have)
                    );
                    PluginState::NotAccepted {
                        id: id.clone(),
                        version: have,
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
                    format!("the project needs {id} {wanted}, but CoCAD has {have}"),
                )),
                PluginState::Unknown { id } => {
                    out.push(Note::warning(None, format!("CoCAD has no plugin `{id}`")))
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
    /// versions that CoCAD has. Empty when there is no lock file.
    pub fn lock_problems(&self) -> Vec<String> {
        let Some(lock) = &self.plugins.lock else {
            return Vec::new();
        };
        let mut out: Vec<String> = (lock.check(&self.project.plugins).iter())
            .map(|p| p.to_string())
            .collect();
        let registry = Registry::builtin();
        for l in &lock.plugins {
            if let Some(p) = registry.get(&l.id)
                && p.manifest.version != l.version.to_string()
            {
                out.push(format!(
                    "the lock file has `{}` {}, but CoCAD has {}",
                    l.id, l.version, p.manifest.version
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
        let registry = Registry::builtin();
        let mut lock = Lock::default();
        for (id, version) in &included {
            let (Some(p), Ok(v)) = (registry.get(id), version.parse::<Version>()) else {
                continue;
            };
            lock.plugins.push(Locked {
                id: id.clone(),
                version: v,
                sha256: package_sha256(p),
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
        let registry = Registry::builtin();
        let pkgs: Vec<&Package> = (registry.packages().iter())
            .filter(|p| included.get(p.id()) == Some(&p.manifest.version))
            .collect();
        write_libraries(&library_base(), &pkgs).unwrap_or_default()
    }

    /// A plugin host with the included plugins and the plugin settings of
    /// the project. `object` gives the settings of one object too.
    pub fn plugin_host(&self, object: Option<&str>) -> PluginHost {
        let mut host = PluginHost::builtin();
        let included = self.included_plugins();
        let obj = object.and_then(|id| self.project.object(id));
        for id in included.keys() {
            let get = |m: &cocad_scene::Nested| match m.get(id) {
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
