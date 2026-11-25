//! The plugin index `plugins/index-1.json` (PLAN.md section 7, "Life of a plugin", step 1).
//!
//! The index is a static file on the website. Its JSON Schema is
//! `extras/website/public/schema/plugin-index-1.json`. Example:
//!
//! ```json
//! {
//!   "cocad_plugin_index": 1,
//!   "plugins": [
//!     {
//!       "id": "slotted-angle",
//!       "name": "Slotted angle",
//!       "description": "Frames and racks from slotted angle, with beam cut plans.",
//!       "versions": [
//!         {
//!           "version": "0.1.0",
//!           "api": "0.1",
//!           "url": "slotted-angle-0.1.0.cocad-plugin",
//!           "sha256": "<64 hex digits>",
//!           "size": 123456,
//!           "license": "MIT",
//!           "signature": "untrusted comment: ...\n...\ntrusted comment: ...\n...\n"
//!         }
//!       ]
//!     }
//!   ]
//! }
//! ```
//!
//! A `url` without a scheme is relative to the URL of the index. The signature is the text of a minisign
//! signature file of the package.

use crate::error::StoreError;
use cocad_plugin_api::compatible;
use cocad_scene::{Version, VersionReq};
use serde::{Deserialize, Serialize};

/// The format version of the index.
pub const INDEX_VERSION: u64 = 1;

/// The file name of the index on the website.
pub const INDEX_FILE: &str = "index-1.json";

/// The index of the store.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Index {
    /// The format version: 1.
    pub cocad_plugin_index: u64,
    /// The plugins.
    #[serde(default)]
    pub plugins: Vec<IndexPlugin>,
}

/// One plugin of the index.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct IndexPlugin {
    /// The plugin id.
    pub id: String,
    /// The name for the user.
    #[serde(default)]
    pub name: String,
    /// One sentence about the plugin.
    #[serde(default)]
    pub description: String,
    /// The published versions.
    #[serde(default)]
    pub versions: Vec<IndexVersion>,
}

/// One published version of a plugin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct IndexVersion {
    /// The version `a.b.c`.
    pub version: String,
    /// The contract version that the plugin uses, for example `0.1`.
    pub api: String,
    /// The URL of the package. Relative to the URL of the index when it has no scheme.
    pub url: String,
    /// The SHA-256 of the package: 64 lower case hex digits.
    pub sha256: String,
    /// The size of the package in bytes.
    pub size: u64,
    /// The licence, for example `MIT`.
    #[serde(default)]
    pub license: String,
    /// The text of the minisign signature of the package. Empty: not signed.
    #[serde(default)]
    pub signature: String,
}

/// Tells if a text is a plugin id: 1 to 64 characters `a-z`, `0-9` and `-`, starting with a letter.
pub fn is_plugin_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// Tells if a text is 64 lower case hex digits.
pub fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn bad(text: String) -> StoreError {
    StoreError::new("index", text)
}

impl IndexVersion {
    /// The version as numbers.
    pub fn parsed(&self) -> Result<Version, StoreError> {
        self.version.parse().map_err(bad)
    }
}

impl IndexPlugin {
    /// The newest version that the range accepts and that this host can load.
    pub fn newest(&self, range: Option<&VersionReq>, host_contract: &str) -> Option<&IndexVersion> {
        self.versions
            .iter()
            .filter(|v| compatible(host_contract, &v.api))
            .filter_map(|v| Some((v.parsed().ok()?, v)))
            .filter(|(n, _)| range.is_none_or(|r| r.matches(n)))
            .max_by_key(|(n, _)| *n)
            .map(|(_, v)| v)
    }

    /// The entry of one version.
    pub fn version(&self, version: &Version) -> Option<&IndexVersion> {
        self.versions
            .iter()
            .find(|v| v.parsed().ok().as_ref() == Some(version))
    }
}

impl Index {
    /// Reads an index and checks it: the format version, the ids, the versions and the hashes.
    pub fn parse(text: &str) -> Result<Index, StoreError> {
        let index: Index = serde_json::from_str(text)
            .map_err(|e| bad(format!("The plugin index is not correct: {e}")))?;
        index.check()?;
        Ok(index)
    }

    /// Checks the values of the index.
    pub fn check(&self) -> Result<(), StoreError> {
        if self.cocad_plugin_index != INDEX_VERSION {
            return Err(bad(format!(
                "The plugin index has the version {}. This CoCAD reads the version {INDEX_VERSION}.",
                self.cocad_plugin_index
            )));
        }
        let mut ids: Vec<&str> = Vec::new();
        for p in &self.plugins {
            if !is_plugin_id(&p.id) {
                return Err(bad(format!("`{}` is not a plugin id.", p.id)));
            }
            if ids.contains(&p.id.as_str()) {
                return Err(bad(format!("The plugin `{}` occurs two times.", p.id)));
            }
            ids.push(&p.id);
            let mut seen: Vec<Version> = Vec::new();
            for v in &p.versions {
                let n = v
                    .parsed()
                    .map_err(|e| bad(format!("plugin `{}`: {}", p.id, e.text)))?;
                if seen.contains(&n) {
                    return Err(bad(format!("`{}` {n} occurs two times.", p.id)));
                }
                seen.push(n);
                if !is_sha256(&v.sha256) {
                    return Err(bad(format!(
                        "`{}` {n}: `sha256` must be 64 lower case hex digits.",
                        p.id
                    )));
                }
                let relative = !v.url.contains("://");
                if v.url.is_empty()
                    || (relative && (v.url.starts_with('/') || v.url.contains("..")))
                    || (!relative && !v.url.starts_with("https://"))
                {
                    return Err(bad(format!(
                        "`{}` {n}: the URL must be https or a plain relative path.",
                        p.id
                    )));
                }
            }
        }
        Ok(())
    }

    /// The plugin with this id.
    pub fn plugin(&self, id: &str) -> Option<&IndexPlugin> {
        self.plugins.iter().find(|p| p.id == id)
    }

    /// The index as JSON text, with two spaces of indent.
    pub fn to_text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }
}

/// The URL of a package: `url` itself when it has a scheme, else `url` relative to the folder of `index_url`.
pub fn resolve_url(index_url: &str, url: &str) -> String {
    if url.contains("://") {
        return url.to_string();
    }
    match index_url.rfind('/') {
        Some(i) => format!("{}{}", &index_url[..=i], url.trim_start_matches("./")),
        None => url.to_string(),
    }
}
