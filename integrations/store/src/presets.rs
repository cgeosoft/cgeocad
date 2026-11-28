//! Parameter sets: the `sets` key of the entry of a model in a project file
//! (see `definition.rs`), and the set that was active last for each model
//! in 0.9. Now the object of the project has its set.

use crate::definition::{self, DefPlace};
use anyhow::{Context, Result};
use cgeocad_params::definition::{SetDef, json_of};
use cgeocad_params::params::Param;
use cgeocad_params::presets::{apply_set, choose};
use std::path::Path;

/// The value for `scad` in the file `name` of the settings folder. Each line
/// of the file is `<model path>\t<value>`.
fn lookup(name: &str, scad: &Path) -> Option<String> {
    let key = scad.canonicalize().ok()?;
    let text = std::fs::read_to_string(crate::config_dir()?.join(name)).ok()?;
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .find(|(k, _)| Path::new(k) == key)
        .map(|(_, v)| v.to_string())
}

/// The set that was active last for `scad` in 0.9, from
/// `<config>/last-sets`. `Some(None)` is Model defaults. `None` means that
/// there is no record.
pub fn last_set(scad: &Path) -> Option<Option<String>> {
    lookup("last-sets", scad).map(|v| (!v.is_empty()).then_some(v))
}

/// The set to load when `scad` opens into a new temporary project: the set
/// that was active last in 0.9, else the first set. `None` is Model
/// defaults.
pub fn autoload(scad: &Path, sets: &[String]) -> Option<String> {
    choose(last_set(scad), sets)
}

/// Saves all parameter values as set `name`. Other sets and the
/// description of the set stay.
pub fn save(place: &DefPlace, name: &str, params: &[Param]) -> Result<()> {
    let mut def = definition::load(place)?;
    let values = params
        .iter()
        .map(|p| (p.name.clone(), json_of(&p.value)))
        .collect();
    match def.sets.iter_mut().find(|s| s.name == name) {
        Some(set) => set.values = values,
        None => def.sets.push(SetDef {
            name: name.to_string(),
            description: None,
            values,
        }),
    }
    definition::write_sets(place, &def)
}

/// Removes the set `name`. The other sets stay.
pub fn delete(place: &DefPlace, name: &str) -> Result<()> {
    let mut def = definition::load(place)?;
    def.sets.retain(|s| s.name != name);
    definition::write_sets(place, &def)
}

/// Applies set `name`. Values of parameters that are not in the set go back
/// to the file defaults. Returns the names that could not be applied.
pub fn apply(place: &DefPlace, name: &str, params: &mut [Param]) -> Result<Vec<String>> {
    let def = definition::load(place)?;
    let set = def
        .set(name)
        .with_context(|| format!("no parameter set '{name}' in {}", place.label()))?;
    Ok(apply_set(set, params))
}
