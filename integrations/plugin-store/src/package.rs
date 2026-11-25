//! The package file `<id>-<version>.cgeocad-plugin`: a zip file.
//!
//! | Path in the zip | Content |
//! |---|---|
//! | `plugin.toml` | The manifest. Always there |
//! | `plugin.wasm` | The module (guest ABI of `cgeocad-plugin-sdk`). Only for `runtime = "wasm"` |
//! | `scad/` | The SCAD library, for example `scad/cgeocad/slotted-angle.scad` |
//! | `data/` | Data files of the manifest |
//! | `templates/`, `examples/` | `.scad` files for the start page |
//! | `docs/`, `README.md`, `LICENSE` | Text for the user |
//!
//! Other paths, absolute paths, `..`, links and folders with special names are refused. The reader has limits for
//! the count of files and the size, so that a small zip cannot fill the disk.
//!
//! [`write_package`] writes the files in name order with a fixed time, so that the same files give the same
//! bytes and the same SHA-256.

use crate::error::StoreError;
use cgeocad_plugin_api::{Manifest, Runtime};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

/// The file extension of a package.
pub const PACKAGE_EXT: &str = "cgeocad-plugin";
/// The most files in a package.
pub const MAX_FILES: usize = 4000;
/// The largest size of all files of a package together, after unpacking.
pub const MAX_UNPACKED: u64 = 256 << 20;

const TOP_FILES: [&str; 4] = ["plugin.toml", "plugin.wasm", "README.md", "LICENSE"];
const TOP_DIRS: [&str; 5] = ["scad", "data", "templates", "examples", "docs"];

/// A package in memory: the manifest and all files by path.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    /// The manifest from `plugin.toml`.
    pub manifest: Manifest,
    /// All files, by their path in the zip (with `/`).
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Package {
    /// The module, if the package has one.
    pub fn wasm(&self) -> Option<&[u8]> {
        self.files.get("plugin.wasm").map(Vec::as_slice)
    }

    /// The file name of the package: `<id>-<version>.cgeocad-plugin`.
    pub fn file_name(&self) -> String {
        package_file_name(&self.manifest.id, &self.manifest.version)
    }
}

/// The file name of a package: `<id>-<version>.cgeocad-plugin`.
pub fn package_file_name(id: &str, version: &str) -> String {
    format!("{id}-{version}.{PACKAGE_EXT}")
}

fn bad(text: impl Into<String>) -> StoreError {
    StoreError::new("package", text)
}

/// Checks a path of a package file. Gives the reason when the path is refused.
pub fn check_path(path: &str) -> Result<(), String> {
    if path.is_empty() || path.len() > 255 {
        return Err("an empty or long path".into());
    }
    if path.contains('\\') || path.contains(':') || path.contains('\0') {
        return Err(format!("`{path}` has a character that is not permitted"));
    }
    if path.starts_with('/') {
        return Err(format!("`{path}` is an absolute path"));
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == ".." || p.starts_with('.'))
    {
        return Err(format!("`{path}` has an empty, hidden or `..` part"));
    }
    let ok = match parts.as_slice() {
        [one] => TOP_FILES.contains(one),
        [dir, ..] => TOP_DIRS.contains(dir),
        [] => false,
    };
    if ok {
        Ok(())
    } else {
        Err(format!("`{path}` is not a permitted place in a package"))
    }
}

/// Reads and checks a package: the paths, the limits and the manifest.
pub fn read_package(bytes: &[u8]) -> Result<Package, StoreError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| bad(format!("The package is not a zip file: {e}")))?;
    if zip.len() > MAX_FILES {
        return Err(bad(format!("The package has more than {MAX_FILES} files.")));
    }
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut f = zip
            .by_index(i)
            .map_err(|e| bad(format!("The package is damaged: {e}")))?;
        let name = f
            .name()
            .map_err(|e| bad(format!("A file name is not correct: {e}")))?
            .into_owned();
        if f.is_dir() {
            continue;
        }
        if f.is_symlink() {
            return Err(bad(format!("`{name}` is a link. Links are not permitted.")));
        }
        check_path(&name).map_err(|e| bad(format!("The package has {e}.")))?;
        let size = f.size();
        total = total.saturating_add(size);
        if total > MAX_UNPACKED {
            return Err(bad("The package is too large when unpacked."));
        }
        let mut data = Vec::new();
        // Read one byte more than the size in the header, so that a false header cannot fill the memory.
        (&mut f)
            .take(size + 1)
            .read_to_end(&mut data)
            .map_err(|e| bad(format!("`{name}` is damaged: {e}")))?;
        if data.len() as u64 != size {
            return Err(bad(format!(
                "`{name}` has another size than its header says."
            )));
        }
        if files.insert(name.clone(), data).is_some() {
            return Err(bad(format!("`{name}` occurs two times.")));
        }
    }
    let toml = files
        .get("plugin.toml")
        .ok_or_else(|| bad("The package has no plugin.toml."))?;
    let text = std::str::from_utf8(toml).map_err(|_| bad("plugin.toml is not UTF-8 text."))?;
    let manifest = Manifest::parse(text).map_err(|e| StoreError::new("manifest", e.to_string()))?;
    if manifest.runtime == Runtime::Wasm && !files.contains_key("plugin.wasm") {
        return Err(bad(
            "The manifest says `wasm`, but the package has no plugin.wasm.",
        ));
    }
    if manifest.runtime == Runtime::Builtin || manifest.runtime == Runtime::Process {
        return Err(StoreError::new(
            "manifest",
            "A store package can hold only `wasm` or `none` plugins.",
        ));
    }
    Ok(Package { manifest, files })
}

/// Writes a package from files by path. The paths must pass [`check_path`]. The same files give the same bytes.
pub fn write_package(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, StoreError> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);
    for (path, data) in files {
        check_path(path).map_err(|e| bad(format!("A package cannot have {e}.")))?;
        zip.start_file(path.as_str(), options)
            .and_then(|()| zip.write_all(data).map_err(Into::into))
            .map_err(|e| bad(format!("zip: {e}")))?;
    }
    let out = zip.finish().map_err(|e| bad(format!("zip: {e}")))?;
    Ok(out.into_inner())
}
