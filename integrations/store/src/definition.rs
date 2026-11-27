//! The file access of the data of a model: the entry of its `.scad` file in
//! the `models` block of a project file. The format of an entry is in
//! `cgeocad_params::definition`, the format of the project file in
//! `cgeocad_scene`.
//!
//! A `.scad` file that is opened alone has its data in its temporary
//! project (see `temp_projects`). CgeoCAD writes no file next to a `.scad`
//! file.

use crate::temp_projects;
use anyhow::{Context, Result, bail};
use cgeocad_params::definition::{
    Definition, parse_entry, put_plugins, put_sets, put_settings, put_units,
};
use serde_json::{Map, Value as Json};
use std::path::{Path, PathBuf};

/// Where the data of a `.scad` file is: the entry `model` of the `models`
/// block of the project file `project`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DefPlace {
    /// The project file.
    pub project: PathBuf,
    /// The key of the entry: the `file` of the objects of the `.scad` file,
    /// as the project file writes it.
    pub model: String,
}

impl DefPlace {
    /// The place of the entry `model` in the project file `project`.
    pub fn new(project: impl Into<PathBuf>, model: impl Into<String>) -> DefPlace {
        DefPlace {
            project: project.into(),
            model: model.into(),
        }
    }

    /// The text for the user: the name of the project file, or `the
    /// unsaved project of <name>.scad` for a temporary project.
    pub fn label(&self) -> String {
        if temp_projects::is_temp(&self.project) {
            let scad = Path::new(&self.model).file_name().unwrap_or_default();
            return format!("the unsaved project of {}", scad.to_string_lossy());
        }
        let name = self.project.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }
}

/// Reads the project file of `place`. `None` when it does not exist.
fn read_text(place: &DefPlace) -> Result<Option<String>> {
    match std::fs::read_to_string(&place.project) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => {
            Err(e).with_context(|| format!("cannot read {}", place.project.display()))
        }
    }
}

fn parse_project(place: &DefPlace, text: &str) -> Result<cgeocad_scene::Project> {
    cgeocad_scene::parse(text)
        .map(|l| l.project)
        .with_context(|| format!("cannot read {}", place.project.display()))
}

/// The entry of `place` as it is in the file. `None` when the file or the
/// entry does not exist.
pub fn entry(place: &DefPlace) -> Result<Option<Map<String, Json>>> {
    let Some(text) = read_text(place)? else {
        return Ok(None);
    };
    let project = parse_project(place, &text)?;
    Ok(project.model(&place.model).cloned())
}

/// Reads the data of `place`. No file and no entry give an empty
/// definition. A file that cannot be parsed is an error.
pub fn load(place: &DefPlace) -> Result<Definition> {
    Ok(entry(place)?
        .map(|e| parse_entry(&e))
        .unwrap_or_default())
}

/// The data of the `.scad` file `scad` for a reader: from its temporary
/// project, else from the project in its folder that lists it (see
/// `temp_projects::find`), else an empty definition.
pub fn load_for(scad: &Path) -> Result<Definition> {
    match temp_projects::find(scad) {
        Some(place) => load(&place),
        None => Ok(Definition::default()),
    }
}

/// Writes `text` to `path` through a file next to it, so that a stop in the
/// middle of the write does not leave half a file.
pub(crate) fn write_file(path: &Path, text: &str) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("cannot write {}", path.display()))
}

/// Changes the entry of `place` with `put` and writes the project file.
/// Only the changed keys of the entry are written again: the other lines
/// and their comments stay. The project file must exist.
fn write_with(
    place: &DefPlace,
    def: &Definition,
    put: fn(&mut Map<String, Json>, &Definition),
) -> Result<()> {
    let Some(old) = read_text(place)? else {
        bail!("the project file {} does not exist", place.project.display());
    };
    let mut project = parse_project(place, &old)?;
    let slot = project
        .models
        .entry(place.model.clone())
        .or_insert_with(|| Json::Object(Map::new()));
    if !slot.is_object() {
        *slot = Json::Object(Map::new());
    }
    if let Json::Object(e) = slot {
        put(e, def);
    }
    let text = cgeocad_scene::save(Some(&old), &project);
    if text != old {
        write_file(&place.project, &text)?;
    }
    Ok(())
}

/// Writes the sets of `def` to the entry of `place`. The other keys and
/// lines of the file stay.
pub fn write_sets(place: &DefPlace, def: &Definition) -> Result<()> {
    write_with(place, def, put_sets)
}

/// Writes the unit values of `def` to the entry of `place`, as
/// `write_sets` does it for the sets.
pub fn write_units(place: &DefPlace, def: &Definition) -> Result<()> {
    write_with(place, def, put_units)
}

/// Writes the plugins of `def` to the entry of `place`, as `write_sets`
/// does it for the sets.
pub fn write_plugins(place: &DefPlace, def: &Definition) -> Result<()> {
    write_with(place, def, put_plugins)
}

/// Writes the plugin settings of `def` to the entry of `place`, as
/// `write_sets` does it for the sets.
pub fn write_settings(place: &DefPlace, def: &Definition) -> Result<()> {
    write_with(place, def, put_settings)
}
