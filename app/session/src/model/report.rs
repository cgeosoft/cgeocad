//! The parts list, the checks and the units of a model file, for the
//! command line (`cgeocad parts-list`, `cgeocad checks`) and for the window.

use crate::marked::{PartsList, checks, parts_list};
use crate::tree::{Built, Tree, build_marked, needs_sizes, no_sizes, read_tree};
use crate::units;
use anyhow::Result;
use cgeocad_model_tree::{Bounds, Finding, Model, Reading};
use cgeocad_openscad::Config;
use cgeocad_openscad::library::set_model_defines;
use cgeocad_params::definition::Definition;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The tree of a model with the unit values of its definition, and the
/// `-D` arguments of the values (`$cgeocad_values`, `$cgeocad_settings`).
pub struct ValuedTree {
    pub tree: Tree,
    /// The `-D` arguments of the units and the settings, after the check
    /// against the units of the tree. `valued_tree` sets them for each
    /// OpenSCAD run of the model (`cgeocad_openscad::library::set_model_defines`).
    pub defines: Vec<String>,
    /// Notes about the values that are not used.
    pub notes: Vec<Finding>,
}

/// Sets the `-D` arguments of the unit values and the settings of `def`
/// for each OpenSCAD run of `file`, without a check against the units of
/// the model. Gives the arguments.
pub fn register_values(file: &Path, def: &Definition) -> Vec<String> {
    let (d, _) = units::defines(def, None);
    set_model_defines(file, d.clone());
    d
}

/// Writes and reads the tree of `file`. `params` are the `-D` arguments of
/// the parameters. The unit values of `def` are checked against the units
/// of the tree. When a value is not used, the tree is written again without
/// it. Each later OpenSCAD run of `file` gets the checked values.
pub fn valued_tree(
    cfg: &Config,
    file: &Path,
    params: &[String],
    def: &Definition,
    cancel: &Arc<AtomicBool>,
) -> Result<ValuedTree> {
    let first = register_values(file, def);
    let tree = read_tree(cfg, file, params, cancel)?;
    let Reading::Marked(model) = &tree.reading else {
        return Ok(ValuedTree {
            tree,
            defines: first,
            notes: Vec::new(),
        });
    };
    let (defines, notes) = units::defines(def, Some(&model.units));
    let tree = if defines == first {
        tree
    } else {
        set_model_defines(file, defines.clone());
        read_tree(cfg, file, params, cancel)?
    };
    Ok(ValuedTree {
        tree,
        defines,
        notes,
    })
}

/// What CgeoCAD knows about the marks of a model.
pub struct Report {
    /// The model of the tree. Empty for a model without marks.
    pub model: Model,
    /// True when the tree has marks.
    pub marked: bool,
    pub sizes: Vec<Option<Bounds>>,
    pub list: PartsList,
    pub checks: Vec<Finding>,
    /// The `-D` arguments of the units and the settings.
    pub defines: Vec<String>,
}

impl Report {
    /// The report of a built model.
    pub fn of_built(built: &Built, defines: Vec<String>, notes: &[Finding]) -> Report {
        Report::new(built.model.clone(), built.sizes.clone(), defines, notes)
    }

    /// The report of a model, with the sizes of its facts.
    pub fn new(
        model: Model,
        sizes: Vec<Option<Bounds>>,
        defines: Vec<String>,
        notes: &[Finding],
    ) -> Report {
        let list = parts_list(&model, &sizes);
        let checks = checks(&model, &list, notes);
        Report {
            model,
            marked: true,
            sizes,
            list,
            checks,
            defines,
        }
    }

    /// Adds findings of plugins to the checks, for example the findings of the mesh steps.
    pub fn add_findings(&mut self, list: &[cgeocad_plugin_host::api::Finding]) {
        self.checks.extend(list.iter().map(host_finding));
    }

    /// The report of a tree without marks: only the findings of the reader.
    pub fn no_marks(findings: Vec<Finding>, defines: Vec<String>) -> Report {
        Report {
            model: Model::default(),
            marked: false,
            sizes: Vec::new(),
            list: PartsList::default(),
            checks: findings,
            defines,
        }
    }
}

/// Converts a plugin-host finding into a model-tree finding.
pub(crate) fn host_finding(f: &cgeocad_plugin_host::api::Finding) -> Finding {
    Finding {
        level: match f.level {
            cgeocad_plugin_host::api::Level::Warning => cgeocad_model_tree::Level::Warning,
            cgeocad_plugin_host::api::Level::Note => cgeocad_model_tree::Level::Note,
        },
        code: f.code.clone(),
        text: f.text.clone(),
        facts: f.facts.clone(),
    }
}

/// The report of a model file. The parts build only when a part mark has
/// no size, because the parts list then needs the size of its geometry.
pub fn report(
    cfg: &Config,
    file: &Path,
    params: &[String],
    def: &Definition,
    cancel: &Arc<AtomicBool>,
) -> Result<Report> {
    let v = valued_tree(cfg, file, params, def, cancel)?;
    match v.tree.reading {
        Reading::NoMarks { findings } => Ok(Report::no_marks(findings, v.defines)),
        Reading::Marked(model) => {
            if needs_sizes(&model) {
                let cache = crate::tree::cache_folder();
                let built = build_marked(cfg, model, cache.as_deref(), cancel)?;
                Ok(Report::of_built(&built, v.defines, &v.notes))
            } else {
                let sizes = no_sizes(&model);
                Ok(Report::new(model, sizes, v.defines, &v.notes))
            }
        }
    }
}
