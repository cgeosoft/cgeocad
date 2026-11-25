//! Example models for the File menu. The binary embeds them, so each package
//! has them. A pick writes them to `<config>/examples` and opens the copy.

use std::io;
use std::path::{Path, PathBuf};

macro_rules! file {
    ($path:literal) => {
        ($path, include_str!(concat!("../examples/", $path)))
    };
}

/// Menu label and file name. Models that must fail (`// expect: error`) are not here.
pub const MENU: [(&str, &str); 13] = [
    ("Bracket", "bracket.scad"),
    ("Demo box", "demo-box.scad"),
    ("Desk dock", "desk-dock.scad"),
    ("Gear", "gear.scad"),
    ("Honeycomb tray", "honeycomb-tray.scad"),
    ("Knob", "knob.scad"),
    ("Lid box", "lid-box.scad"),
    ("Marked parts", "marked-parts.scad"),
    ("Multicolor badge", "multicolor-badge.scad"),
    ("Open mesh", "open-mesh.scad"),
    ("Part selector", "part-selector.scad"),
    ("Reference part", "reference-part.scad"),
    ("Vase", "vase.scad"),
];

/// The menu models, their definitions (`definition.rs`) and the libraries
/// they include: path and source.
const FILES: [(&str, &str); 29] = [
    file!("bracket.scad"),
    file!("demo-box.scad"),
    file!("desk-dock.scad"),
    file!("gear.scad"),
    file!("honeycomb-tray.scad"),
    file!("knob.scad"),
    file!("lid-box.scad"),
    file!("marked-parts.scad"),
    file!("multicolor-badge.scad"),
    file!("open-mesh.scad"),
    file!("part-selector.scad"),
    file!("reference-part.scad"),
    file!("vase.scad"),
    file!("bracket.yml"),
    file!("demo-box.yml"),
    file!("desk-dock.yml"),
    file!("gear.yml"),
    file!("honeycomb-tray.yml"),
    file!("knob.yml"),
    file!("lid-box.yml"),
    file!("marked-parts.yml"),
    file!("multicolor-badge.yml"),
    file!("open-mesh.yml"),
    file!("part-selector.yml"),
    file!("reference-part.yml"),
    file!("vase.yml"),
    file!("lib/badge-ring.svg"),
    file!("lib/badge-star.svg"),
    file!("lib/hex.scad"),
];

/// Built-in thumbnails of the menu models, PNG. `scripts/example-thumbs.sh`
/// makes them. The start page shows them until the user opens the example.
const THUMBS: [(&str, &[u8]); 13] = [
    (
        "bracket.scad",
        include_bytes!("../assets/examples/bracket.png"),
    ),
    (
        "demo-box.scad",
        include_bytes!("../assets/examples/demo-box.png"),
    ),
    (
        "desk-dock.scad",
        include_bytes!("../assets/examples/desk-dock.png"),
    ),
    ("gear.scad", include_bytes!("../assets/examples/gear.png")),
    (
        "honeycomb-tray.scad",
        include_bytes!("../assets/examples/honeycomb-tray.png"),
    ),
    ("knob.scad", include_bytes!("../assets/examples/knob.png")),
    (
        "lid-box.scad",
        include_bytes!("../assets/examples/lid-box.png"),
    ),
    (
        "marked-parts.scad",
        include_bytes!("../assets/examples/marked-parts.png"),
    ),
    (
        "multicolor-badge.scad",
        include_bytes!("../assets/examples/multicolor-badge.png"),
    ),
    (
        "open-mesh.scad",
        include_bytes!("../assets/examples/open-mesh.png"),
    ),
    (
        "part-selector.scad",
        include_bytes!("../assets/examples/part-selector.png"),
    ),
    (
        "reference-part.scad",
        include_bytes!("../assets/examples/reference-part.png"),
    ),
    ("vase.scad", include_bytes!("../assets/examples/vase.png")),
];

/// The built-in thumbnail of the example `file`.
pub fn thumb(file: &str) -> Option<&'static [u8]> {
    THUMBS.iter().find(|(f, _)| *f == file).map(|(_, png)| *png)
}

/// Writes the files that are missing. A file that exists stays as it is, so
/// the user's edits are not lost.
fn write_missing(dir: &Path) -> io::Result<()> {
    for (path, source) in FILES {
        let path = dir.join(path);
        if path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, source)?;
    }
    Ok(())
}

/// The path of the example `file` in the settings folder. It does not
/// write the file.
pub fn path(file: &str) -> Option<PathBuf> {
    Some(crate::openscad::config_dir()?.join("examples").join(file))
}

/// Returns the path of the example `file`, and writes it first if necessary.
pub fn extract(file: &str) -> io::Result<PathBuf> {
    let path = path(file).ok_or_else(|| io::Error::other("no settings folder"))?;
    if let Some(dir) = path.parent() {
        write_missing(dir)?;
    }
    Ok(path)
}

#[cfg(all(test, feature = "suite"))]
#[path = "../suite/inline/src/examples.rs"]
mod tests;
