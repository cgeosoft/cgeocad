//! The file list of **Export > Package**: the project file, its lock file,
//! the files of the objects and the SCAD libraries that the models use. The
//! app writes the zip from this list.
//!
//! Paths in the zip:
//!
//! - The project file and its lock file at the root.
//! - A file of an object at its path relative to the project file. A
//!   `scad` object also gets its model definition `<model>.yml` and the
//!   OpenSCAD Customizer file `<model>.json`, if they exist.
//! - A file outside the project folder (an absolute path, or a path with
//!   `..` that goes out of the folder) in `external/`, with a warning: the
//!   project file still has the old path.
//! - A SCAD library file in `libraries/` at its include path, for example
//!   `libraries/BOSL2/std.scad`. The app adds `libraries` to the library
//!   path of OpenSCAD when it opens a package.

use crate::model::{Project, Source, is_absolute_path};

/// The folder in the zip for SCAD libraries.
pub const LIBRARIES: &str = "libraries";
/// The folder in the zip for files from outside the project folder.
pub const EXTERNAL: &str = "external";

/// A SCAD library file that a model uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryFile {
    /// The path of the file on the disk.
    pub source: String,
    /// The path as in `include <...>` or `use <...>`, relative to its
    /// library folder.
    pub include: String,
}

/// One file of the package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackEntry {
    /// The path of the file on the disk.
    pub source: String,
    /// The path in the zip, with `/`.
    pub target: String,
    /// True: the file can be missing. The app skips it then.
    pub optional: bool,
}

/// The result of `package_files`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PackageList {
    /// The files, without two entries for one target.
    pub entries: Vec<PackEntry>,
    /// Problems for the user.
    pub warnings: Vec<String>,
}

/// A relative path with `/`, without `.` and with `..` resolved. `None`
/// when the path goes out of its folder.
fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for p in path.split(['/', '\\']) {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .unwrap_or(path)
}

fn with_extension(path: &str, ext: &str) -> String {
    let name = file_name(path);
    match name.rfind('.') {
        Some(i) if i > 0 => format!("{}{ext}", &path[..path.len() - name.len() + i]),
        _ => format!("{path}{ext}"),
    }
}

fn join(dir: &str, file: &str) -> String {
    let dir = dir.trim_end_matches(['/', '\\']);
    if dir.is_empty() {
        file.to_string()
    } else {
        format!("{dir}/{file}")
    }
}

impl PackageList {
    fn add(&mut self, source: String, target: String, optional: bool) {
        match self.entries.iter_mut().find(|e| e.target == target) {
            Some(e) if e.source == source => e.optional &= optional,
            Some(_) => self.warnings.push(format!(
                "two files have the path `{target}` in the package. Only the first is in it"
            )),
            None => self.entries.push(PackEntry {
                source,
                target,
                optional,
            }),
        }
    }
}

/// The file list of the package of `project`. `project_dir` is the folder
/// of the project file on the disk, and `project_file` its file name, for
/// example `room.cgeocad`. `libraries` are the SCAD library files that the
/// models use.
pub fn package_files(
    project: &Project,
    project_dir: &str,
    project_file: &str,
    libraries: &[LibraryFile],
) -> PackageList {
    let mut list = PackageList::default();
    let name = file_name(project_file).to_string();
    list.add(join(project_dir, project_file), name.clone(), false);
    let lock = format!("{name}.lock");
    list.add(join(project_dir, &lock), lock, true);
    for o in &project.objects {
        let Some(file) = o.source.file() else {
            continue;
        };
        let (source, target) = if is_absolute_path(file) {
            list.warnings.push(format!(
                "object `{}`: the absolute path `{file}` goes to `{EXTERNAL}/` in the package",
                o.id
            ));
            (file.to_string(), format!("{EXTERNAL}/{}", file_name(file)))
        } else {
            match normalize(file) {
                Some(rel) => (join(project_dir, file), rel),
                None => {
                    list.warnings.push(format!(
                        "object `{}`: the path `{file}` is outside the project folder. It goes \
                         to `{EXTERNAL}/` in the package",
                        o.id
                    ));
                    (
                        join(project_dir, file),
                        format!("{EXTERNAL}/{}", file_name(file)),
                    )
                }
            }
        };
        if matches!(o.source, Source::Scad { .. }) {
            for ext in [".yml", ".json"] {
                list.add(
                    with_extension(&source, ext),
                    with_extension(&target, ext),
                    true,
                );
            }
        }
        list.add(source, target, false);
    }
    for lib in libraries {
        match normalize(&lib.include).filter(|_| !is_absolute_path(&lib.include)) {
            Some(rel) => list.add(lib.source.clone(), format!("{LIBRARIES}/{rel}"), false),
            None => list.warnings.push(format!(
                "the library path `{}` is not a relative include path. It is not in the package",
                lib.include
            )),
        }
    }
    // Sort by target for a stable order.
    list.entries.sort_by(|a, b| a.target.cmp(&b.target));
    list
}
