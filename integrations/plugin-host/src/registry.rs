//! The packages that the host knows: the builtin plugins of the app binary, and packages in a folder.
//!
//! A package is a manifest and its files (`scad/`, `data/`, `templates/`, `examples/`). The code of a package
//! comes from a [`crate::Loader`].

use cgeocad_plugin_api::{Manifest, ManifestError};
use std::borrow::Cow;
use std::path::PathBuf;

/// One file of a builtin package, embedded in the binary.
#[derive(Clone, Copy, Debug)]
pub struct EmbeddedFile {
    /// The path in the package, with `/`, for example `scad/cgeocad/cabinet.scad`.
    pub path: &'static str,
    /// The bytes.
    pub bytes: &'static [u8],
}

/// Where the files of a package are.
#[derive(Clone, Debug)]
pub enum Files {
    /// In the binary.
    Embedded(&'static [EmbeddedFile]),
    /// In a folder on disk: the folder of `plugin.toml`.
    Dir(PathBuf),
}

impl Files {
    /// The bytes of a file of the package, or `None`.
    pub fn read(&self, path: &str) -> Option<Cow<'static, [u8]>> {
        match self {
            Files::Embedded(list) => list
                .iter()
                .find(|f| f.path == path)
                .map(|f| Cow::Borrowed(f.bytes)),
            Files::Dir(dir) => {
                if path.split('/').any(|p| p == "..") {
                    return None;
                }
                std::fs::read(dir.join(path)).ok().map(Cow::Owned)
            }
        }
    }

    /// The text of a file of the package, or `None`.
    pub fn text(&self, path: &str) -> Option<String> {
        self.read(path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    /// The paths of all files under a folder of the package (`scad`, `data`), sorted.
    pub fn list(&self, dir: &str) -> Vec<String> {
        let start = format!("{}/", dir.trim_end_matches('/'));
        let mut out: Vec<String> = match self {
            Files::Embedded(list) => list
                .iter()
                .filter(|f| f.path.starts_with(&start))
                .map(|f| f.path.to_string())
                .collect(),
            Files::Dir(root) => {
                let mut out = Vec::new();
                walk(&root.join(dir), &start, &mut out);
                out
            }
        };
        out.sort();
        out
    }
}

fn walk(dir: &std::path::Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(list) = std::fs::read_dir(dir) else {
        return;
    };
    for e in list.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let p = e.path();
        if p.is_dir() {
            walk(&p, &format!("{prefix}{name}/"), out);
        } else {
            out.push(format!("{prefix}{name}"));
        }
    }
}

/// A plugin package: the manifest and the files.
#[derive(Clone, Debug)]
pub struct Package {
    /// The manifest.
    pub manifest: Manifest,
    /// The text of `plugin.toml`.
    pub manifest_text: String,
    /// The files.
    pub files: Files,
}

impl Package {
    /// Reads a package from a manifest text and its files.
    pub fn new(manifest_text: &str, files: Files) -> Result<Package, ManifestError> {
        Ok(Package {
            manifest: Manifest::parse(manifest_text)?,
            manifest_text: manifest_text.to_string(),
            files,
        })
    }

    /// Reads the package in a folder with a `plugin.toml`.
    pub fn from_dir(dir: impl Into<PathBuf>) -> Result<Package, String> {
        let dir = dir.into();
        let text = std::fs::read_to_string(dir.join("plugin.toml"))
            .map_err(|e| format!("{}: {e}", dir.join("plugin.toml").display()))?;
        Package::new(&text, Files::Dir(dir)).map_err(|e| e.to_string())
    }

    /// The id of the plugin.
    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    /// The name of the SCAD library file that a model uses: `<cgeocad/NAME.scad>`. It is the plugin id.
    pub fn library_name(&self) -> Option<String> {
        let dir = self
            .manifest
            .scad
            .as_ref()?
            .dir
            .trim_end_matches('/')
            .to_string();
        let file = format!("{dir}/cgeocad/{}.scad", self.manifest.id);
        self.files.read(&file).map(|_| self.manifest.id.clone())
    }

    /// The files of the SCAD library: pairs of the path below `cgeocad/`'s parent and the bytes.
    pub fn library_files(&self) -> Vec<(String, Cow<'static, [u8]>)> {
        let Some(scad) = &self.manifest.scad else {
            return Vec::new();
        };
        let dir = scad.dir.trim_end_matches('/');
        self.files
            .list(dir)
            .into_iter()
            .filter_map(|p| {
                let rel = p.strip_prefix(&format!("{dir}/"))?.to_string();
                self.files.read(&p).map(|b| (rel, b))
            })
            .collect()
    }
}

macro_rules! embed {
    ($id:literal, [$($path:literal),* $(,)?]) => {
        &[$(EmbeddedFile {
            path: $path,
            bytes: include_bytes!(concat!("../../../plugins/", $id, "/", $path)),
        }),*]
    };
}

/// The files of the builtin plugins: all files of `scad/`, `data/`, `templates/` and `examples/`. A test compares
/// this list with the folders on disk.
pub const SLOTTED_ANGLE_FILES: &[EmbeddedFile] = embed!(
    "slotted-angle",
    [
        "scad/cgeocad/slotted-angle.scad",
        "data/profiles.yml",
        "templates/storage-rack.scad",
        "templates/storage-wall.scad",
        "templates/workbench.scad",
        "templates/trolley.scad",
        "examples/storage-room.scad",
    ]
);

/// The files of the cabinet plugin.
pub const CABINET_FILES: &[EmbeddedFile] = embed!(
    "cabinet",
    [
        "scad/cgeocad/cabinet.scad",
        "data/hinges.yml",
        "data/slides.yml",
        "templates/drawer-cabinet.scad",
        "templates/wardrobe.scad",
        "templates/drawers-in-frame.scad",
    ]
);

/// The files of the sheet cutting plugin.
pub const SHEET_CUT_FILES: &[EmbeddedFile] = embed!("sheet-cut", ["data/sheets.yml"]);

/// The files of the price list plugin.
pub const PRICE_LIST_FILES: &[EmbeddedFile] = &[];

/// The files of the sculpt plugin.
pub const SCULPT_FILES: &[EmbeddedFile] = &[];

/// One builtin plugin: the id, the manifest text and the embedded files.
#[derive(Clone, Copy, Debug)]
pub struct Builtin {
    /// The id of the plugin.
    pub id: &'static str,
    /// The text of `plugin.toml`.
    pub manifest: &'static str,
    /// The files of the package.
    pub files: &'static [EmbeddedFile],
}

/// The builtin plugins, in the order of their tabs.
pub const BUILTINS: [Builtin; 5] = [
    Builtin {
        id: "slotted-angle",
        manifest: include_str!("../../../plugins/slotted-angle/plugin.toml"),
        files: SLOTTED_ANGLE_FILES,
    },
    Builtin {
        id: "cabinet",
        manifest: include_str!("../../../plugins/cabinet/plugin.toml"),
        files: CABINET_FILES,
    },
    Builtin {
        id: "sheet-cut",
        manifest: include_str!("../../../plugins/sheet-cut/plugin.toml"),
        files: SHEET_CUT_FILES,
    },
    Builtin {
        id: "price-list",
        manifest: include_str!("../../../plugins/price-list/plugin.toml"),
        files: PRICE_LIST_FILES,
    },
    Builtin {
        id: "sculpt",
        manifest: include_str!("../../../plugins/sculpt/plugin.toml"),
        files: SCULPT_FILES,
    },
];

/// The packages that the host knows, in order. An id is in the list one time.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    packages: Vec<Package>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Registry {
        Registry::default()
    }

    /// The registry of the builtin plugins.
    pub fn builtin() -> Registry {
        let mut r = Registry::new();
        for b in BUILTINS {
            // The manifests are part of the binary. A test makes sure that they read.
            if let Ok(p) = Package::new(b.manifest, Files::Embedded(b.files)) {
                r.add(p);
            }
        }
        r
    }

    /// The builtin package of an id.
    pub fn builtin_package(id: &str) -> Option<Package> {
        let b = BUILTINS.iter().find(|b| b.id == id)?;
        Package::new(b.manifest, Files::Embedded(b.files)).ok()
    }

    /// Adds a package. A package with the same id replaces the old one, at its place.
    pub fn add(&mut self, package: Package) {
        match self.packages.iter_mut().find(|p| p.id() == package.id()) {
            Some(old) => *old = package,
            None => self.packages.push(package),
        }
    }

    /// The packages, in order.
    pub fn packages(&self) -> &[Package] {
        &self.packages
    }

    /// The package of an id.
    pub fn get(&self, id: &str) -> Option<&Package> {
        self.packages.iter().find(|p| p.id() == id)
    }

    /// The package whose SCAD library is `<cgeocad/NAME.scad>`.
    pub fn by_library(&self, name: &str) -> Option<&Package> {
        self.packages
            .iter()
            .find(|p| p.library_name().as_deref() == Some(name))
    }
}
