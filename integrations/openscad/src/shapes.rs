//! The builds of the shapes of a model tree, with a disk cache.
//!
//! Each shape is a `.csg` text (see `cgeocad_model_tree::Shape`). A shape
//! builds one time. The mesh goes to `<cache>/cgeocad/shapes/<key>.stl`. The
//! key is the hash of the text, the OpenSCAD version and the arguments. A
//! shape without 3D geometry gets an empty file. The folder holds 1 GB at
//! most: the files that were used last stay.
//!
//! A text that reads other files (`import`, `surface`) is not cached,
//! because the other file can change.

use crate::Engine;
use crate::csg::{TempFiles, build_all};
use anyhow::Result;
use cgeocad_geom::mesh::{Mesh, read_stl};
use cgeocad_model_tree::shape_hash;
use cgeocad_store::config::Config;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;

/// The size limit of the shape cache in bytes.
pub const CACHE_LIMIT: u64 = 1 << 30;

/// The folder of the shape cache: `<cache>/cgeocad/shapes`.
pub fn cache_folder() -> Option<PathBuf> {
    Some(cgeocad_store::cache_dir()?.join("shapes"))
}

/// The cache key of a text for this binary and these arguments.
pub fn shape_key(text: &str, version: &str, args: &[String]) -> String {
    shape_hash(&format!("{text}\n--\n{version}\n--\n{}", args.join("\n")))
}

/// True when the text reads other files, so that its mesh is not cached.
fn reads_files(text: &str) -> bool {
    text.contains("import(") || text.contains("surface(")
}

/// What the cache did in one call of `build_shapes`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheUse {
    /// Texts that came from the cache.
    pub hits: usize,
    /// Texts that OpenSCAD built.
    pub built: usize,
}

/// Builds each text, or reads it from the cache in `folder` (`None`: no
/// cache). The result has one entry for each text: `None` for a text
/// without 3D geometry. An error of one text fails the call.
pub fn build_shapes(
    cfg: &Config,
    texts: &[&str],
    folder: Option<&Path>,
    cancel: &Arc<AtomicBool>,
) -> Result<(Vec<Option<Mesh>>, CacheUse)> {
    let binary = cfg.binary();
    let version = crate::probe(&binary).version;
    let args = cfg.args();
    let mut out: Vec<Option<Option<Mesh>>> = vec![None; texts.len()];
    let mut keys: Vec<Option<PathBuf>> = vec![None; texts.len()];
    let mut usage = CacheUse::default();
    if let Some(dir) = folder {
        for (i, t) in texts.iter().enumerate() {
            if reads_files(t) {
                continue;
            }
            let path = dir.join(format!("{}.stl", shape_key(t, &version, &args)));
            if let Some(m) = read_cached(&path) {
                out[i] = Some(m);
                usage.hits += 1;
            }
            keys[i] = Some(path);
        }
    }
    let todo: Vec<usize> = (0..texts.len()).filter(|&i| out[i].is_none()).collect();
    if !todo.is_empty() {
        let jobs: Vec<String> = todo.iter().map(|&i| texts[i].to_string()).collect();
        let mut temp = TempFiles(Vec::new());
        let built = build_all(cfg, &jobs, jobs.len(), &mut temp, cancel)?;
        usage.built = built.len();
        let mut wrote = false;
        for (&i, mesh) in todo.iter().zip(built) {
            if let Some(path) = &keys[i] {
                wrote |= write_cached(path, mesh.as_ref()).is_ok();
            }
            out[i] = Some(mesh);
        }
        if wrote && let Some(dir) = folder {
            trim(dir, CACHE_LIMIT);
        }
    }
    Ok((out.into_iter().map(Option::flatten).collect(), usage))
}

/// The mesh of a cache file: `Some(None)` for a shape without geometry,
/// `None` when the file is missing or bad. A hit makes the file new, so
/// that `trim` keeps it.
fn read_cached(path: &Path) -> Option<Option<Mesh>> {
    let data = std::fs::read(path).ok()?;
    let mesh = if data.is_empty() {
        None
    } else {
        Some(read_stl(&data).ok()?)
    };
    if let Ok(f) = std::fs::File::options().append(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
    Some(mesh)
}

fn write_cached(path: &Path, mesh: Option<&Mesh>) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let data = mesh.map(cgeocad_export::stl_bytes).unwrap_or_default();
    let part = path.with_extension(format!("part{}", std::process::id()));
    std::fs::write(&part, data)?;
    std::fs::rename(&part, path)
}

/// Removes the oldest `.stl` files of `dir` until the files hold `limit`
/// bytes or less.
pub fn trim(dir: &Path, limit: u64) {
    let Ok(list) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = list
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "stl"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= limit {
        return;
    }
    files.sort();
    for (_, len, path) in files {
        if total <= limit {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
}
