//! The installed plugins of the store in the session.
//!
//! - The installed versions live in `<data>/plugins/<id>/<version>/` ([`store_dir`]).
//! - [`register`] lets each plugin host find an installed version that a model or project names. A newer
//!   installed version never replaces the version that a model names.
//! - [`available`] gives the builtin and the installed versions of a plugin, for the version choice of a
//!   project (ranges and lock file).
//! - [`set_model_version`] writes a version to `plugins` of the data of a model: the user accepts an update for this
//!   model only, or goes back one step.
//!
//! - [`local_index`], [`read_key`] and [`install_local`] install a version from a folder on the computer: the
//!   command `plugin install` and the install window of the Settings call them.
//!
//! An install never includes a plugin in a model.

use anyhow::{Context, Result, bail};
use cgeocad_params::definition::Definition;
use cgeocad_plugin_host::{Package, Registry, register_package_source};
use cgeocad_plugin_store::cli::{self, Source};
use cgeocad_plugin_store::index::INDEX_FILE;
use cgeocad_plugin_store::local::{FolderFetch, index_from_folder};
use cgeocad_plugin_store::{Index, Installed, PublicKey, Store};
use cgeocad_scene::{Version, VersionReq};
use cgeocad_store::DefPlace;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The folder of the data of the user: `%APPDATA%\cgeocad\data` on Windows, `~/Library/Application Support/cgeocad`
/// on macOS, else `$XDG_DATA_HOME/cgeocad` or `~/.local/share/cgeocad`.
pub fn data_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
            .join("cgeocad")
            .join("data")
    } else if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/cgeocad")
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?
            .join("cgeocad")
    };
    Some(base)
}

static STORE_DIR: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

/// Sets another folder for the installed plugins, for tests and portable installs. `None`: the normal folder.
pub fn set_store_dir(dir: Option<PathBuf>) {
    *STORE_DIR.write().unwrap_or_else(|e| e.into_inner()) = dir;
}

/// The folder of the installed plugins: `<data>/plugins`, or the folder of [`set_store_dir`].
pub fn store_dir() -> Option<PathBuf> {
    if let Some(d) = STORE_DIR.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return Some(d);
    }
    Some(data_dir()?.join("plugins"))
}

/// The store of the installed plugins. `None` when the system has no data folder.
pub fn store() -> Option<Store> {
    store_dir().map(Store::new)
}

/// The host package of an installed version.
pub fn installed_package(id: &str, version: &str) -> Option<Package> {
    let v: Version = version.parse().ok()?;
    let installed = store()?.get(id, &v).ok()?;
    if !installed.compatible() {
        return None;
    }
    Package::from_dir(&installed.dir).ok()
}

/// Lets each plugin host that is made later find the installed versions. The app calls it one time at the start.
pub fn register() {
    register_package_source(Arc::new(installed_package));
}

/// Where a version of a plugin comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Compiled into the app.
    Builtin,
    /// Installed from the store, with the SHA-256 of its package.
    Installed { sha256: String, dir: PathBuf },
}

/// One version of a plugin that CgeoCAD has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Available {
    pub version: Version,
    pub origin: Origin,
}

/// The versions of a plugin that CgeoCAD has, builtin and installed, the oldest first. An installed version that
/// is equal to the builtin version is not listed two times: the builtin one wins.
pub fn available(id: &str) -> Vec<Available> {
    let mut out: Vec<Available> = Vec::new();
    if let Some(v) = Registry::builtin_package(id).and_then(|p| p.manifest.version.parse().ok()) {
        out.push(Available {
            version: v,
            origin: Origin::Builtin,
        });
    }
    if let Some(s) = store() {
        for i in s.versions(id) {
            if i.compatible() && !out.iter().any(|a| a.version == i.version) {
                out.push(Available {
                    version: i.version,
                    origin: Origin::Installed {
                        sha256: i.info.sha256.clone(),
                        dir: i.dir.clone(),
                    },
                });
            }
        }
    }
    out.sort_by_key(|a| a.version);
    out
}

/// The newest version that CgeoCAD has in a range.
pub fn newest_in(id: &str, range: &VersionReq) -> Option<Available> {
    available(id)
        .into_iter()
        .rfind(|a| range.matches(&a.version))
}

/// The host package of a version that CgeoCAD has.
pub fn package_of(id: &str, version: &str) -> Option<Package> {
    Registry::builtin_package(id)
        .filter(|p| p.manifest.version == version)
        .or_else(|| installed_package(id, version))
}

/// The version that `plugin update` gives a model: the newest version that CgeoCAD has (`back` false), or the
/// version before the present one (`back` true).
pub fn next_version(id: &str, present: &str, back: bool) -> Option<Version> {
    let present: Version = present.parse().ok()?;
    let list = available(id);
    if back {
        list.iter().rev().map(|a| a.version).find(|v| *v < present)
    } else {
        list.last().map(|a| a.version).filter(|v| *v > present)
    }
}

/// Writes the version of a plugin to `plugins` of the data of a model. The model must include the plugin
/// already: this changes a version, it does not include a plugin. Gives the old version.
pub fn set_model_version(place: &DefPlace, id: &str, version: &Version) -> Result<String> {
    let def: Definition = cgeocad_store::definition::load(place)?;
    let Some(old) = def
        .plugins
        .iter()
        .find(|(k, _)| k == id)
        .map(|(_, v)| v.clone())
    else {
        bail!("{} does not include the plugin {id}", place.label());
    };
    if package_of(id, &version.to_string()).is_none() {
        bail!("CgeoCAD has no version {version} of {id}");
    }
    let mut new = def.clone();
    for p in new.plugins.iter_mut() {
        if p.0 == id {
            p.1 = version.to_string();
        }
    }
    cgeocad_store::definition::write_plugins(place, &new)?;
    Ok(old)
}

/// The file of the public key of the store: `<config>/plugin-key.pub`.
pub fn key_file() -> Option<PathBuf> {
    cgeocad_store::config_dir().map(|c| c.join("plugin-key.pub"))
}

/// Reads the public key of the store from `path`.
pub fn read_key(path: &Path) -> Result<PublicKey> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    PublicKey::parse(&text).map_err(|e| anyhow::anyhow!("{e}"))
}

/// The index of a local source and the folder of its packages. The source is an index file, or a folder with
/// `index-1.json` or with packages. A URL gives an error: CgeoCAD has no download from the internet.
pub fn local_index(path: &Path) -> Result<(Index, PathBuf)> {
    let arg = path.display().to_string();
    if arg.contains("://") {
        bail!("this CgeoCAD installs only from a local index file or folder, not from a URL");
    }
    let (text, dir) = if path.is_dir() {
        let file = path.join(INDEX_FILE);
        if file.exists() {
            (std::fs::read_to_string(&file)?, path.to_path_buf())
        } else {
            let i = index_from_folder(path).map_err(|e| anyhow::anyhow!("{e}"))?;
            return Ok((i, path.to_path_buf()));
        }
    } else {
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        (
            std::fs::read_to_string(path).with_context(|| format!("cannot read {arg}"))?,
            dir,
        )
    };
    Ok((
        Index::parse(&text).map_err(|e| anyhow::anyhow!("{e}"))?,
        dir,
    ))
}

/// Installs the newest version of `id` in `range` from a local index, with the checks of the store: size,
/// SHA-256, signature, contract and SCAD library. Only on a request of the user. No model changes.
pub fn install_local(
    index: &Index,
    dir: &Path,
    id: &str,
    range: Option<&VersionReq>,
    key: &PublicKey,
) -> Result<Installed> {
    let store = store().context("this system has no data folder for plugins")?;
    let mut fetch = FolderFetch {
        dir: dir.to_path_buf(),
    };
    let mut source = Source {
        index,
        index_url: INDEX_FILE,
        fetch: &mut fetch,
        key,
    };
    cli::install(&store, &mut source, id, range).map_err(|e| anyhow::anyhow!("{e}"))
}
