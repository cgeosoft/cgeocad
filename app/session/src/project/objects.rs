//! Add, change, place and remove the objects of a project. Each change is
//! one undo step. The window, its MCP tools and `cgeocad project add` call
//! these functions.

use crate::project::ProjectSession;
use anyhow::{Context, Result, bail};
use cgeocad_params::definition::parse_entry;
use cgeocad_params::params;
use cgeocad_scene::ops::Op;
use cgeocad_scene::{Object, Place, Source, Step, Values};
use serde_json::{Value as Json, json};
use std::path::Path;

/// A change of the data of an object (`change_object`). `None` keeps a
/// field. For the name, the set and the material, `Some(None)` removes it.
#[derive(Clone, Debug, Default)]
pub struct ObjectChange {
    pub name: Option<Option<String>>,
    pub set: Option<Option<String>>,
    pub material: Option<Option<String>>,
    /// The parameter values to set. `null` removes a value, so that the set
    /// or the default of the model wins.
    pub values: Values,
}

impl ProjectSession {
    /// The source of an object for the file `path`: a `scad` object for a
    /// `.scad` file, a `mesh` object for an `.stl` or `.3mf` file. The path
    /// in the project is relative to the project file (`relative_path`).
    /// A temporary project is in the settings folder, so its paths are
    /// absolute (`cgeocad_store::temp_projects::key`).
    pub fn source_for(&self, path: &Path) -> Result<Source> {
        if !path.is_file() {
            bail!("{} is not a file", path.display());
        }
        let file = if self.is_temp() {
            cgeocad_store::temp_projects::key(path)
        } else {
            self.relative_path(path)
        };
        let ext = (path.extension())
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        Ok(match ext.as_str() {
            "scad" => Source::Scad { file },
            "stl" | "3mf" => Source::Mesh { file },
            _ => bail!(
                "{}: an object needs a .scad, .stl or .3mf file",
                path.display()
            ),
        })
    }

    /// Adds `object` at the end of the list and shows it in the active
    /// scene. An empty id gets a unique id from the name, else from the
    /// file name, else from the type. Gives the id.
    ///
    /// A `scad` object of a file that the project has no data for gets the
    /// data of that file from its temporary project, else from a project
    /// in its folder that lists it (`cgeocad_store::temp_projects::find`).
    /// Thus the sets that the user saved for a model that was open alone
    /// stay.
    pub fn add_object(&mut self, mut object: Object) -> Result<String> {
        if object.id.is_empty() {
            let base = match (&object.name, object.source.file()) {
                (Some(n), _) => n.clone(),
                (None, Some(f)) => (Path::new(f).file_stem())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                (None, None) => object.source.type_name().to_string(),
            };
            object.id = self.project().new_object_id(&base);
        }
        let id = object.id.clone();
        let mut ops = Vec::new();
        if let Source::Scad { file } = &object.source
            && self.project().model(file).is_none()
        {
            let entry = cgeocad_store::temp_projects::find(&self.path_of(file))
                .and_then(|place| cgeocad_store::definition::entry(&place).ok().flatten());
            if let Some(entry) = entry {
                ops.push(Op::SetModel {
                    file: file.clone(),
                    entry: Some(Json::Object(entry)),
                    index: None,
                });
            }
        }
        ops.push(Op::AddObject {
            index: None,
            object: Box::new(object),
        });
        if let Some(scene) = self.project().scene(self.scene_id()) {
            let mut show = scene.show.clone();
            show.push(id.clone());
            ops.push(Op::SetSceneShow {
                id: scene.id.clone(),
                show,
            });
        }
        self.apply(Op::Batch(ops))?;
        Ok(id)
    }

    /// Removes the object `id` from the project and from its scenes. The
    /// data of its model stays in `models`, for the other objects of the
    /// same file and for undo.
    pub fn remove_object(&mut self, id: &str) -> Result<()> {
        self.apply(Op::RemoveObject { id: id.to_string() })
    }

    /// Changes the name, the set, the material or the values of the object
    /// `id` as one undo step. The set must be in the data of the model, and
    /// each value must fit a parameter of the `.scad` file. A `mesh` or
    /// `box` object has no set and no values.
    pub fn change_object(&mut self, id: &str, c: ObjectChange) -> Result<()> {
        let o = (self.project.object(id).cloned())
            .with_context(|| format!("the project has no object `{id}`"))?;
        let scad = match &o.source {
            Source::Scad { file } => Some(file.clone()),
            _ => None,
        };
        if scad.is_none() && (c.set.as_ref().is_some_and(Option::is_some) || !c.values.is_empty()) {
            bail!(
                "the object `{id}` is a {} object: it has no set and no values",
                o.source.type_name()
            );
        }
        let mut ops = Vec::new();
        if let Some(name) = c.name {
            ops.push(Op::RenameObject {
                id: id.into(),
                name,
            });
        }
        if let Some(set) = c.set {
            if let (Some(name), Some(file)) = (&set, &scad) {
                let entry = self.project.model(file).cloned().unwrap_or_default();
                if parse_entry(&entry).set(name).is_none() {
                    bail!("the model {file} has no set `{name}`");
                }
            }
            ops.push(Op::SetObjectSet { id: id.into(), set });
        }
        if let Some(material) = c.material {
            ops.push(Op::SetObjectMaterial {
                id: id.into(),
                material,
            });
        }
        if let (false, Some(file)) = (c.values.is_empty(), &scad) {
            let path = self.path_of(file);
            let src = std::fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            let list = params::parse(&src);
            for (key, value) in &c.values {
                if !value.is_null() {
                    let p = (list.iter().find(|p| p.name == *key))
                        .with_context(|| format!("the model {file} has no parameter `{key}`"))?;
                    params::from_json(p, value)
                        .map_err(|e| anyhow::anyhow!("the value of `{key}`: {e}"))?;
                }
                ops.push(Op::SetValue {
                    id: id.into(),
                    key: key.clone(),
                    value: (!value.is_null()).then(|| value.clone()),
                });
            }
        }
        if ops.is_empty() {
            return Ok(());
        }
        self.apply(Op::Batch(ops))
    }

    /// Sets the mesh steps of the object `id` as one undo step. Only a `scad` object runs steps.
    pub fn set_steps(&mut self, id: &str, steps: Vec<Step>) -> Result<()> {
        let o = (self.project.object(id))
            .with_context(|| format!("the project has no object `{id}`"))?;
        if !matches!(o.source, Source::Scad { .. }) {
            bail!(
                "the object `{id}` is a {} object: only an OpenSCAD object has steps",
                o.source.type_name()
            );
        }
        if o.steps == steps {
            return Ok(());
        }
        self.apply(Op::SetSteps {
            id: id.into(),
            steps,
        })
    }

    /// Moves or turns the object `id`: `at` in mm, `turn` in degrees about
    /// x, then y, then z. `None` keeps a field. Gives the new place.
    pub fn place_object(
        &mut self,
        id: &str,
        at: Option<[f64; 3]>,
        turn: Option<[f64; 3]>,
    ) -> Result<Place> {
        let o = (self.project.object(id))
            .with_context(|| format!("the project has no object `{id}`"))?;
        let mut place = o.place;
        if let Some(a) = at {
            place.at = a;
        }
        if let Some(t) = turn {
            place.turn = t;
        }
        if place != o.place {
            self.apply(Op::SetPlace {
                id: id.into(),
                place,
            })?;
        }
        Ok(place)
    }

    /// Moves or turns the object `id` as `place_object` does, with an undo
    /// step that can take more changes. With `join`, the change becomes a
    /// part of the last step when that step is open (`apply_joined`). The
    /// window joins the changes of one place while a number field moves.
    pub fn place_object_joined(
        &mut self,
        id: &str,
        at: Option<[f64; 3]>,
        turn: Option<[f64; 3]>,
        join: bool,
    ) -> Result<Place> {
        let o = (self.project.object(id))
            .with_context(|| format!("the project has no object `{id}`"))?;
        let mut place = o.place;
        if let Some(a) = at {
            place.at = a;
        }
        if let Some(t) = turn {
            place.turn = t;
        }
        if place != o.place {
            self.apply_joined(
                Op::SetPlace {
                    id: id.into(),
                    place,
                },
                join,
            )?;
        }
        Ok(place)
    }

    /// The objects and the scenes as JSON, for MCP: the active scene, the
    /// scenes with the objects that they show, and for each object its id,
    /// name, type, file or size, set, values, material, place and whether
    /// the active scene shows it.
    pub fn objects_json(&self) -> Json {
        let shown: Vec<String> = self.objects().into_iter().map(|v| v.id).collect();
        let objects: Vec<Json> = (self.project.objects.iter())
            .map(|o| {
                let mut v = json!({
                    "id": o.id,
                    "name": o.label(),
                    "type": o.source.type_name(),
                    "set": o.set,
                    "values": o.values,
                    "material": o.material,
                    "place": { "at": o.place.at, "turn": o.place.turn },
                    "shown": shown.contains(&o.id),
                });
                match &o.source {
                    Source::Box { size } => v["size"] = json!(size),
                    s => v["file"] = json!(s.file()),
                }
                if !o.units.is_empty() {
                    v["units"] = Json::Object(o.units.clone());
                }
                if !o.settings.is_empty() {
                    v["settings"] = Json::Object(o.settings.clone());
                }
                if !o.steps.is_empty() {
                    let list: Vec<Json> = (o.steps.iter())
                        .map(|s| json!({ "plugin": s.plugin, "name": s.name, "off": s.off }))
                        .collect();
                    v["steps"] = json!(list);
                }
                v
            })
            .collect();
        let scenes: Vec<Json> = (self.project.scenes.iter())
            .map(|s| {
                json!({
                    "id": s.id,
                    "name": s.name.clone().unwrap_or_else(|| s.id.clone()),
                    "show": s.show,
                    "values": s.values,
                })
            })
            .collect();
        json!({
            "title": self.project.title,
            "scene": self.scene_id(),
            "scenes": scenes,
            "objects": objects,
        })
    }
}
