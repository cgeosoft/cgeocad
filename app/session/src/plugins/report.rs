//! The parts list and the checks of a model with its plugins, for the
//! window, the command line (`cgeocad run`, `cgeocad documents`,
//! `cgeocad parts-list`) and the MCP tools.
//!
//! The plugin rows replace the core rows of their facts: raw beams in place
//! of single angles, whole sheets, slide pairs. The findings of the plugins
//! come after the checks of the core, with the failures and faults of the
//! plugin code.

use crate::marked::PartsList;
use crate::model::report::host_finding;
use crate::plugins::{
    ShapeMeshes, apply_libraries, input, new_host, open, sheet_meshes, with_settings,
};
use crate::prices::ModelStore;
use crate::report::{Report, register_values, valued_tree};
use crate::tree::{build_marked, cache_folder};
use anyhow::Result;
use cgeocad_model_tree::{Finding, Level, Reading};
use cgeocad_openscad::Config;
use cgeocad_params::definition::Definition;
use cgeocad_plugin_host::{ModelInput, PluginHost};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// A model file with its plugins.
pub struct PluginReport {
    pub host: PluginHost,
    pub report: Report,
    pub store: ModelStore,
    /// The definition with the settings of the plugins.
    pub def: Definition,
}

/// Builds the model `file` with the plugins of its definition and gives the
/// facts to the plugins. The parts build when the model has plugins or a
/// part mark without a size.
pub fn plugin_report(
    cfg: &Config,
    file: &Path,
    params: &[String],
    def: &Definition,
    cancel: &Arc<AtomicBool>,
) -> Result<PluginReport> {
    let shapes = ShapeMeshes::default();
    let mut host = new_host(&shapes);
    let store = open(&mut host, file, def);
    let def = with_settings(&mut host, def);
    let v = valued_tree(cfg, file, params, &def, cancel)?;
    let report = match v.tree.reading {
        Reading::NoMarks { findings } => Report::no_marks(findings, v.defines),
        Reading::Marked(model) => {
            let need = !host.active().is_empty() || crate::tree::needs_sizes(&model);
            if need {
                let cache = cache_folder();
                let built = build_marked(cfg, model, cache.as_deref(), cancel)?;
                *shapes.lock().unwrap_or_else(|e| e.into_inner()) =
                    sheet_meshes(&built.model, &built.pieces);
                Report::of_built(&built, v.defines, &v.notes)
            } else {
                let sizes = crate::tree::no_sizes(&model);
                Report::new(model, sizes, v.defines, &v.notes)
            }
        }
    };
    if report.marked {
        host.update(input(&report.model, &report.sizes, &report.checks));
    } else {
        host.update(ModelInput::default());
    }
    Ok(PluginReport {
        host,
        report,
        store,
        def,
    })
}

/// Sets the library path for the plugins of the definition of `file`, for a
/// command that builds the model without a report (`export`, `slice`).
pub fn apply_model_libraries(def: &Definition) {
    let mut host = PluginHost::builtin();
    host.set_included(crate::plugins::included(def));
    apply_libraries(&host);
}

/// The definition with the settings of its plugins (defaults, user values,
/// values of the data of the model), for the `-D` arguments of a command.
pub fn settings_of(def: &Definition) -> Definition {
    if def.plugins.is_empty() {
        return def.clone();
    }
    let mut host = PluginHost::builtin();
    host.set_included(crate::plugins::included(def));
    let user = crate::plugins::user_settings();
    for id in host.active() {
        host.set_layers(&id, crate::plugins::layers(def, &user, &id));
    }
    with_settings(&mut host, def)
}

/// Sets the plugin library path, merges plugin settings into `def`, and
/// registers the `-D` unit and setting defines for OpenSCAD runs of `file`.
pub fn prepare_model(file: &Path, def: &Definition) -> Definition {
    apply_model_libraries(def);
    let def = settings_of(def);
    register_values(file, &def);
    def
}

/// True when the host has an included plugin.
pub fn has_plugins(host: &PluginHost) -> bool {
    !host.active().is_empty()
}

/// The merged rows of the host as a parts list: equal rows joined, in the
/// groups buy, cut, print and own.
pub fn merged_list(host: &PluginHost) -> PartsList {
    let rows = cgeocad_parts_list::join(&host.merged().rows);
    let rows = cgeocad_parts_list::groups(&rows)
        .into_iter()
        .flat_map(|g| g.rows)
        .collect();
    PartsList {
        rows,
        notes: Vec::new(),
    }
}

/// The merged findings of the host, with the failures and faults of the
/// plugin code and the notes of the host. Warnings come first.
pub fn merged_checks(host: &PluginHost) -> Vec<Finding> {
    let m = host.merged();
    let mut out: Vec<Finding> = m.findings.iter().map(|(_, f)| host_finding(f)).collect();
    for (id, e) in host.errors() {
        out.push(Finding {
            level: Level::Warning,
            code: "plugin-error".into(),
            text: format!("{id}: {e}"),
            facts: Vec::new(),
        });
    }
    for n in &m.notes {
        out.push(Finding {
            level: Level::Note,
            code: "plugin-note".into(),
            text: n.clone(),
            facts: Vec::new(),
        });
    }
    out.sort_by_key(|f| f.level != Level::Warning);
    out
}

/// The parts list and the checks of a model: those of the host when the
/// model has plugins, else those of the core report.
pub fn list_and_checks(r: &PluginReport) -> (PartsList, Vec<Finding>) {
    if has_plugins(&r.host) && r.report.marked {
        let mut list = merged_list(&r.host);
        list.notes = r.report.list.notes.clone();
        (list, merged_checks(&r.host))
    } else {
        (r.report.list.clone(), r.report.checks.clone())
    }
}
