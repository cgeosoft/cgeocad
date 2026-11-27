//! Temporary projects. A `.scad` file that is opened alone gets a project
//! with one object in `<config>/temp-projects/`. The project holds the data
//! of the model: its entry in `models`. The `file` of the object and the
//! key of the entry are the absolute path of the `.scad` file, the one case
//! of an absolute path in a project. The next open of the same path opens
//! the same project. The folder keeps the `MAX` projects that were used
//! last.
//!
//! When a project in the folder of the `.scad` file lists it in `models`
//! or `objects`, a new temporary project copies its entry.

use crate::definition::{DefPlace, entry, write_file};
use anyhow::{Context, Result};
use cgeocad_scene::{EXTENSION, Source};
use serde_json::Value as Json;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The number of temporary projects that the folder keeps.
pub const MAX: usize = 100;

/// The folder of the temporary projects.
pub fn dir() -> Option<PathBuf> {
    Some(crate::config_dir()?.join("temp-projects"))
}

/// True for a file in the folder of the temporary projects.
pub fn is_temp(project: &Path) -> bool {
    dir().is_some_and(|d| project.parent() == Some(d.as_path()))
}

/// The absolute path of `scad` as text: the canonical path when the file
/// exists. The key of the entry and the `file` of the object.
pub fn key(scad: &Path) -> String {
    scad.canonicalize()
        .or_else(|_| std::path::absolute(scad))
        .unwrap_or_else(|_| scad.to_path_buf())
        .display()
        .to_string()
}

/// The name of the temporary project of `scad`: `<stem>-<hash>.cgeocad`.
/// `<hash>` is the FNV-1a 64 hash of `key(scad)`. The stem keeps letters,
/// digits, `_` and `-`, and has at most 40 characters.
pub fn file_name(scad: &Path) -> String {
    let stem = scad.file_stem().unwrap_or_default().to_string_lossy();
    let mut s: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    if s.is_empty() {
        s = "model".into();
    }
    format!("{s}-{:016x}.{EXTENSION}", crate::fnv(key(scad).as_bytes()))
}

/// The file of the temporary project of `scad`. It can be missing.
pub fn path_of(scad: &Path) -> Option<PathBuf> {
    Some(dir()?.join(file_name(scad)))
}

/// The project files in `folder`, in name order.
fn projects_in(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == EXTENSION) && p.is_file())
        .collect();
    files.sort();
    files
}

/// The folder of a file: `.` for a file name without a folder.
fn folder_of(file: &Path) -> PathBuf {
    match file.parent() {
        Some(f) if !f.as_os_str().is_empty() => f.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// The place of the data of `scad` in the project file `project`: the key
/// of `models`, else the `file` of a `scad` object, that is the path of
/// `scad` relative to the project file. `None` when the project does not
/// list `scad` or cannot be read.
pub fn place_in(project: &Path, scad: &Path) -> Option<DefPlace> {
    let target = scad.canonicalize().ok()?;
    let folder = folder_of(project);
    let same = |k: &str| folder.join(k).canonicalize().ok().as_ref() == Some(&target);
    let text = std::fs::read_to_string(project).ok()?;
    let p = cgeocad_scene::parse(&text).ok()?.project;
    let listed = p.models.keys().find(|k| same(k)).cloned().or_else(|| {
        p.objects.iter().find_map(|o| match &o.source {
            Source::Scad { file } if same(file) => Some(file.clone()),
            _ => None,
        })
    })?;
    Some(DefPlace::new(project, listed))
}

/// The project in the folder of `scad` that lists it (see `place_in`): the
/// first one in name order.
pub fn listing(scad: &Path) -> Option<DefPlace> {
    projects_in(&folder_of(scad))
        .iter()
        .find_map(|file| place_in(file, scad))
}

/// The place of the data of `scad` for a reader: its temporary project
/// when it exists, else `listing(scad)`. `None` when neither exists.
pub fn find(scad: &Path) -> Option<DefPlace> {
    match dir() {
        Some(d) => find_in(&d, scad),
        None => listing(scad),
    }
}

/// `find` with the temporary projects in `dir`.
fn find_in(dir: &Path, scad: &Path) -> Option<DefPlace> {
    let p = dir.join(file_name(scad));
    if p.exists() {
        return Some(DefPlace::new(p, key(scad)));
    }
    listing(scad)
}

/// The result of `open`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    /// The place of the data: the entry in the temporary project.
    pub place: DefPlace,
    /// The project in the folder of the `.scad` file that lists it.
    pub listed_in: Option<PathBuf>,
    /// True when `open` made the temporary project.
    pub made: bool,
}

/// Opens the temporary project of `scad`, for the window or for a writer.
/// The first open makes it: one object at the origin, one scene, and the
/// entry of the project that lists `scad` (see `listing`), else an empty
/// entry. Each open marks the project as used and removes the oldest
/// projects after `MAX`.
pub fn open(scad: &Path) -> Result<Opened> {
    open_in(&dir().context("no settings folder")?, scad, MAX)
}

/// `open` with the temporary projects in `dir`, which keeps `max` of them.
fn open_in(dir: &Path, scad: &Path, max: usize) -> Result<Opened> {
    let path = dir.join(file_name(scad));
    let key = key(scad);
    let listed = listing(scad);
    let made = !path.exists();
    if made {
        let mut p = cgeocad_scene::resolve::single_model(&key);
        let copied = listed
            .as_ref()
            .and_then(|l| entry(l).ok().flatten())
            .unwrap_or_default();
        p.models.insert(key.clone(), Json::Object(copied));
        std::fs::create_dir_all(dir).with_context(|| format!("cannot make {}", dir.display()))?;
        write_file(&path, &cgeocad_scene::to_yaml(&p))?;
    } else {
        touch(&path);
    }
    prune(dir, max, &path);
    Ok(Opened {
        place: DefPlace::new(path, key),
        listed_in: listed.map(|l| l.project),
        made,
    })
}

/// Sets the time of `path` to now.
fn touch(path: &Path) {
    if let Ok(f) = std::fs::File::options().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

/// Removes the project files of `dir` after the `max` newest. `keep` stays.
fn prune(dir: &Path, max: usize, keep: &Path) {
    let mut files: Vec<(SystemTime, PathBuf)> = projects_in(dir)
        .into_iter()
        .filter(|p| p != keep)
        .map(|p| {
            let t = p.metadata().and_then(|m| m.modified());
            (t.unwrap_or(SystemTime::UNIX_EPOCH), p)
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (_, p) in files.into_iter().skip(max.saturating_sub(1)) {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/integrations/store/src/temp_projects.rs"]
mod tests;
