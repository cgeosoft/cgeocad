//! The library path of OpenSCAD for the included plugins (PLAN.md section 7, "Library path").
//!
//! Each included plugin gets its own folder `<base>/plugins/<id>/<version>/` with `cocad/<id>.scad` (and the
//! other files of its `scad/` folder). Each folder is one entry of `OPENSCADPATH`. The core library folder and
//! the folders of the user come from the caller; this module does not know them.

use crate::registry::Package;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The folder of the library of one plugin version below `base`.
pub fn library_dir(base: &Path, package: &Package) -> PathBuf {
    base.join("plugins")
        .join(safe(package.id()))
        .join(safe(&package.manifest.version))
}

/// A path part without separators and `..`.
fn safe(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.+".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if t.is_empty() || t.chars().all(|c| c == '.') {
        "_".into()
    } else {
        t
    }
}

/// Writes the SCAD library files of the packages and gives their folders for `OPENSCADPATH`, in the order of
/// `packages`. A package without a SCAD library gives no folder. A file with the same bytes is not written
/// again, so that the cache of OpenSCAD and of the shapes stays valid.
pub fn write_libraries(base: &Path, packages: &[&Package]) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for p in packages {
        let files = p.library_files();
        if files.is_empty() {
            continue;
        }
        let dir = library_dir(base, p);
        for (rel, bytes) in files {
            if rel.split('/').any(|x| x == ".." || x.is_empty()) {
                continue;
            }
            let path = dir.join(&rel);
            if std::fs::read(&path).is_ok_and(|old| old == *bytes) {
                continue;
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let tmp = temp_path(&path);
            std::fs::write(&tmp, &bytes)?;
            std::fs::rename(&tmp, &path)?;
        }
        out.push(dir);
    }
    Ok(out)
}

/// A free name next to `path` for a write before the rename.
pub(crate) fn temp_path(path: &Path) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}.{}.{n}.part", std::process::id()))
}

/// The value of `OPENSCADPATH`: the folders in order, with the separator of the system.
pub fn openscad_path(dirs: &[PathBuf]) -> Option<std::ffi::OsString> {
    std::env::join_paths(dirs).ok()
}
