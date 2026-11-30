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
    /// The project file, relative to `examples/`.
    pub file: &'static str,
    /// Menu label and model file. The label is the title in the entry of
    /// the model in the project file. Models that must fail (`// expect: error`) are not here.
    pub models: &'static [(&'static str, &'static str)],
}

/// The example projects in the order of the menu.
pub const PROJECTS: [Project; 4] = [
    Project {
        title: "Desk",
        file: "desk/desk.cgeocad",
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
        file: "workbench/workbench.cgeocad",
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
        file: "storage-room/storage-room.cgeocad",
        models: &[
            ("Drawer cabinet", "storage-room/cabinet.scad"),
            ("Steel rack", "storage-room/rack.scad"),
            ("Wall shelf", "storage-room/wall-shelf.scad"),
        ],
    },
    Project {
        title: "Garden",
        file: "garden/garden.cgeocad",
        models: &[
            ("Bunny", "garden/bunny.scad"),
            ("Mushroom house", "garden/house.scad"),
        ],
    },
];

/// All files of the project folders: path and bytes.
const FILES: [(&str, &[u8]); 25] = [
    file!("desk/desk.cgeocad"),
    file!("desk/demo-box.scad"),
    file!("desk/desk-dock.scad"),
    file!("desk/honeycomb-tray.scad"),
    file!("desk/lid-box.scad"),
    file!("desk/multicolor-badge.scad"),
    file!("desk/part-selector.scad"),
    file!("desk/vase.scad"),
    file!("desk/lib/badge-ring.svg"),
    file!("desk/lib/badge-star.svg"),
    file!("desk/lib/hex.scad"),
    file!("workbench/workbench.cgeocad"),
    file!("workbench/bracket.scad"),
    file!("workbench/gear.scad"),
    file!("workbench/knob.scad"),
    file!("workbench/open-mesh.scad"),
    file!("workbench/reference-part.scad"),
    file!("storage-room/storage-room.cgeocad"),
    file!("storage-room/cabinet.scad"),
    file!("storage-room/knob.stl"),
    file!("storage-room/rack.scad"),
    file!("storage-room/wall-shelf.scad"),
    file!("garden/garden.cgeocad"),
    file!("garden/bunny.scad"),
    file!("garden/house.scad"),
];

/// Built-in thumbnails of the menu models, PNG. `scripts/example-thumbs.sh`
/// makes them. The start page shows them until the user opens the example.
const THUMBS: [(&str, &[u8]); 17] = [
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
    (
        "garden/bunny.scad",
        include_bytes!("../assets/examples/bunny.png"),
    ),
    (
        "garden/house.scad",
        include_bytes!("../assets/examples/house.png"),
    ),
];

/// The line of a project for a list: the number of its objects and their
/// names.
pub fn objects_line(names: &[&str]) -> String {
    match names.len() {
        0 => "A project without objects".to_string(),
        1 => format!("A project with one object: {}", names[0]),
        n => format!("A project with {n} objects: {}", names.join(", ")),
    }
}

impl Project {
    /// The line of this example project for the start page, from the
    /// project file in the binary.
    pub fn line(&self) -> String {
        let text = (FILES.iter())
            .find(|(path, _)| *path == self.file)
            .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
            .unwrap_or_default();
        match cgeocad_scene::parse(&text) {
            Ok(loaded) => {
                let names: Vec<&str> = loaded.project.objects.iter().map(|o| o.label()).collect();
                objects_line(&names)
            }
            Err(_) => String::new(),
        }
    }
}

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
