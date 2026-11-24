//! The file access of the model definition: read `<model>.yml`, and write
//! its sets. The format is in `cocad_params::definition`.

use anyhow::{Context, Result};
use cocad_params::definition::{Definition, is_yaml, parse, sets_text};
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

#[cfg(test)]
mod tests {
    use super::*;
    use cocad_params::definition::SetDef;
    use serde_json::json;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cocad-def-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const FILE: &str = "\
# yaml-language-server: $schema=https://cocad.cgeosoft.com/schema/model-1.json
cocad: 1
title: Case
# The text of the model.
description: >-
  A box with
  a lid.
author: me
version: 2
x-note: for tools
parts:
  - id: box
    name: Box
  - id: lid
  - star
sets:
  # The big variant.
  Big:
    description: For B
    values:
      w: 42
      on: true
      label: \"5\"
      v: [1, 2.5]
  plain: {}

# Comment of the next key.
multicolor: false
";

    #[test]
    fn save_keeps_other_lines() {
        let dir = temp("splice");
        let path = dir.join("m.yml");
        std::fs::write(&path, FILE).unwrap();
        let mut d = load(&path).unwrap();
        d.sets.retain(|s| s.name != "plain");
        d.sets.push(SetDef {
            name: "New".into(),
            description: None,
            values: vec![("w".into(), json!(7))],
        });
        write_sets(&path, &d).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# The text of the model."), "{text}");
        assert!(
            text.contains("# Comment of the next key.\nmulticolor: false"),
            "{text}"
        );
        assert!(text.contains("  New:\n    values:\n      w: 7\n"), "{text}");
        assert_eq!(load(&path).unwrap().sets, d.sets);

        // No sets: the block goes away. A new set adds it at the end.
        d.sets.clear();
        write_sets(&path, &d).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("sets:"), "{text}");
        assert!(text.contains("multicolor: false"), "{text}");
        d.sets.push(SetDef {
            name: "A".into(),
            description: None,
            values: vec![("w".into(), json!(1))],
        });
        write_sets(&path, &d).unwrap();
        assert_eq!(load(&path).unwrap().sets, d.sets);

        // A file in the JSON style is written again in full.
        std::fs::write(&path, r#"{"cocad": 1, "title": "J", "sets": {"A": {}}}"#).unwrap();
        write_sets(&path, &d).unwrap();
        let back = load(&path).unwrap();
        assert_eq!(back.meta.title.as_deref(), Some("J"));
        assert_eq!(back.sets, d.sets);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn json_file_is_the_fallback() {
        let dir = temp("legacy");
        let yml = dir.join("m.yml");
        let json = dir.join("m.json");
        assert_eq!(load(&yml).unwrap(), Definition::default());
        std::fs::write(
            &json,
            r#"{"fileFormatVersion": "1", "title": "T", "parameterSets": {"a": {"w": "3"}}}"#,
        )
        .unwrap();
        let d = load(&yml).unwrap();
        assert_eq!(d.legacy.as_deref(), Some(json.as_path()));
        assert_eq!(source(&yml).as_deref(), Some(json.as_path()));
        // The first save writes the .yml file with all of the definition.
        write_sets(&yml, &d).unwrap();
        let back = load(&yml).unwrap();
        assert_eq!(back.legacy, None);
        assert_eq!(back.meta.title.as_deref(), Some("T"));
        assert_eq!(back.sets, d.sets);
        assert!(json.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
