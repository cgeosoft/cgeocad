//! Copy an object, show or hide an object in the active scene, and add,
//! rename and remove scenes. Each change is one undo step. The window
//! calls these functions.

use crate::project::ProjectSession;
use anyhow::{Context, Result, bail};
use cgeocad_scene::Scene;
use cgeocad_scene::ops::Op;
use cgeocad_scene::resolve::SINGLE_SCENE;

/// A name for a copy of the thing with the name `name`: the name with the
/// first number from 2 that gives a name that is not in `used`. A number
/// after a space at the end of `name` is replaced, so that `Box 2` gives
/// `Box 3`.
pub fn numbered_name(name: &str, used: &[&str]) -> String {
    let name = name.trim();
    let base = match name.rsplit_once(' ') {
        Some((b, n)) if !b.trim().is_empty() && n.parse::<u32>().is_ok() => b.trim_end(),
        _ => name,
    };
    (2u64..)
        .map(|n| format!("{base} {n}"))
        .find(|t| !used.contains(&t.as_str()))
        .unwrap_or_default()
}

impl ProjectSession {
    /// True when the active scene shows the object `id`. A project without
    /// scenes shows all objects.
    pub fn shows(&self, id: &str) -> bool {
        match self.project.scene(&self.scene) {
            Some(s) => s.show.iter().any(|o| o == id),
            None => self.project.object(id).is_some(),
        }
    }

    /// Shows the object `id` in the active scene (`on`), or hides it. The
    /// other scenes do not change. An object that shows again goes before
    /// the first visible object that is after it in the list of the
    /// project. A project without scenes gets a scene with the other
    /// objects when it hides an object.
    pub fn show_object(&mut self, id: &str, on: bool) -> Result<()> {
        let order = |id: &str| self.project.objects.iter().position(|o| o.id == id);
        let at = order(id).with_context(|| format!("the project has no object `{id}`"))?;
        if self.shows(id) == on {
            return Ok(());
        }
        let Some(scene) = self.project.scene(&self.scene) else {
            let show: Vec<&str> = (self.project.objects.iter())
                .map(|o| o.id.as_str())
                .filter(|o| *o != id)
                .collect();
            return self.apply(Op::AddScene {
                index: None,
                scene: Scene::new(SINGLE_SCENE, &show),
            });
        };
        let mut show = scene.show.clone();
        if on {
            let next = show.iter().position(|o| order(o).is_some_and(|k| k > at));
            show.insert(next.unwrap_or(show.len()), id.to_string());
        } else {
            show.retain(|o| o != id);
        }
        let id = scene.id.clone();
        self.apply(Op::SetSceneShow { id, show })
    }

    /// Adds a copy of the object `id` after it in the list, and gives the
    /// id of the copy. The copy has the source, the set, the values, the
    /// material and the turn of `id`. Its place is the place of `id` moved
    /// by `shift`. Its name is the name of `id` with a number
    /// (`numbered_name`). The active scene shows the copy after `id`, with
    /// the values that it gives to `id`.
    pub fn duplicate_object(&mut self, id: &str, shift: [f64; 3]) -> Result<String> {
        let p = &self.project;
        let at = (p.objects.iter().position(|o| o.id == id))
            .with_context(|| format!("the project has no object `{id}`"))?;
        let mut copy = p.objects[at].clone();
        let used: Vec<&str> = p.objects.iter().map(|o| o.label()).collect();
        let name = numbered_name(copy.label(), &used);
        copy.id = p.new_object_id(&name);
        copy.name = Some(name);
        for (k, d) in shift.iter().enumerate() {
            copy.place.at[k] += d;
        }
        let new = copy.id.clone();
        let mut ops = vec![Op::AddObject {
            index: Some(at + 1),
            object: Box::new(copy),
        }];
        if let Some(scene) = p.scene(&self.scene) {
            let mut scene = scene.clone();
            let after = scene.show.iter().position(|o| o == id);
            scene
                .show
                .insert(after.map_or(scene.show.len(), |k| k + 1), new.clone());
            if let Some(v) = scene.values.get(id).cloned() {
                scene.values.insert(new.clone(), v);
            }
            ops.push(Op::ChangeScene { scene });
        }
        self.apply(Op::Batch(ops))?;
        Ok(new)
    }

    /// Adds a scene after the active scene, makes it the active scene and
    /// gives its id. It shows the objects of the active scene with the
    /// values of that scene, or all objects when the project has no
    /// scene. An empty `name` gives `Scene` with the first free number.
    pub fn add_scene(&mut self, name: &str) -> Result<String> {
        let p = &self.project;
        let used: Vec<String> = self.scenes().into_iter().map(|(_, n)| n).collect();
        let name = match name.trim() {
            "" => (p.scenes.len() as u64 + 1..)
                .map(|n| format!("Scene {n}"))
                .find(|t| !used.contains(t))
                .unwrap_or_default(),
            n => n.to_string(),
        };
        let now = p.scenes.iter().position(|s| s.id == self.scene);
        let mut scene = match now {
            Some(k) => p.scenes[k].clone(),
            None => {
                let all: Vec<&str> = p.objects.iter().map(|o| o.id.as_str()).collect();
                Scene::new("", &all)
            }
        };
        scene.id = p.new_scene_id(&name);
        scene.name = Some(name);
        let id = scene.id.clone();
        self.apply(Op::AddScene {
            index: now.map(|k| k + 1),
            scene,
        })?;
        self.set_scene(&id)?;
        Ok(id)
    }

    /// Gives the name `name` to the scene `id`. An empty name removes the
    /// name: the window then shows the id.
    pub fn rename_scene(&mut self, id: &str, name: &str) -> Result<()> {
        let mut scene = (self.project.scene(id).cloned())
            .with_context(|| format!("the project has no scene `{id}`"))?;
        let name = name.trim();
        scene.name = (!name.is_empty()).then(|| name.to_string());
        self.apply(Op::ChangeScene { scene })
    }

    /// Removes the scene `id`. The objects stay in the project. When `id`
    /// is the active scene, the scene before it becomes the active scene,
    /// else the first scene. The last scene of a project stays.
    pub fn remove_scene(&mut self, id: &str) -> Result<()> {
        let scenes = &self.project.scenes;
        let at = (scenes.iter().position(|s| s.id == id))
            .with_context(|| format!("the project has no scene `{id}`"))?;
        if scenes.len() == 1 {
            bail!("a project keeps one scene");
        }
        let next = (id == self.scene).then(|| scenes[if at > 0 { at - 1 } else { 1 }].id.clone());
        self.apply(Op::RemoveScene { id: id.to_string() })?;
        match next {
            Some(n) => self.set_scene(&n),
            None => Ok(()),
        }
    }
}
