//! Add and remove the objects of a project. Each change is one undo step.
//! The window and `cgeocad project add` call these functions.

use crate::project::ProjectSession;
use anyhow::{Result, bail};
use cgeocad_scene::ops::Op;
use cgeocad_scene::{Object, Source};
use serde_json::Value as Json;
use std::path::Path;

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
}
