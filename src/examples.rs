//! Example projects for the File menu and the start page. Each project is a
//! folder of `examples/` with a `.cgeocad` file and its models. The binary
//! embeds all files of the folders, so each package has them. A pick writes
//! them to `<config>/examples` and opens the copy of the model.

use std::io;
use std::path::{Path, PathBuf};

macro_rules! file {
    ($path:literal) => {
        ($path, include_bytes!(concat!("../examples/", $path)) as &[u8])
    };
}

/// An example project: its title and the models of the menu. The project
/// file is `<folder>/<folder>.cgeocad`. Paths are relative to `examples/`.
pub struct Project {
    pub title: &'static str,
    /// Menu label and model file. The label is the title of the model
    /// definition. Models that must fail (`// expect: error`) are not here.
    pub models: &'static [(&'static str, &'static str)],
}

/// The example projects in the order of the menu.
pub const PROJECTS: [Project; 3] = [
    Project {
        title: "Desk",
        models: &[
            ("Demo box", "desk/demo-box.scad"),
            ("Desk dock", "desk/desk-dock.scad"),
            ("Honeycomb tray", "desk/honeycomb-tray.scad"),
            ("Lid box", "desk/lid-box.scad"),
            ("Multicolor badge", "desk/multicolor-badge.scad"),
            ("Part selector", "desk/part-selector.scad"),
            ("Vase", "desk/vase.scad"),
        ],
    },
    Project {
        title: "Workbench",
        models: &[
            ("Bracket", "workbench/bracket.scad"),
            ("Gear", "workbench/gear.scad"),
            ("Knob", "workbench/knob.scad"),
            ("Open mesh", "workbench/open-mesh.scad"),
            ("Reference part", "workbench/reference-part.scad"),
        ],
    },
    Project {
        title: "Storage room",
        models: &[
            ("Drawer cabinet", "storage-room/cabinet.scad"),
            ("Steel rack", "storage-room/rack.scad"),
            ("Wall shelf", "storage-room/wall-shelf.scad"),
        ],
    },
];

/// All files of the project folders: path and bytes.
const FILES: [(&str, &[u8]); 37] = [
    file!("desk/desk.cgeocad"),
    file!("desk/demo-box.scad"),
    file!("desk/demo-box.yml"),
    file!("desk/desk-dock.scad"),
    file!("desk/desk-dock.yml"),
    file!("desk/honeycomb-tray.scad"),
    file!("desk/honeycomb-tray.yml"),
    file!("desk/lid-box.scad"),
    file!("desk/lid-box.yml"),
    file!("desk/multicolor-badge.scad"),
    file!("desk/multicolor-badge.yml"),
    file!("desk/part-selector.scad"),
    file!("desk/part-selector.yml"),
    file!("desk/vase.scad"),
    file!("desk/vase.yml"),
    file!("desk/lib/badge-ring.svg"),
    file!("desk/lib/badge-star.svg"),
    file!("desk/lib/hex.scad"),
    file!("workbench/workbench.cgeocad"),
    file!("workbench/bracket.scad"),
    file!("workbench/bracket.yml"),
    file!("workbench/gear.scad"),
    file!("workbench/gear.yml"),
    file!("workbench/knob.scad"),
    file!("workbench/knob.yml"),
    file!("workbench/open-mesh.scad"),
    file!("workbench/open-mesh.yml"),
    file!("workbench/reference-part.scad"),
    file!("workbench/reference-part.yml"),
    file!("storage-room/storage-room.cgeocad"),
    file!("storage-room/cabinet.scad"),
    file!("storage-room/cabinet.yml"),
    file!("storage-room/knob.stl"),
    file!("storage-room/rack.scad"),
    file!("storage-room/rack.yml"),
    file!("storage-room/wall-shelf.scad"),
    file!("storage-room/wall-shelf.yml"),
];

/// Built-in thumbnails of the menu models, PNG. `scripts/example-thumbs.sh`
/// makes them. The start page shows them until the user opens the example.
const THUMBS: [(&str, &[u8]); 15] = [
    (
        "desk/demo-box.scad",
        include_bytes!("../assets/examples/demo-box.png"),
    ),
    (
        "desk/desk-dock.scad",
        include_bytes!("../assets/examples/desk-dock.png"),
    ),
    (
        "desk/honeycomb-tray.scad",
        include_bytes!("../assets/examples/honeycomb-tray.png"),
    ),
    (
        "desk/lid-box.scad",
        include_bytes!("../assets/examples/lid-box.png"),
    ),
    (
        "desk/multicolor-badge.scad",
        include_bytes!("../assets/examples/multicolor-badge.png"),
    ),
    (
        "desk/part-selector.scad",
        include_bytes!("../assets/examples/part-selector.png"),
    ),
    (
        "desk/vase.scad",
        include_bytes!("../assets/examples/vase.png"),
    ),
    (
        "workbench/bracket.scad",
        include_bytes!("../assets/examples/bracket.png"),
    ),
    (
        "workbench/gear.scad",
        include_bytes!("../assets/examples/gear.png"),
    ),
    (
        "workbench/knob.scad",
        include_bytes!("../assets/examples/knob.png"),
    ),
    (
        "workbench/open-mesh.scad",
        include_bytes!("../assets/examples/open-mesh.png"),
    ),
    (
        "workbench/reference-part.scad",
        include_bytes!("../assets/examples/reference-part.png"),
    ),
    (
        "storage-room/cabinet.scad",
        include_bytes!("../assets/examples/cabinet.png"),
    ),
    (
        "storage-room/rack.scad",
        include_bytes!("../assets/examples/rack.png"),
    ),
    (
        "storage-room/wall-shelf.scad",
        include_bytes!("../assets/examples/wall-shelf.png"),
    ),
];

/// The built-in thumbnail of the example `file`.
pub fn thumb(file: &str) -> Option<&'static [u8]> {
    THUMBS.iter().find(|(f, _)| *f == file).map(|(_, png)| *png)
}

/// Writes the files that are missing. A file that exists stays as it is, so
/// the user's edits are not lost.
fn write_missing(dir: &Path) -> io::Result<()> {
    for (path, bytes) in FILES {
        let path = dir.join(path);
        if path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)?;
    }
    Ok(())
}

/// The path of the example `file` in the settings folder. It does not
/// write the file.
pub fn path(file: &str) -> Option<PathBuf> {
    Some(crate::openscad::config_dir()?.join("examples").join(file))
}

/// Returns the path of the example `file`, and writes all example files
/// first if necessary.
pub fn extract(file: &str) -> io::Result<PathBuf> {
    let dir = crate::openscad::config_dir()
        .ok_or_else(|| io::Error::other("no settings folder"))?
        .join("examples");
    write_missing(&dir)?;
    Ok(dir.join(file))
}

#[cfg(all(test, feature = "suite"))]
#[path = "../suite/inline/src/examples.rs"]
mod tests;
