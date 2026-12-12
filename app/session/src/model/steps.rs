//! The mesh steps of an object (`steps` in the project file): after the build, each plugin with `reshape`
//! changes the mesh with its steps, in the order of the list. The window, the scene of the project and the
//! command line call [`apply`].
//!
//! - Only the steps of the plugins that the model includes run. The other steps stay in the file, and the
//!   window asks the user to include their plugin (see `ProjectSession::plugin_needs`).
//! - One `reshape` call runs each group of steps of one plugin that follow each other.
//! - A failure or a fault of a plugin gives a finding, and the mesh stays as it was before that call.

use crate::plugins::{ShapeMeshes, included, layers, new_host, user_settings};
use cgeocad_geom::mesh::Mesh;
use cgeocad_geom::ops::transformed;
use cgeocad_model_tree::Model;
use cgeocad_params::definition::Definition;
use cgeocad_params::params::{Param, Value as ParamValue};
use cgeocad_plugin_host::api::{Fact, Finding, Level, Mesh as ApiMesh};
use cgeocad_plugin_host::{PluginHost, StepState};
use cgeocad_scene::Step;
use glam::Vec3;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// The result of the steps of one object.
#[derive(Clone, Debug, Default)]
pub struct Stepped {
    /// The mesh after the steps.
    pub mesh: Mesh,
    /// `true` when a plugin changed the mesh.
    pub ran: bool,
    /// The findings and the report of each plugin, by plugin id.
    pub results: Vec<(String, Vec<Finding>, Value)>,
}

impl Stepped {
    /// The state of the steps for the panels of the plugins.
    pub fn state(&self, steps: &[Step]) -> StepState {
        StepState {
            steps: steps_json(steps),
            results: self.results.clone(),
        }
    }

    /// All findings of the steps.
    pub fn findings(&self) -> Vec<Finding> {
        self.results.iter().flat_map(|r| r.1.clone()).collect()
    }
}

/// The steps as JSON objects with the keys `plugin`, `name`, `off` and the keys of the plugin.
pub fn steps_json(steps: &[Step]) -> Vec<Value> {
    steps.iter().map(Step::to_json).collect()
}

/// A text that changes when a step changes, for the keys of the build caches.
pub fn key(steps: &[Step]) -> String {
    serde_json::to_string(&steps_json(steps)).unwrap_or_default()
}

/// A host for the steps of a model with the definition `def`: the builtin and the installed plugins, the
/// included plugins and their settings, and `shape_mesh` from `shapes`. It does not change the library path, so
/// a job thread can make one.
pub fn host_for(def: &Definition, shapes: &ShapeMeshes) -> PluginHost {
    let mut host = new_host(shapes);
    host.set_included(included(def));
    let user = user_settings();
    for id in host.active() {
        host.set_layers(&id, layers(def, &user, &id));
    }
    host
}

/// `true` when a step that is not off has a plugin that the host includes and that changes meshes. An object
/// with all its steps off builds as an object without steps, with its parts.
pub fn any_active(host: &PluginHost, steps: &[Step]) -> bool {
    steps.iter().any(|s| !s.off && host.reshapes(&s.plugin))
}

/// The mesh of the contract.
pub fn to_api(m: &Mesh) -> ApiMesh {
    ApiMesh {
        positions: m.vertices.iter().flat_map(|v| v.to_array()).collect(),
        triangles: m.triangles.iter().flatten().copied().collect(),
    }
}

/// The mesh of an answer of the contract. Triangles with a point that is not in the mesh are left out.
pub fn from_api(m: &ApiMesh) -> Mesh {
    let vertices: Vec<Vec3> = (m.positions.as_chunks::<3>().0.iter())
        .map(|p| Vec3::from_array(*p))
        .collect();
    let n = vertices.len() as u32;
    let triangles = (m.triangles.as_chunks::<3>().0.iter())
        .filter(|t| t.iter().all(|&v| v < n))
        .copied()
        .collect();
    Mesh {
        vertices,
        triangles,
    }
}

/// The values of the parameters for the expressions of the steps: name to number, true or false, text or list.
pub fn values_of(params: &[Param]) -> Map<String, Value> {
    params
        .iter()
        .map(|p| {
            let v = match &p.value {
                ParamValue::Num(n) => json!(n),
                ParamValue::Bool(b) => json!(b),
                ParamValue::Str(s) => json!(s),
                ParamValue::Vec(v) => json!(v),
            };
            (p.name.clone(), v)
        })
        .collect()
}

/// The meshes of the shapes of a build in the frame of their marks, by shape hash, for `shape_mesh`. `pieces`
/// gives the fact and the mesh in the frame of the object of each copy.
pub fn shape_meshes<'a>(
    model: &Model,
    pieces: impl IntoIterator<Item = (Option<u32>, &'a Mesh)>,
) -> HashMap<String, Mesh> {
    let mut out = HashMap::new();
    for (fact, mesh) in pieces {
        let Some(f) = fact.and_then(|f| model.facts.get(f as usize)) else {
            continue;
        };
        if f.shape.is_empty() || out.contains_key(&f.shape) {
            continue;
        }
        let m = crate::tree::matrix(&f.matrix);
        if m.determinant().abs() < 1e-9 {
            continue;
        }
        out.insert(f.shape.clone(), transformed(mesh, m.inverse()));
    }
    out
}

fn failed(plugin: &str, text: String) -> Finding {
    Finding {
        level: Level::Warning,
        code: "steps-failed".into(),
        text: format!(
            "The plugin {plugin} did not run its steps: {text} The steps do not change the mesh."
        ),
        facts: Vec::new(),
    }
}

fn add_result(
    out: &mut Vec<(String, Vec<Finding>, Value)>,
    plugin: &str,
    f: Vec<Finding>,
    report: Value,
) {
    match out.iter_mut().find(|r| r.0 == plugin) {
        Some(r) => {
            r.1.extend(f);
            let more = report
                .get("steps")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            match r.2.get_mut("steps").and_then(Value::as_array_mut) {
                Some(list) => list.extend(more),
                None => r.2 = report,
            }
        }
        None => out.push((plugin.to_string(), f, report)),
    }
}

/// Runs the steps on the mesh of an object. `facts` are the facts of the object and `values` its parameters.
pub fn apply(
    host: &mut PluginHost,
    mesh: &Mesh,
    steps: &[Step],
    facts: &[Fact],
    values: &Map<String, Value>,
) -> Stepped {
    let mut out = Stepped::default();
    let mut current: Option<ApiMesh> = None;
    let mut i = 0;
    while i < steps.len() {
        let plugin = steps[i].plugin.clone();
        let mut j = i;
        while j < steps.len() && steps[j].plugin == plugin {
            j += 1;
        }
        if host.reshapes(&plugin) {
            let list: Vec<Value> = (i..j)
                .map(|k| {
                    let mut v = steps[k].to_json();
                    v["index"] = json!(k);
                    v
                })
                .collect();
            let input = json!({ "steps": list, "facts": facts, "values": values });
            let before = current.take().unwrap_or_else(|| to_api(mesh));
            match host.reshape(&plugin, &before, &input) {
                Ok(r) => {
                    current = Some(r.mesh);
                    out.ran = true;
                    add_result(&mut out.results, &plugin, r.findings, r.report);
                }
                Err(e) => {
                    current = Some(before);
                    add_result(
                        &mut out.results,
                        &plugin,
                        vec![failed(&plugin, e.to_string())],
                        Value::Null,
                    );
                }
            }
        }
        i = j;
    }
    out.mesh = match (&current, out.ran) {
        (Some(m), true) => from_api(m),
        _ => mesh.clone(),
    };
    out
}
