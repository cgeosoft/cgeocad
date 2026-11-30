//! The final values of the visible objects of a scene, and the merge of
//! layers of values and settings.
//!
//! Values of an object, from the highest priority to the lowest:
//!
//! 1. The values of the scene for the object.
//! 2. The values of the object.
//! 3. The values of the parameter set of the object (the data of the model in `models`).
//! 4. The defaults in the `.scad` code.
//!
//! Plugin settings, from the highest priority to the lowest: the project
//! object, the project, the data of the model, the user settings, the default of
//! the plugin.
//!
//! Unit values: the project object, then the data of the model, then the
//! defaults in the code.
//!
//! This crate knows only the project file. `Visible` holds the merge of
//! the layers that are in the project. The caller adds the other layers
//! with `merge_values` and `merge_nested`, or with `SettingLayers`.

use crate::model::*;
use crate::place::{Mat4, Place};
use serde_json::{Map, Value as Json};

/// One visible object of a scene, with its final values.
#[derive(Debug, Clone, PartialEq)]
pub struct Visible {
    /// The object id.
    pub id: String,
    /// The name that the window shows.
    pub label: String,
    /// The geometry.
    pub source: Source,
    /// The parameter set of the model definition.
    pub set: Option<String>,
    /// The values of the scene over the values of the object.
    pub values: Values,
    /// The unit values of the object.
    pub units: Nested,
    /// The settings of the object over the settings of the project.
    pub settings: Nested,
    /// The mesh steps of the object.
    pub steps: Vec<Step>,
    /// The material name and the material. `None` when the object has no
    /// material or when the project has no material with that name.
    pub material: Option<(String, Material)>,
    /// The place.
    pub place: Place,
    /// The matrix of the place (mm, z up).
    pub matrix: Mat4,
}

/// Merges flat layers of values. The first layer has the highest priority:
/// a key takes its value from the first layer that has it. The order of
/// keys is the order in which they first occur, from the lowest layer up.
pub fn merge_values(layers: &[&Values]) -> Values {
    let mut out = Map::new();
    for layer in layers.iter().rev() {
        for (k, v) in layer.iter() {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// Merges layers of maps of maps, such as plugin settings or unit values.
/// The first layer has the highest priority. Each inner key takes its value
/// from the first layer that has it.
pub fn merge_nested(layers: &[&Nested]) -> Nested {
    let mut out: Nested = Map::new();
    for layer in layers.iter().rev() {
        for (k, v) in layer.iter() {
            match (out.get_mut(k), v) {
                (Some(Json::Object(dst)), Json::Object(src)) => {
                    for (ik, iv) in src {
                        dst.insert(ik.clone(), iv.clone());
                    }
                }
                _ => {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
    }
    out
}

/// The five layers of plugin settings, in the order of their priority.
#[derive(Debug, Clone, Copy)]
pub struct SettingLayers<'a> {
    /// The settings of the project object.
    pub object: &'a Nested,
    /// The settings of the project.
    pub project: &'a Nested,
    /// The settings in the data of the model.
    pub model: &'a Nested,
    /// The settings of the user.
    pub user: &'a Nested,
    /// The defaults of the plugins.
    pub plugin_default: &'a Nested,
}

impl SettingLayers<'_> {
    /// The merged settings: plugin id to settings.
    pub fn merge(&self) -> Nested {
        merge_nested(&[
            self.object,
            self.project,
            self.model,
            self.user,
            self.plugin_default,
        ])
    }
}

/// The visible objects of the scene `scene`, in the order of its `show`
/// list. An id in `show` that is not an object is skipped. Returns an error
/// text when the project has no such scene.
pub fn scene_objects(project: &Project, scene: &str) -> Result<Vec<Visible>, String> {
    let Some(s) = project.scene(scene) else {
        return Err(format!("no scene `{scene}`"));
    };
    let empty = Map::new();
    Ok(s.show
        .iter()
        .filter_map(|id| project.object(id))
        .map(|o| {
            let scene_values = match s.values.get(&o.id) {
                Some(Json::Object(m)) => m,
                _ => &empty,
            };
            Visible {
                id: o.id.clone(),
                label: o.label().to_string(),
                source: o.source.clone(),
                set: o.set.clone(),
                values: merge_values(&[scene_values, &o.values]),
                units: o.units.clone(),
                settings: merge_nested(&[&o.settings, &project.settings]),
                steps: o.steps.clone(),
                material: o
                    .material
                    .as_ref()
                    .and_then(|m| project.material(m).map(|mat| (m.clone(), mat.clone()))),
                place: o.place,
                matrix: o.place.matrix(),
            }
        })
        .collect())
}

/// The visible objects of all objects of the project, as if one scene
/// showed them all. For a project without scenes.
pub fn all_objects(project: &Project) -> Vec<Visible> {
    let mut p = project.clone();
    let ids: Vec<&str> = project.objects.iter().map(|o| o.id.as_str()).collect();
    p.scenes = vec![Scene::new("all", &ids)];
    scene_objects(&p, "all").unwrap_or_default()
}

/// The id of the scene of a single model project.
pub const SINGLE_SCENE: &str = "main";

/// The project in memory of the single model mode: one `scad` object at
/// the origin and one scene that shows it. The title and the object id come
/// from the file name. `scad_path` is used as it is.
pub fn single_model(scad_path: &str) -> Project {
    let name = scad_path.rsplit(['/', '\\']).next().unwrap_or(scad_path);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    let id = id_from_name(stem);
    Project {
        title: (!stem.is_empty()).then(|| stem.to_string()),
        objects: vec![Object::new(
            &id,
            Source::Scad {
                file: scad_path.to_string(),
            },
        )],
        scenes: vec![Scene::new(SINGLE_SCENE, &[&id])],
        ..Project::default()
    }
}
