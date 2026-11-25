//! The file access of the model definition: read `<model>.yml`, and write
//! its sets. The format is in `cgeocad_params::definition`.

use anyhow::{Context, Result};
use cgeocad_params::definition::{
    Definition, is_yaml, parse, plugins_text, sets_text, settings_text, units_text,
};
use std::path::{Path, PathBuf};

/// The file that `load(path)` reads: `path`, else the `.json` file in the
/// OpenSCAD format next to it. `None` when neither exists.
pub fn source(path: &Path) -> Option<PathBuf> {
    if path.exists() {
        return Some(path.to_path_buf());
    }
    let json = path.with_extension("json");
    (is_yaml(path) && json.exists()).then_some(json)
}

/// Reads the definition at `path` (see `source`). No file gives an empty
/// definition. A file that cannot be parsed is an error.
pub fn load(path: &Path) -> Result<Definition> {
    let Some(src) = source(path) else {
        return Ok(Definition::default());
    };
    let text =
        std::fs::read_to_string(&src).with_context(|| format!("cannot read {}", src.display()))?;
    let mut def =
        parse(&text, !is_yaml(&src)).with_context(|| format!("cannot read {}", src.display()))?;
    if src != path || def.legacy.is_some() {
        def.legacy = Some(src);
    }
    Ok(def)
}

/// Writes the sets of `def` to the definition file `path`. An existing
/// `.yml` file keeps all its other lines. A new file gets all of `def`.
pub fn write_sets(path: &Path, def: &Definition) -> Result<()> {
    let old = match std::fs::read_to_string(path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    let text = sets_text(old.as_deref(), def)?;
    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// Writes the unit values of `def` to the definition file `path`, as
/// `write_sets` does it for the sets. All other lines stay.
pub fn write_units(path: &Path, def: &Definition) -> Result<()> {
    let old = match std::fs::read_to_string(path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    let text = units_text(old.as_deref(), def)?;
    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
}

fn write_block(
    path: &Path,
    def: &Definition,
    text_of: fn(Option<&str>, &Definition) -> Result<String>,
) -> Result<()> {
    let old = match std::fs::read_to_string(path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    let text = text_of(old.as_deref(), def)?;
    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// Writes the plugins of `def` to the definition file `path`, as
/// `write_sets` does it for the sets. All other lines stay.
pub fn write_plugins(path: &Path, def: &Definition) -> Result<()> {
    write_block(path, def, plugins_text)
}

/// Writes the plugin settings of `def` to the definition file `path`, as
/// `write_sets` does it for the sets. All other lines stay.
pub fn write_settings(path: &Path, def: &Definition) -> Result<()> {
    write_block(path, def, settings_text)
}
