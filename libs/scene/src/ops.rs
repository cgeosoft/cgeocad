//! Changes of a project as pure functions.
//!
//! `Op::apply` returns a new project and the inverse change. Apply the
//! inverse to the new project to get the old project again. A session keeps
//! the inverses on an undo stack.
//!
//! ```
//! use cgeocad_scene::{Object, Project, Source, ops::Op};
//! let p = Project::default();
//! let object = Box::new(Object::new("", Source::Box { size: [1.0; 3] }));
//! let add = Op::AddObject { index: None, object };
//! let (p2, undo) = add.apply(&p).unwrap();
//! assert_eq!(p2.objects.len(), 1);
//! let (p3, _) = undo.apply(&p2).unwrap();
//! assert_eq!(p3, p);
//! ```

use crate::model::*;
use crate::place::Place;
use crate::version::VersionReq;
use serde_json::{Map, Value as Json};
use std::fmt;

/// A change that cannot be done, for example for an id that does not
/// exist.
#[derive(Debug, Clone, PartialEq)]
pub struct OpError(pub String);

impl fmt::Display for OpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for OpError {}

/// One change of a project. A value of `None` removes the item.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// Adds an object at `index` (`None`: at the end). An empty id gets a
    /// unique id from the name, else from the file name, else from the
    /// type. A given id must be free.
    AddObject {
        /// The position in the list.
        index: Option<usize>,
        /// The object.
        object: Box<Object>,
    },
    /// Removes an object, and removes it from the scenes.
    RemoveObject {
        /// The object id.
        id: String,
    },
    /// Sets the name that the window shows. The id does not change.
    RenameObject {
        /// The object id.
        id: String,
        /// The new name.
        name: Option<String>,
    },
    /// Changes the id of an object, and its id in the scenes.
    ChangeObjectId {
        /// The object id.
        id: String,
        /// The new id. No other object may have it.
        new_id: String,
    },
    /// Moves an object to `index` in the list.
    MoveObject {
        /// The object id.
        id: String,
        /// The new position. A large index moves the object to the end.
        index: usize,
    },
    /// Sets the place of an object.
    SetPlace {
        /// The object id.
        id: String,
        /// The new place.
        place: Place,
    },
    /// Sets one parameter value of an object.
    SetValue {
        /// The object id.
        id: String,
        /// The parameter name.
        key: String,
        /// The value.
        value: Option<Json>,
    },
    /// Sets all parameter values of an object.
    SetValues {
        /// The object id.
        id: String,
        /// The values.
        values: Values,
    },
    /// Sets one value of one unit of an object.
    SetUnitValue {
        /// The object id.
        id: String,
        /// The unit id.
        unit: String,
        /// The field of the unit.
        key: String,
        /// The value.
        value: Option<Json>,
    },
    /// Sets all unit values of an object.
    SetUnits {
        /// The object id.
        id: String,
        /// Unit id to values.
        units: Nested,
    },
    /// Sets all mesh steps of an object.
    SetSteps {
        /// The object id.
        id: String,
        /// The steps in their order.
        steps: Vec<Step>,
    },
    /// Sets the parameter set of an object.
    SetObjectSet {
        /// The object id.
        id: String,
        /// The set name.
        set: Option<String>,
    },
    /// Sets the material of an object. The material must exist.
    SetObjectMaterial {
        /// The object id.
        id: String,
        /// The material name.
        material: Option<String>,
    },
    /// Sets one plugin setting of the project (`object` is `None`) or of
    /// one object.
    SetSetting {
        /// The object id, or `None` for the project.
        object: Option<String>,
        /// The plugin id.
        plugin: String,
        /// The setting.
        key: String,
        /// The value.
        value: Option<Json>,
    },
    /// Sets all plugin settings of the project or of one object.
    SetSettings {
        /// The object id, or `None` for the project.
        object: Option<String>,
        /// Plugin id to settings.
        settings: Nested,
    },
    /// Adds a scene at `index` (`None`: at the end). An empty id gets a
    /// unique id from the name.
    AddScene {
        /// The position in the list.
        index: Option<usize>,
        /// The scene.
        scene: Scene,
    },
    /// Removes a scene.
    RemoveScene {
        /// The scene id.
        id: String,
    },
    /// Replaces the scene with the same id.
    ChangeScene {
        /// The new scene.
        scene: Scene,
    },
    /// Sets the visible objects of a scene. Each id must be an object.
    SetSceneShow {
        /// The scene id.
        id: String,
        /// The object ids.
        show: Vec<String>,
    },
    /// Sets one value of one object in a scene.
    SetSceneValue {
        /// The scene id.
        id: String,
        /// The object id.
        object: String,
        /// The parameter name.
        key: String,
        /// The value.
        value: Option<Json>,
    },
    /// Adds, changes or removes a material. A new material goes to `index`
    /// (`None`: the end). A material that an object uses cannot be removed.
    SetMaterial {
        /// The material name.
        name: String,
        /// The material.
        material: Option<Material>,
        /// The position of a new material.
        index: Option<usize>,
    },
    /// Adds, changes or removes the version range of a plugin.
    SetPlugin {
        /// The plugin id.
        id: String,
        /// The range.
        range: Option<VersionReq>,
        /// The position of a new plugin.
        index: Option<usize>,
    },
    /// Adds a view at `index` (`None`: at the end). The name must be free.
    AddView {
        /// The position in the list.
        index: Option<usize>,
        /// The view.
        view: View,
    },
    /// Removes a view.
    RemoveView {
        /// The view name.
        name: String,
    },
    /// Replaces the view with the name `name`. The new view can have a new
    /// name.
    SetView {
        /// The name of the view to replace.
        name: String,
        /// The new view.
        view: View,
    },
    /// Sets the title of the project.
    SetTitle {
        /// The title.
        title: Option<String>,
    },
    /// Sets or removes the entry of a `.scad` file in `models`: the data
    /// of the model. A new entry goes to `index` (`None`: at the end).
    SetModel {
        /// The key: the path of the `.scad` file as `file` of an object.
        file: String,
        /// The entry.
        entry: Option<Json>,
        /// The position of a new entry.
        index: Option<usize>,
    },
    /// Changes in order. If one change fails, the batch fails.
    Batch(Vec<Op>),
}

fn fail<T>(msg: String) -> Result<T, OpError> {
    Err(OpError(msg))
}

fn obj_mut<'a>(p: &'a mut Project, id: &str) -> Result<&'a mut Object, OpError> {
    match p.objects.iter_mut().find(|o| o.id == id) {
        Some(o) => Ok(o),
        None => fail(format!("no object `{id}`")),
    }
}

fn scene_mut<'a>(p: &'a mut Project, id: &str) -> Result<&'a mut Scene, OpError> {
    match p.scenes.iter_mut().find(|s| s.id == id) {
        Some(s) => Ok(s),
        None => fail(format!("no scene `{id}`")),
    }
}

/// Sets or removes `key` in `map`. A removed key keeps the order of the
/// other keys.
fn put(map: &mut Map<String, Json>, key: &str, value: Option<Json>) {
    match value {
        Some(v) => {
            map.insert(key.to_string(), v);
        }
        None => {
            map.shift_remove(key);
        }
    }
}

fn file_stem(file: &str) -> &str {
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

/// Inserts or replaces an entry of a list of (name, value). Returns the
/// inverse values: the old value and, for a removed entry, its index.
fn set_named<T: Clone>(
    list: &mut Vec<(String, T)>,
    name: &str,
    value: Option<T>,
    index: Option<usize>,
) -> (Option<T>, Option<usize>) {
    let at = list.iter().position(|(n, _)| n == name);
    match (at, value) {
        (Some(i), Some(v)) => (Some(std::mem::replace(&mut list[i].1, v)), None),
        (Some(i), None) => (Some(list.remove(i).1), Some(i)),
        (None, Some(v)) => {
            let i = index.unwrap_or(list.len()).min(list.len());
            list.insert(i, (name.to_string(), v));
            (None, None)
        }
        (None, None) => (None, None),
    }
}

impl Op {
    /// Applies the change to `project`. Returns the new project and the
    /// inverse change.
    pub fn apply(&self, project: &Project) -> Result<(Project, Op), OpError> {
        let mut p = project.clone();
        let inverse = self.apply_mut(&mut p)?;
        Ok((p, inverse))
    }

    fn apply_mut(&self, p: &mut Project) -> Result<Op, OpError> {
        Ok(match self {
            Op::AddObject { index, object } => {
                let mut o = (**object).clone();
                if o.id.is_empty() {
                    let base = match (&o.name, o.source.file()) {
                        (Some(n), _) => n.clone(),
                        (None, Some(f)) => file_stem(f).to_string(),
                        (None, None) => o.source.type_name().to_string(),
                    };
                    o.id = p.new_object_id(&base);
                } else if !is_valid_id(&o.id) {
                    return fail(format!("`{}` is not a correct id", o.id));
                } else if p.object(&o.id).is_some() {
                    return fail(format!("the object id `{}` is used", o.id));
                }
                let i = index.unwrap_or(p.objects.len()).min(p.objects.len());
                let id = o.id.clone();
                p.objects.insert(i, o);
                Op::RemoveObject { id }
            }
            Op::RemoveObject { id } => {
                let Some(i) = p.object_index(id) else {
                    return fail(format!("no object `{id}`"));
                };
                let object = p.objects.remove(i);
                let mut undo = vec![Op::AddObject {
                    index: Some(i),
                    object: Box::new(object),
                }];
                for s in &mut p.scenes {
                    if s.show.contains(id) || s.values.contains_key(id) {
                        undo.push(Op::ChangeScene { scene: s.clone() });
                        s.show.retain(|x| x != id);
                        s.values.shift_remove(id);
                    }
                }
                if undo.len() == 1 {
                    undo.remove(0)
                } else {
                    Op::Batch(undo)
                }
            }
            Op::RenameObject { id, name } => {
                let o = obj_mut(p, id)?;
                let old = std::mem::replace(&mut o.name, name.clone());
                Op::RenameObject {
                    id: id.clone(),
                    name: old,
                }
            }
            Op::ChangeObjectId { id, new_id } => {
                if !is_valid_id(new_id) {
                    return fail(format!("`{new_id}` is not a correct id"));
                }
                if new_id != id && p.object(new_id).is_some() {
                    return fail(format!("the object id `{new_id}` is used"));
                }
                obj_mut(p, id)?.id = new_id.clone();
                for s in &mut p.scenes {
                    for x in &mut s.show {
                        if x == id {
                            *x = new_id.clone();
                        }
                    }
                    if s.values.contains_key(id) {
                        s.values = std::mem::take(&mut s.values)
                            .into_iter()
                            .map(|(k, v)| (if k == *id { new_id.clone() } else { k }, v))
                            .collect();
                    }
                }
                Op::ChangeObjectId {
                    id: new_id.clone(),
                    new_id: id.clone(),
                }
            }
            Op::MoveObject { id, index } => {
                let Some(i) = p.object_index(id) else {
                    return fail(format!("no object `{id}`"));
                };
                let o = p.objects.remove(i);
                let to = (*index).min(p.objects.len());
                p.objects.insert(to, o);
                Op::MoveObject {
                    id: id.clone(),
                    index: i,
                }
            }
            Op::SetPlace { id, place } => {
                let o = obj_mut(p, id)?;
                let old = std::mem::replace(&mut o.place, *place);
                Op::SetPlace {
                    id: id.clone(),
                    place: old,
                }
            }
            Op::SetValue { id, key, value } => {
                let o = obj_mut(p, id)?;
                let old = o.values.clone();
                put(&mut o.values, key, value.clone());
                Op::SetValues {
                    id: id.clone(),
                    values: old,
                }
            }
            Op::SetValues { id, values } => {
                let o = obj_mut(p, id)?;
                let old = std::mem::replace(&mut o.values, values.clone());
                Op::SetValues {
                    id: id.clone(),
                    values: old,
                }
            }
            Op::SetUnitValue {
                id,
                unit,
                key,
                value,
            } => {
                let o = obj_mut(p, id)?;
                let old = o.units.clone();
                let entry = o
                    .units
                    .entry(unit.clone())
                    .or_insert_with(|| Json::Object(Map::new()));
                if !entry.is_object() {
                    *entry = Json::Object(Map::new());
                }
                if let Json::Object(m) = entry {
                    put(m, key, value.clone());
                    if m.is_empty() {
                        o.units.shift_remove(unit);
                    }
                }
                Op::SetUnits {
                    id: id.clone(),
                    units: old,
                }
            }
            Op::SetUnits { id, units } => {
                let o = obj_mut(p, id)?;
                let old = std::mem::replace(&mut o.units, units.clone());
                Op::SetUnits {
                    id: id.clone(),
                    units: old,
                }
            }
            Op::SetSteps { id, steps } => {
                let o = obj_mut(p, id)?;
                let old = std::mem::replace(&mut o.steps, steps.clone());
                Op::SetSteps {
                    id: id.clone(),
                    steps: old,
                }
            }
            Op::SetObjectSet { id, set } => {
                let o = obj_mut(p, id)?;
                let old = std::mem::replace(&mut o.set, set.clone());
                Op::SetObjectSet {
                    id: id.clone(),
                    set: old,
                }
            }
            Op::SetObjectMaterial { id, material } => {
                if let Some(m) = material
                    && p.material(m).is_none()
                {
                    return fail(format!("no material `{m}`"));
                }
                let o = obj_mut(p, id)?;
                let old = std::mem::replace(&mut o.material, material.clone());
                Op::SetObjectMaterial {
                    id: id.clone(),
                    material: old,
                }
            }
            Op::SetSetting {
                object,
                plugin,
                key,
                value,
            } => {
                let settings = match object {
                    Some(id) => &mut obj_mut(p, id)?.settings,
                    None => &mut p.settings,
                };
                let old = settings.clone();
                let entry = settings
                    .entry(plugin.clone())
                    .or_insert_with(|| Json::Object(Map::new()));
                if !entry.is_object() {
                    *entry = Json::Object(Map::new());
                }
                if let Json::Object(m) = entry {
                    put(m, key, value.clone());
                    if m.is_empty() {
                        settings.shift_remove(plugin);
                    }
                }
                Op::SetSettings {
                    object: object.clone(),
                    settings: old,
                }
            }
            Op::SetSettings { object, settings } => {
                let slot = match object {
                    Some(id) => &mut obj_mut(p, id)?.settings,
                    None => &mut p.settings,
                };
                let old = std::mem::replace(slot, settings.clone());
                Op::SetSettings {
                    object: object.clone(),
                    settings: old,
                }
            }
            Op::AddScene { index, scene } => {
                let mut s = scene.clone();
                if s.id.is_empty() {
                    s.id = p.new_scene_id(s.name.as_deref().unwrap_or("scene"));
                } else if !is_valid_id(&s.id) {
                    return fail(format!("`{}` is not a correct id", s.id));
                } else if p.scene(&s.id).is_some() {
                    return fail(format!("the scene id `{}` is used", s.id));
                }
                let i = index.unwrap_or(p.scenes.len()).min(p.scenes.len());
                let id = s.id.clone();
                p.scenes.insert(i, s);
                Op::RemoveScene { id }
            }
            Op::RemoveScene { id } => {
                let Some(i) = p.scenes.iter().position(|s| s.id == *id) else {
                    return fail(format!("no scene `{id}`"));
                };
                Op::AddScene {
                    index: Some(i),
                    scene: p.scenes.remove(i),
                }
            }
            Op::ChangeScene { scene } => {
                let s = scene_mut(p, &scene.id)?;
                Op::ChangeScene {
                    scene: std::mem::replace(s, scene.clone()),
                }
            }
            Op::SetSceneShow { id, show } => {
                if let Some(x) = show.iter().find(|x| p.object(x).is_none()) {
                    return fail(format!("no object `{x}`"));
                }
                let s = scene_mut(p, id)?;
                Op::SetSceneShow {
                    id: id.clone(),
                    show: std::mem::replace(&mut s.show, show.clone()),
                }
            }
            Op::SetSceneValue {
                id,
                object,
                key,
                value,
            } => {
                if p.object(object).is_none() {
                    return fail(format!("no object `{object}`"));
                }
                let s = scene_mut(p, id)?;
                let old = s.clone();
                let entry = s
                    .values
                    .entry(object.clone())
                    .or_insert_with(|| Json::Object(Map::new()));
                if !entry.is_object() {
                    *entry = Json::Object(Map::new());
                }
                if let Json::Object(m) = entry {
                    put(m, key, value.clone());
                    if m.is_empty() {
                        s.values.shift_remove(object);
                    }
                }
                Op::ChangeScene { scene: old }
            }
            Op::SetMaterial {
                name,
                material,
                index,
            } => {
                if material.is_none()
                    && let Some(o) = p.objects.iter().find(|o| o.material.as_ref() == Some(name))
                {
                    return fail(format!("the object `{}` uses the material `{name}`", o.id));
                }
                let (old, at) = set_named(&mut p.materials, name, material.clone(), *index);
                Op::SetMaterial {
                    name: name.clone(),
                    material: old,
                    index: at,
                }
            }
            Op::SetPlugin { id, range, index } => {
                let (old, at) = set_named(&mut p.plugins, id, *range, *index);
                Op::SetPlugin {
                    id: id.clone(),
                    range: old,
                    index: at,
                }
            }
            Op::AddView { index, view } => {
                if p.views.iter().any(|v| v.name == view.name) {
                    return fail(format!("the view name `{}` is used", view.name));
                }
                if view.name.trim().is_empty() {
                    return fail("a view must have a name".into());
                }
                let i = index.unwrap_or(p.views.len()).min(p.views.len());
                p.views.insert(i, view.clone());
                Op::RemoveView {
                    name: view.name.clone(),
                }
            }
            Op::RemoveView { name } => {
                let Some(i) = p.views.iter().position(|v| v.name == *name) else {
                    return fail(format!("no view `{name}`"));
                };
                Op::AddView {
                    index: Some(i),
                    view: p.views.remove(i),
                }
            }
            Op::SetView { name, view } => {
                let Some(i) = p.views.iter().position(|v| v.name == *name) else {
                    return fail(format!("no view `{name}`"));
                };
                if view.name != *name && p.views.iter().any(|v| v.name == view.name) {
                    return fail(format!("the view name `{}` is used", view.name));
                }
                Op::SetView {
                    name: view.name.clone(),
                    view: std::mem::replace(&mut p.views[i], view.clone()),
                }
            }
            Op::SetTitle { title } => Op::SetTitle {
                title: std::mem::replace(&mut p.title, title.clone()),
            },
            Op::SetModel { file, entry, index } => {
                let at = p.models.keys().position(|k| k == file);
                let old = match (at, entry) {
                    (Some(_), Some(e)) => p.models.insert(file.clone(), e.clone()),
                    (Some(_), None) => p.models.shift_remove(file),
                    (None, Some(e)) => {
                        let i = index.unwrap_or(p.models.len()).min(p.models.len());
                        p.models.shift_insert(i, file.clone(), e.clone());
                        None
                    }
                    (None, None) => None,
                };
                Op::SetModel {
                    file: file.clone(),
                    entry: old,
                    index: if entry.is_none() { at } else { None },
                }
            }
            Op::Batch(ops) => {
                let mut undo = Vec::with_capacity(ops.len());
                for op in ops {
                    undo.push(op.apply_mut(p)?);
                }
                undo.reverse();
                Op::Batch(undo)
            }
        })
    }
}
