//! The plugins that the models of a project use and that their data does
//! not include. The window asks for them one time for the project.
//!
//! Opening a file never includes a plugin: only a click of the user calls
//! `include_needs`.

use crate::plugins::{include, included};
use crate::project::ProjectSession;
use anyhow::Result;
use cgeocad_params::definition::parse_entry;
use cgeocad_plugin_host::{IncludeState, PluginHost, Registry, include_states};
use cgeocad_scene::Source;
use cgeocad_store::DefPlace;
use std::path::Path;

/// One plugin that a model of the project uses and that the data of the
/// model does not include.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    /// The key of the model in `models`: the `file` of its objects.
    pub model: String,
    /// The name of the first object of the model, for the user.
    pub label: String,
    /// The plugin id.
    pub plugin: String,
}

impl ProjectSession {
    /// The plugins that the `.scad` models of the project use and that
    /// their data does not include, in the order of the objects: the
    /// plugins of the `use` lines, and the plugins of the mesh steps of the
    /// objects. Each model counts one time for each plugin. A model file
    /// that cannot be read gives no need from its `use` lines.
    pub fn plugin_needs(&self, registry: &Registry) -> Vec<Need> {
        let mut out: Vec<Need> = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for o in &self.project().objects {
            let Source::Scad { file } = &o.source else {
                continue;
            };
            // The mesh steps of the object need their plugin in the data of the model.
            if !o.steps.is_empty() {
                let def = (self.project().model(file))
                    .map(parse_entry)
                    .unwrap_or_default();
                for s in &o.steps {
                    let known = registry.get(&s.plugin).is_some_and(|p| p.manifest.reshape);
                    let has = def.plugins.iter().any(|(id, _)| *id == s.plugin);
                    let twice = out.iter().any(|n| n.model == *file && n.plugin == s.plugin);
                    if known && !has && !twice {
                        out.push(Need {
                            model: file.clone(),
                            label: o.label().to_string(),
                            plugin: s.plugin.clone(),
                        });
                    }
                }
            }
            if seen.contains(&file.as_str()) {
                continue;
            }
            seen.push(file);
            let Ok(source) = std::fs::read_to_string(self.path_of(file)) else {
                continue;
            };
            let def = (self.project().model(file))
                .map(parse_entry)
                .unwrap_or_default();
            for state in include_states(&source, &included(&def), registry) {
                let (IncludeState::NotIncluded { id, .. } | IncludeState::OtherVersion { id, .. }) =
                    state
                else {
                    continue;
                };
                if out.iter().any(|n| n.model == *file && n.plugin == id) {
                    continue;
                }
                out.push(Need {
                    model: file.clone(),
                    label: o.label().to_string(),
                    plugin: id,
                });
            }
        }
        out
    }

    /// The ids of the plugins in the data of the `.scad` models of the
    /// project, each one time, in the order of the objects.
    pub fn model_plugins(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for o in &self.project().objects {
            let Source::Scad { file } = &o.source else {
                continue;
            };
            let Some(entry) = self.project().model(file) else {
                continue;
            };
            for (id, _) in parse_entry(entry).plugins {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        out
    }
}

/// Includes each plugin of `needs` in the data of its model, in the
/// project file `project`. Only a click of the user calls this.
pub fn include_needs(host: &PluginHost, project: &Path, needs: &[Need]) -> Result<()> {
    for need in needs {
        let place = DefPlace::new(project, need.model.clone());
        let def = cgeocad_store::definition::load(&place)?;
        include(host, &place, &def, &need.plugin)?;
    }
    Ok(())
}
