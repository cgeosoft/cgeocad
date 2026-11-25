//! The installed plugins in `<data>/plugins/<id>/<version>/`.
//!
//! An install happens only on a click of the user, never when a file opens. An install does not run plugin
//! code: it checks and unpacks files. More than one version of a plugin can exist side by side.
//!
//! Each version folder has the unpacked files of the package and the file `.install.json` with the SHA-256 and the
//! size of the package. The lock file of a project records this SHA-256.

use crate::error::StoreError;
use crate::index::{IndexVersion, is_plugin_id};
use crate::package::{Package, read_package};
use crate::scad_check::check_scad;
use crate::sign::{PublicKey, verify};
use cgeocad_plugin_api::{CONTRACT_VERSION, Manifest, compatible};
use cgeocad_plugin_sdk::hash::sha256_hex;
use cgeocad_scene::Version;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file in a version folder with the facts of the install.
pub const INSTALL_FILE: &str = ".install.json";

/// The facts of an install, in [`INSTALL_FILE`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallInfo {
    /// The SHA-256 of the package.
    pub sha256: String,
    /// The size of the package in bytes.
    pub size: u64,
    /// `true` when the store checked a signature.
    pub signed: bool,
}

/// One installed version of a plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    /// The manifest.
    pub manifest: Manifest,
    /// The version.
    pub version: Version,
    /// The facts of the install.
    pub info: InstallInfo,
    /// The version folder.
    pub dir: PathBuf,
}

impl Installed {
    /// The plugin id.
    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    /// The folder of the SCAD library: give it to OpenSCAD on the library path. `None` when the plugin has none.
    pub fn scad_dir(&self) -> Option<PathBuf> {
        let scad = self.manifest.scad.as_ref()?;
        let dir = if scad.dir.is_empty() {
            "scad"
        } else {
            &scad.dir
        };
        Some(self.dir.join(dir))
    }

    /// The bytes of the module, for the `wasm` loader.
    pub fn wasm(&self) -> Result<Vec<u8>, StoreError> {
        std::fs::read(self.dir.join("plugin.wasm")).map_err(|e| StoreError::io("plugin.wasm", e))
    }

    /// Tells if this host can load the plugin.
    pub fn compatible(&self) -> bool {
        compatible(CONTRACT_VERSION, &self.manifest.api)
    }
}

/// What an install must agree with: the entry of the index and the store key.
#[derive(Clone, Copy, Debug)]
pub struct Expect<'a> {
    /// The plugin id.
    pub id: &'a str,
    /// The entry of the index.
    pub entry: &'a IndexVersion,
    /// The public key of the store.
    pub key: &'a PublicKey,
}

/// The plugin store on the disk.
#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
}

/// Checks the bytes of a package against the index entry and the key, and reads it. Nothing is written.
pub fn check_package(bytes: &[u8], expect: &Expect) -> Result<Package, StoreError> {
    let e = expect.entry;
    if bytes.len() as u64 != e.size {
        return Err(StoreError::new(
            "size",
            format!(
                "The package has {} bytes. The index says {}.",
                bytes.len(),
                e.size
            ),
        ));
    }
    let sha = sha256_hex(bytes);
    if sha != e.sha256 {
        return Err(StoreError::new(
            "hash",
            "The package is not the file of the index (another SHA-256). The install stopped.",
        ));
    }
    verify(expect.key, bytes, &e.signature)?;
    let package = read_package(bytes)?;
    let m = &package.manifest;
    if m.id != expect.id || m.version != e.version {
        return Err(StoreError::new(
            "manifest",
            format!(
                "The package holds `{}` {}, but the index says `{}` {}.",
                m.id, m.version, expect.id, e.version
            ),
        ));
    }
    if m.api != e.api {
        return Err(StoreError::new(
            "manifest",
            "The contract version of the package does not agree with the index.",
        ));
    }
    check_contents(&package)?;
    Ok(package)
}

/// The checks of a package that do not need the index: the id, the version, the contract and the SCAD library.
pub fn check_contents(package: &Package) -> Result<(), StoreError> {
    let m = &package.manifest;
    if !is_plugin_id(&m.id) {
        return Err(StoreError::new(
            "manifest",
            format!("`{}` is not a plugin id.", m.id),
        ));
    }
    m.version
        .parse::<Version>()
        .map_err(|e| StoreError::new("manifest", e))?;
    if !compatible(CONTRACT_VERSION, &m.api) {
        return Err(StoreError::new(
            "contract",
            format!(
                "The plugin needs the contract {}. This CgeoCAD has the contract {CONTRACT_VERSION}.",
                m.api
            ),
        ));
    }
    let findings = check_scad(&package.files, &m.id);
    if let Some(f) = findings.first() {
        return Err(StoreError::new(
            "scad",
            format!(
                "{}:{}: {} ({} problems)",
                f.file,
                f.line,
                f.text,
                findings.len()
            ),
        ));
    }
    Ok(())
}

impl Store {
    /// A store in the folder `root`, normally `<data>/plugins`. The folder is made on the first install.
    pub fn new(root: impl Into<PathBuf>) -> Store {
        Store { root: root.into() }
    }

    /// The folder of the store.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder of one version.
    pub fn version_dir(&self, id: &str, version: &Version) -> PathBuf {
        self.root.join(id).join(version.to_string())
    }

    /// Checks a downloaded package against the index and the key, and installs it. A version that is installed
    /// with the same SHA-256 gives the installed version again.
    pub fn install(&self, bytes: &[u8], expect: &Expect) -> Result<Installed, StoreError> {
        let package = check_package(bytes, expect)?;
        self.unpack(&package, bytes, true)
    }

    /// Installs a package without an index and a signature: for a plugin of a local folder that the user chose
    /// (`cgeocad plugin install <file>` with `--unsigned`, and tests). The content checks still apply.
    pub fn install_unsigned(&self, bytes: &[u8]) -> Result<Installed, StoreError> {
        let package = read_package(bytes)?;
        check_contents(&package)?;
        self.unpack(&package, bytes, false)
    }

    fn unpack(&self, p: &Package, bytes: &[u8], signed: bool) -> Result<Installed, StoreError> {
        let id = &p.manifest.id;
        let version: Version = p
            .manifest
            .version
            .parse()
            .map_err(|e| StoreError::new("manifest", e))?;
        let info = InstallInfo {
            sha256: sha256_hex(bytes),
            size: bytes.len() as u64,
            signed,
        };
        let dir = self.version_dir(id, &version);
        if dir.exists() {
            let old = self.get(id, &version)?;
            if old.info.sha256 == info.sha256 {
                return Ok(old);
            }
            return Err(StoreError::new(
                "exists",
                format!(
                    "`{id}` {version} is installed already with other content. Remove it first."
                ),
            ));
        }
        let parent = self.root.join(id);
        let tmp = parent.join(format!(".tmp-{version}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let write = || -> std::io::Result<()> {
            for (path, data) in &p.files {
                let to = tmp.join(path);
                if let Some(d) = to.parent() {
                    std::fs::create_dir_all(d)?;
                }
                std::fs::write(to, data)?;
            }
            let info = serde_json::to_vec_pretty(&info).unwrap_or_default();
            std::fs::write(tmp.join(INSTALL_FILE), info)?;
            std::fs::rename(&tmp, &dir)
        };
        if let Err(e) = write() {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(StoreError::io("install", e));
        }
        self.get(id, &version)
    }

    /// One installed version.
    pub fn get(&self, id: &str, version: &Version) -> Result<Installed, StoreError> {
        let dir = self.version_dir(id, version);
        let read = |name: &str| {
            std::fs::read_to_string(dir.join(name)).map_err(|e| {
                StoreError::new(
                    "not-found",
                    format!("`{id}` {version} is not installed: {e}"),
                )
            })
        };
        let manifest = Manifest::parse(&read("plugin.toml")?)
            .map_err(|e| StoreError::new("manifest", e.to_string()))?;
        let info: InstallInfo = serde_json::from_str(&read(INSTALL_FILE)?)
            .map_err(|e| StoreError::new("package", format!("{INSTALL_FILE}: {e}")))?;
        Ok(Installed {
            manifest,
            version: *version,
            info,
            dir,
        })
    }

    /// The installed versions of a plugin, the oldest first.
    pub fn versions(&self, id: &str) -> Vec<Installed> {
        let Ok(list) = std::fs::read_dir(self.root.join(id)) else {
            return Vec::new();
        };
        let mut out: Vec<Installed> = list
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.parse::<Version>().ok())
            .filter_map(|v| self.get(id, &v).ok())
            .collect();
        out.sort_by_key(|i| i.version);
        out
    }

    /// The ids of all installed plugins, sorted.
    pub fn ids(&self) -> Vec<String> {
        let Ok(list) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut out: Vec<String> = list
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .filter(|id| is_plugin_id(id) && !self.versions(id).is_empty())
            .collect();
        out.sort();
        out
    }

    /// Removes one installed version. A project that locks it must choose another version.
    pub fn remove(&self, id: &str, version: &Version) -> Result<(), StoreError> {
        if !is_plugin_id(id) {
            return Err(StoreError::new(
                "not-found",
                format!("`{id}` is not a plugin id."),
            ));
        }
        let dir = self.version_dir(id, version);
        if !dir.join(INSTALL_FILE).exists() {
            return Err(StoreError::new(
                "not-found",
                format!("`{id}` {version} is not installed."),
            ));
        }
        std::fs::remove_dir_all(&dir).map_err(|e| StoreError::io("remove", e))?;
        let _ = std::fs::remove_dir(self.root.join(id));
        Ok(())
    }
}
