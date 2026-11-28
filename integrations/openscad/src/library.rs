//! The library path of each OpenSCAD run of a model.
//!
//! The core SCAD library `cgeocad/core.scad` is in the binary. `core_dir`
//! writes it one time into a folder of the cache folder, named by the hash
//! of its text. Each OpenSCAD run gets `OPENSCADPATH` with, in this order:
//!
//! 1. the folder of the core library,
//! 2. the extra library folders (`set_extra_dirs`), for example the SCAD
//!    folders of the plugins of the model of the window,
//! 3. the folders of the scene (`set_scene_dirs`): the SCAD folders of the
//!    plugins of the other objects that the window builds at the same time,
//! 4. the value of `OPENSCADPATH` that the user has.
//!
//! A model that calls the core modules itself needs `use <cgeocad/core.scad>`.

use cgeocad_model_tree::shape_hash;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The text of the core SCAD library.
pub const CORE_SCAD: &str = include_str!("../../../scad/cgeocad/core.scad");

/// The `use` line that a model needs for the core modules.
pub const CORE_USE: &str = "use <cgeocad/core.scad>";

static CORE_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
static EXTRA_DIRS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static SCENE_DIRS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The folder that holds `cgeocad/core.scad`: `<cache>/cgeocad/lib/core-<hash>`.
/// The file is written on the first call, when it is not there. When the
/// cache folder cannot be written, the temp folder is used. `None` when no
/// folder can be written.
pub fn core_dir() -> Option<PathBuf> {
    CORE_DIR
        .get_or_init(|| {
            let name = format!("core-{}", &shape_hash(CORE_SCAD)[..16]);
            let bases = [
                cgeocad_store::cache_dir().map(|c| c.join("lib")),
                Some(std::env::temp_dir().join("cgeocad-lib")),
            ];
            bases
                .into_iter()
                .flatten()
                .map(|b| b.join(&name))
                .find(|dir| write_core(dir).is_ok())
        })
        .clone()
}

fn write_core(dir: &Path) -> std::io::Result<()> {
    let file = dir.join("cgeocad").join("core.scad");
    if std::fs::read_to_string(&file).is_ok_and(|t| t == CORE_SCAD) {
        return Ok(());
    }
    std::fs::create_dir_all(file.parent().unwrap_or(dir))?;
    // Write to a temp name first, so that a run at the same time never reads
    // half a file.
    let part = file.with_extension(format!("scad.{}", std::process::id()));
    std::fs::write(&part, CORE_SCAD)?;
    std::fs::rename(&part, &file)
}

/// Sets the extra library folders, after the core and before the folders
/// of the user. For example the SCAD folders of the included plugins. The
/// next OpenSCAD run uses them.
pub fn set_extra_dirs(dirs: Vec<PathBuf>) {
    *EXTRA_DIRS.lock().unwrap_or_else(|e| e.into_inner()) = dirs;
}

/// The extra library folders (see `set_extra_dirs`).
pub fn extra_dirs() -> Vec<PathBuf> {
    EXTRA_DIRS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Sets the library folders of the scene, after the extra folders. The
/// builds of the other objects of the window set them, so that they do not
/// change the extra folders of the model of the window. The next OpenSCAD
/// run uses them.
pub fn set_scene_dirs(dirs: Vec<PathBuf>) {
    *SCENE_DIRS.lock().unwrap_or_else(|e| e.into_inner()) = dirs;
}

/// The library folders of the scene (see `set_scene_dirs`).
pub fn scene_dirs() -> Vec<PathBuf> {
    SCENE_DIRS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The library folders of CgeoCAD, in order: the core, the extra folders,
/// then the folders of the scene that are not extra folders. The folders
/// of the user are not in it.
pub fn library_dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = core_dir().into_iter().collect();
    out.extend(extra_dirs());
    for d in scene_dirs() {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

/// The value of `OPENSCADPATH` for a run: `library_dirs`, then the value
/// that the user has.
pub fn openscad_path() -> OsString {
    let mut dirs: Vec<PathBuf> = library_dirs();
    if let Some(user) = std::env::var_os("OPENSCADPATH") {
        dirs.extend(std::env::split_paths(&user));
    }
    std::env::join_paths(&dirs).unwrap_or_else(|_| {
        // A folder name with the separator in it: leave the extra folders out.
        let mut v = core_dir().map(OsString::from).unwrap_or_default();
        if let Some(user) = std::env::var_os("OPENSCADPATH") {
            if !v.is_empty() {
                v.push(if cfg!(windows) { ";" } else { ":" });
            }
            v.push(user);
        }
        v
    })
}

/// The `-D` arguments of each model file (`$cgeocad_values`,
/// `$cgeocad_settings`), by absolute path.
static MODEL_DEFINES: Mutex<Vec<(PathBuf, Vec<String>)>> = Mutex::new(Vec::new());

/// Sets the `-D` arguments that each OpenSCAD run of the model `file` gets
/// after its own arguments: the values of the units and the plugin
/// settings. An empty list removes the entry.
pub fn set_model_defines(file: &Path, defines: Vec<String>) {
    let Ok(file) = crate::absolute(file) else {
        return;
    };
    let mut list = MODEL_DEFINES.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|(f, _)| *f != file);
    if !defines.is_empty() {
        list.push((file, defines));
    }
}

/// The `-D` arguments of the model at the absolute path `file` (see
/// `set_model_defines`).
pub fn model_defines(file: &Path) -> Vec<String> {
    let list = MODEL_DEFINES.lock().unwrap_or_else(|e| e.into_inner());
    (list.iter())
        .find(|(f, _)| f == file)
        .map(|(_, d)| d.clone())
        .unwrap_or_default()
}

/// True when `log` (the output of OpenSCAD) tells about an unknown module
/// or function with a name that starts with `cgeocad_`. The model then needs
/// the `use` line of the core (`CORE_USE`).
pub fn needs_core_use(log: &str) -> bool {
    log.lines().any(|l| {
        let l = l.trim_start();
        l.starts_with("WARNING:")
            && (l.contains("unknown module 'cgeocad_") || l.contains("unknown function 'cgeocad_"))
    })
}

/// The text of a model with the `use` line of the core added on top, after
/// the first comment lines. `None` when the text has the line already.
pub fn with_core_use(source: &str) -> Option<String> {
    if source
        .lines()
        .any(|l| l.trim().replace(' ', "") == CORE_USE.replace(' ', ""))
    {
        return None;
    }
    let nl = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut at = 0;
    for line in source.split_inclusive('\n') {
        if line.trim_start().starts_with("//") {
            at += line.len();
        } else {
            break;
        }
    }
    let mut out = String::with_capacity(source.len() + CORE_USE.len() + 2);
    out.push_str(&source[..at]);
    if at > 0 && !source[..at].ends_with('\n') {
        out.push_str(nl);
    }
    out.push_str(CORE_USE);
    out.push_str(nl);
    out.push_str(&source[at..]);
    Some(out)
}
