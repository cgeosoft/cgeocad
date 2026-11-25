//! A local index and plugins from a folder, and the fetch callback.
//!
//! [`index_from_folder`] makes the index
//! of the packages in a folder (the script `scripts/make-plugin-index.sh` uses it). [`FolderFetch`] reads the
//! relative URLs of such an index from the folder, so that no network is needed.

use crate::error::StoreError;
use crate::index::{INDEX_VERSION, Index, IndexPlugin, IndexVersion};
use crate::package::{PACKAGE_EXT, read_package};
use crate::store::check_contents;
use cgeocad_plugin_sdk::hash::sha256_hex;
use cgeocad_scene::Version;
use std::path::{Path, PathBuf};

/// Gets the bytes at a URL. The app gives a function that uses its HTTP client. Tests give a closure.
pub trait Fetch {
    /// Gets the bytes at `url`.
    fn fetch(&mut self, url: &str) -> Result<Vec<u8>, StoreError>;
}

impl<F: FnMut(&str) -> Result<Vec<u8>, StoreError>> Fetch for F {
    fn fetch(&mut self, url: &str) -> Result<Vec<u8>, StoreError> {
        self(url)
    }
}

/// Reads URLs from a folder: a relative URL (or the last part of a URL) is a file name in the folder.
#[derive(Clone, Debug)]
pub struct FolderFetch {
    /// The folder.
    pub dir: PathBuf,
}

impl Fetch for FolderFetch {
    fn fetch(&mut self, url: &str) -> Result<Vec<u8>, StoreError> {
        let name = url.rsplit('/').next().unwrap_or(url);
        if name.is_empty() || name.starts_with('.') || name.contains('\\') {
            return Err(StoreError::new(
                "fetch",
                format!("`{url}` is not a file name."),
            ));
        }
        std::fs::read(self.dir.join(name))
            .map_err(|e| StoreError::new("fetch", format!("{url}: {e}")))
    }
}

/// Makes an index of the packages `*.cgeocad-plugin` in a folder. A file `<package>.minisig` next to a package
/// gives its signature. The URLs are the file names, thus relative to the index.
pub fn index_from_folder(dir: &Path) -> Result<Index, StoreError> {
    let list = std::fs::read_dir(dir).map_err(|e| StoreError::io("the package folder", e))?;
    let mut files: Vec<PathBuf> = list
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == PACKAGE_EXT))
        .collect();
    files.sort();
    let mut index = Index {
        cgeocad_plugin_index: INDEX_VERSION,
        plugins: Vec::new(),
    };
    for path in files {
        let bytes = std::fs::read(&path).map_err(|e| StoreError::io("a package", e))?;
        let package = read_package(&bytes)?;
        check_contents(&package)?;
        let m = &package.manifest;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        let mut sig_path = path.clone().into_os_string();
        sig_path.push(".minisig");
        let signature = std::fs::read_to_string(&sig_path).unwrap_or_default();
        let entry = IndexVersion {
            version: m.version.clone(),
            api: m.api.clone(),
            url: name,
            sha256: sha256_hex(&bytes),
            size: bytes.len() as u64,
            license: m.license.clone(),
            signature,
        };
        match index.plugins.iter_mut().find(|p| p.id == m.id) {
            Some(p) => p.versions.push(entry),
            None => index.plugins.push(IndexPlugin {
                id: m.id.clone(),
                name: m.name.clone(),
                description: m.description.clone(),
                versions: vec![entry],
            }),
        }
    }
    for p in &mut index.plugins {
        p.versions.sort_by_key(|v| {
            v.version
                .parse::<Version>()
                .unwrap_or(Version::new(0, 0, 0))
        });
    }
    index.plugins.sort_by(|a, b| a.id.cmp(&b.id));
    index.check()?;
    Ok(index)
}
