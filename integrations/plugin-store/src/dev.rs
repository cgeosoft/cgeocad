//! `cgeocad plugin dev <folder>`: a plugin from a folder of its author, loaded again after each change.
//!
//! The folder has the layout of a package (`plugin.toml`, `scad/`, `data/`, ...). The module is `plugin.wasm` in
//! the folder, or a file that the author gives (for example the output of `scripts/build-plugins.sh`). The app
//! calls [`DevPlugin::changes`] from time to time and loads the plugin again when it gives files. A dev plugin has
//! no signature check: the user chose the folder. The SCAD check gives findings, not a refusal.

use crate::error::StoreError;
use crate::package::{Package, check_path, read_package, write_package};
use crate::scad_check::{ScadFinding, check_scad};
use crate::store::check_contents;
use cgeocad_plugin_api::Manifest;
use cgeocad_plugin_sdk::hash::sha256;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A plugin in a folder.
#[derive(Clone, Debug)]
pub struct DevPlugin {
    dir: PathBuf,
    wasm: Option<PathBuf>,
    snapshot: BTreeMap<String, [u8; 32]>,
}

/// Reads the package files of a folder: the paths that a package permits. `target/` and hidden files are not read.
fn package_files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, StoreError> {
    let mut out = BTreeMap::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let list =
            std::fs::read_dir(dir.join(&rel)).map_err(|e| StoreError::io("dev folder", e))?;
        for e in list.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = if rel.as_os_str().is_empty() {
                name.clone()
            } else {
                format!("{}/{name}", rel.to_string_lossy().replace('\\', "/"))
            };
            let kind = e.file_type().map_err(|e| StoreError::io("dev folder", e))?;
            if kind.is_dir() {
                if !name.starts_with('.') && name != "target" {
                    stack.push(PathBuf::from(&path));
                }
            } else if kind.is_file() && check_path(&path).is_ok() {
                let data = std::fs::read(e.path()).map_err(|e| StoreError::io(&path, e))?;
                out.insert(path, data);
            }
        }
    }
    Ok(out)
}

/// Makes a store package from a plugin folder and its module: the package files of the folder, `plugin.wasm`,
/// and `plugin.toml` with `runtime = "wasm"` (or `"none"` without a module). The package must pass the content
/// checks of the store, the SCAD check too. Gives the package and its bytes.
pub fn pack_folder(dir: &Path, wasm: Option<&Path>) -> Result<(Package, Vec<u8>), StoreError> {
    let dev = DevPlugin::open(dir, wasm.map(Path::to_path_buf))?;
    let mut files = dev.files()?;
    if wasm.is_none() {
        files.remove("plugin.wasm");
    }
    let runtime = if files.contains_key("plugin.wasm") {
        "wasm"
    } else {
        "none"
    };
    let toml = String::from_utf8_lossy(&files["plugin.toml"]).into_owned();
    let mut done = false;
    let mut text: String = toml
        .lines()
        .map(|l| {
            if !done && l.trim_start().starts_with("runtime") && l.contains('=') {
                done = true;
                format!("runtime = \"{runtime}\"\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    if !done {
        text = format!("runtime = \"{runtime}\"\n{text}");
    }
    files.insert("plugin.toml".into(), text.into_bytes());
    let bytes = write_package(&files)?;
    let package = read_package(&bytes)?;
    check_contents(&package)?;
    Ok((package, bytes))
}

impl DevPlugin {
    /// Opens a plugin folder. `wasm` is the module file when it is not `plugin.wasm` in the folder.
    pub fn open(dir: impl Into<PathBuf>, wasm: Option<PathBuf>) -> Result<DevPlugin, StoreError> {
        let mut p = DevPlugin {
            dir: dir.into(),
            wasm,
            snapshot: BTreeMap::new(),
        };
        p.manifest()?;
        p.snapshot = p.hashes()?;
        Ok(p)
    }

    /// The folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// All files of the plugin by package path. The module is at `plugin.wasm`.
    pub fn files(&self) -> Result<BTreeMap<String, Vec<u8>>, StoreError> {
        let mut files = package_files(&self.dir)?;
        if let Some(w) = &self.wasm {
            let data = std::fs::read(w).map_err(|e| StoreError::io("the module", e))?;
            files.insert("plugin.wasm".into(), data);
        }
        Ok(files)
    }

    /// The manifest, read again from the folder.
    pub fn manifest(&self) -> Result<Manifest, StoreError> {
        let text = std::fs::read_to_string(self.dir.join("plugin.toml"))
            .map_err(|e| StoreError::io("plugin.toml", e))?;
        Manifest::parse(&text).map_err(|e| StoreError::new("manifest", e.to_string()))
    }

    /// The module, if there is one.
    pub fn wasm(&self) -> Option<Vec<u8>> {
        let path = self
            .wasm
            .clone()
            .unwrap_or_else(|| self.dir.join("plugin.wasm"));
        std::fs::read(path).ok()
    }

    /// The findings of the SCAD check. A store package with findings is refused.
    pub fn scad_findings(&self) -> Result<Vec<ScadFinding>, StoreError> {
        Ok(check_scad(&self.files()?, &self.manifest()?.id))
    }

    fn hashes(&self) -> Result<BTreeMap<String, [u8; 32]>, StoreError> {
        Ok(self
            .files()?
            .into_iter()
            .map(|(k, v)| (k, sha256(&v)))
            .collect())
    }

    /// The files that changed, were added or were removed since the last call (or since `open`), sorted.
    pub fn changes(&mut self) -> Result<Vec<String>, StoreError> {
        let now = self.hashes()?;
        let mut out: Vec<String> = now
            .iter()
            .filter(|(k, h)| self.snapshot.get(*k) != Some(h))
            .map(|(k, _)| k.clone())
            .chain(
                self.snapshot
                    .keys()
                    .filter(|k| !now.contains_key(*k))
                    .cloned(),
            )
            .collect();
        out.sort();
        self.snapshot = now;
        Ok(out)
    }
}
