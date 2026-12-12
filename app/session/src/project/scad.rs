//! The build of one `scad` object of a project, and its OpenSCAD inputs: the `-D`
//! arguments of its parameters (set, then values), and the model definition
//! with the unit values and the plugin settings of the object.
//!
//! The arguments go to each OpenSCAD run of the object itself. They are not
//! kept per model file (`cgeocad_openscad::library::set_model_defines`), so two
//! objects of one `.scad` file can have different values.

use crate::plugins::ShapeMeshes;
use crate::project_build::{ObjectBuild, ShapeCopy, bounds};
use crate::report::Report;
use crate::tree::read_tree;
use crate::units;
use anyhow::{Context, Result, bail};
use cgeocad_geom::mesh::Mesh;
use cgeocad_geom::ops::transformed;
use cgeocad_model_tree::{Finding, Level, Reading, fact_sizes};
use cgeocad_openscad::Config;
use cgeocad_openscad::shapes::build_shapes;
use cgeocad_params::definition::{Definition, KeyValues, parse_entry};
use cgeocad_params::params;
use cgeocad_plugin_host::facts_from_model;
use cgeocad_scene::Step;
use cgeocad_scene::resolve::Visible;
use glam::Mat4;
use serde_json::{Map, Value as Json};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The inputs of one build of a `scad` object.
pub struct ScadInputs {
    /// The `-D` arguments of the parameters that differ from the defaults.
    pub params: Vec<String>,
    /// The model definition with the units and settings of the object.
    pub def: Definition,
    /// The `-D` arguments of the units and the settings, before the check
    /// against the units of the tree.
    pub first: Vec<String>,
    /// Notes about values that are not used.
    pub notes: Vec<Finding>,
    /// The values of all parameters, for the expressions of the mesh steps.
    pub values: Map<String, Json>,
}

fn note(text: String) -> Finding {
    Finding {
        level: Level::Note,
        code: "object-value".into(),
        text,
        facts: Vec::new(),
    }
}

/// Sets `key` of the entry `id` in a list of key values.
fn set_key(list: &mut Vec<KeyValues>, id: &str, key: &str, v: Json) {
    let at = match list.iter().position(|u| u.id == id) {
        Some(i) => i,
        None => {
            list.push(KeyValues {
                id: id.to_string(),
                values: Vec::new(),
            });
            list.len() - 1
        }
    };
    let e = &mut list[at];
    match e.values.iter_mut().find(|(k, _)| k == key) {
        Some((_, old)) => *old = v,
        None => e.values.push((key.to_string(), v)),
    }
}

/// Puts the maps of `layer` (id to a map of values) over `list`.
fn overlay(list: &mut Vec<KeyValues>, layer: &cgeocad_scene::Nested) {
    for (id, map) in layer {
        if let Json::Object(m) = map {
            for (k, v) in m {
                set_key(list, id, k, v.clone());
            }
        }
    }
}

/// The inputs of the object `v`, whose `.scad` file is `file`. `entry` is
/// the entry of the file in `models` of the project.
pub fn scad_inputs(v: &Visible, file: &Path, entry: &Map<String, Json>) -> Result<ScadInputs> {
    let src =
        std::fs::read_to_string(file).with_context(|| format!("cannot read {}", file.display()))?;
    let mut list = params::parse(&src);
    let mut notes = Vec::new();
    let mut def = parse_entry(entry);
    for w in &def.warnings {
        notes.push(note(format!(
            "models, {}: {w}",
            v.source.file().unwrap_or_default()
        )));
    }
    if let Some(name) = &v.set {
        match def.set(name) {
            Some(set) => {
                for k in cgeocad_params::presets::apply_set(set, &mut list) {
                    notes.push(note(format!(
                        "the set `{name}` has a value `{k}` that is not used"
                    )));
                }
            }
            None => notes.push(note(format!("the model has no set `{name}`"))),
        }
    }
    for (key, value) in &v.values {
        let Some(p) = list.iter_mut().find(|p| p.name == *key) else {
            notes.push(note(format!("the model has no parameter `{key}`")));
            continue;
        };
        match params::from_json(p, value) {
            Ok(x) => p.value = x,
            Err(e) => notes.push(note(format!("the value of `{key}` is not used: {e}"))),
        }
    }
    overlay(&mut def.units, &v.units);
    overlay(&mut def.settings, &v.settings);
    let (first, _) = units::defines(&def, None);
    Ok(ScadInputs {
        params: params::defines(&list),
        values: crate::steps::values_of(&list),
        def,
        first,
        notes,
    })
}

/// Builds a `scad` object from its inputs, and runs its mesh steps (see [`crate::steps`]). An object with steps
/// that run is one plain mesh.
pub(crate) fn build_scad(
    cfg: &Config,
    id: &str,
    file: &Path,
    inputs: ScadInputs,
    steps: &[Step],
    shape_cache: Option<&Path>,
    cancel: &Arc<AtomicBool>,
) -> Result<ObjectBuild> {
    let values = inputs.values.clone();
    let def = inputs.def.clone();
    let mut b = build_parts(cfg, id, file, inputs, shape_cache, cancel)?;
    if steps.is_empty() {
        return Ok(b);
    }
    let shapes = ShapeMeshes::default();
    let mut host = crate::steps::host_for(&def, &shapes);
    if !crate::steps::any_active(&host, steps) {
        return Ok(b);
    }
    let union = if b.model.is_none() {
        b.mesh()
    } else {
        cgeocad_openscad::render(cfg, file, &b.defines, cancel)?.mesh
    };
    let facts = match &b.model {
        Some(model) => {
            let pieces: Vec<(Option<u32>, Mesh)> = (b.copies.iter())
                .map(|c| (c.fact, transformed(&b.shapes[c.shape], c.matrix)))
                .collect();
            let map = crate::steps::shape_meshes(model, pieces.iter().map(|(f, m)| (*f, m)));
            *shapes.lock().unwrap_or_else(|e| e.into_inner()) = map;
            facts_from_model(model, Some(&b.sizes), id)
        }
        None => Vec::new(),
    };
    let stepped = crate::steps::apply(&mut host, &union, steps, &facts, &values);
    if let Some(r) = b.report.as_mut() {
        r.add_findings(&stepped.findings());
    }
    let mut plain = ObjectBuild::plain(id, stepped.mesh);
    plain.model = b.model.take();
    plain.sizes = std::mem::take(&mut b.sizes);
    plain.report = b.report.take();
    plain.defines = std::mem::take(&mut b.defines);
    Ok(plain)
}

/// Builds a `scad` object from its inputs: the shapes and copies of a model with marks, else one mesh.
fn build_parts(
    cfg: &Config,
    id: &str,
    file: &Path,
    inputs: ScadInputs,
    shape_cache: Option<&Path>,
    cancel: &Arc<AtomicBool>,
) -> Result<ObjectBuild> {
    let args = |d: &[String]| -> Vec<String> { inputs.params.iter().chain(d).cloned().collect() };
    let tree = read_tree(cfg, file, &args(&inputs.first), cancel)?;
    let (model, defines, mut notes) = match tree.reading {
        Reading::NoMarks { findings } => {
            let all = args(&inputs.first);
            let out = cgeocad_openscad::render(cfg, file, &all, cancel)?;
            let mut b = ObjectBuild::plain(id, out.mesh);
            let mut notes = inputs.notes;
            notes.extend(findings);
            b.report = Some(Report::no_marks(notes, inputs.first.clone()));
            b.defines = all;
            return Ok(b);
        }
        Reading::Marked(model) => {
            let (checked, mut notes) = crate::units::defines(&inputs.def, Some(&model.units));
            let model = if checked == inputs.first {
                model
            } else {
                match read_tree(cfg, file, &args(&checked), cancel)?.reading {
                    Reading::Marked(m) => m,
                    Reading::NoMarks { .. } => {
                        bail!("the model lost its marks with the checked unit values")
                    }
                }
            };
            notes.splice(0..0, inputs.notes.iter().cloned());
            (model, checked, notes)
        }
    };
    let mut texts: Vec<&str> = model.shapes.iter().map(|s| s.text.as_str()).collect();
    if let Some(rest) = &model.rest {
        texts.push(rest);
    }
    let (meshes, _) =
        build_shapes(cfg, &texts, shape_cache, cancel).context("the parts of the tree")?;
    let sizes = fact_sizes(&model, &|i| meshes.get(i)?.as_ref().and_then(bounds));
    let mut shapes = Vec::new();
    let mut index: Vec<Option<usize>> = Vec::new();
    for m in &meshes {
        index.push(m.as_ref().map(|m| {
            shapes.push(Arc::new(m.clone()));
            shapes.len() - 1
        }));
    }
    let mut copies = Vec::new();
    for c in &model.copies {
        if let Some(Some(s)) = index.get(c.shape) {
            let color = c.fact.and_then(|f| model.facts.get(f as usize)?.color);
            copies.push(ShapeCopy {
                shape: *s,
                matrix: crate::tree::matrix(&c.matrix),
                fact: c.fact,
                color,
            });
        }
    }
    if model.rest.is_some()
        && let Some(Some(s)) = index.last()
    {
        copies.push(ShapeCopy {
            shape: *s,
            matrix: Mat4::IDENTITY,
            fact: None,
            color: None,
        });
    }
    notes.dedup();
    let report = Report::new(model.clone(), sizes.clone(), defines.clone(), &notes);
    Ok(ObjectBuild {
        object: id.to_string(),
        shapes,
        copies,
        model: Some(model),
        sizes,
        report: Some(report),
        defines: args(&defines),
    })
}
