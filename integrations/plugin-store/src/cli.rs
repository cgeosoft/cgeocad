//! The functions behind `cgeocad plugin list`, `install`, `update` and `remove`. The interface parses the arguments and prints the result. `cgeocad plugin dev` is in [`crate::dev`].

use crate::error::StoreError;
use crate::index::{Index, resolve_url};
use crate::local::Fetch;
use crate::sign::PublicKey;
use crate::store::{Expect, Installed, Store};
use crate::versions::update_available;
use cgeocad_plugin_api::CONTRACT_VERSION;
use cgeocad_scene::{Version, VersionReq};

/// One row of `cgeocad plugin list`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRow {
    /// The plugin id.
    pub id: String,
    /// The name for the user.
    pub name: String,
    /// The installed versions, the oldest first.
    pub installed: Vec<Version>,
    /// The newest version in the index that this host can load.
    pub latest: Option<Version>,
    /// The newest version in the index when it is newer than all installed versions: the update badge.
    pub update: Option<Version>,
}

/// The installed plugins and the plugins of the index, sorted by id.
pub fn list(store: &Store, index: Option<&Index>) -> Vec<ListRow> {
    let mut ids = store.ids();
    if let Some(i) = index {
        ids.extend(i.plugins.iter().map(|p| p.id.clone()));
    }
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .map(|id| {
            let installed = store.versions(&id);
            let entry = index.and_then(|i| i.plugin(&id));
            let latest = entry
                .and_then(|p| p.newest(None, CONTRACT_VERSION))
                .and_then(|v| v.parsed().ok());
            let newest = installed.last().map(|i| i.version);
            let update = match (index, newest) {
                (Some(i), Some(n)) => update_available(i, &id, &n),
                _ => None,
            };
            ListRow {
                name: installed
                    .last()
                    .map(|i| i.manifest.name.clone())
                    .or_else(|| entry.map(|p| p.name.clone()))
                    .unwrap_or_default(),
                installed: installed.iter().map(|i| i.version).collect(),
                id,
                latest,
                update,
            }
        })
        .collect()
}

/// Where the packages come from: the index, its URL (for relative package URLs), the fetch and the store key.
pub struct Source<'a> {
    /// The index.
    pub index: &'a Index,
    /// The URL of the index.
    pub index_url: &'a str,
    /// Gets the bytes of a package.
    pub fetch: &'a mut dyn Fetch,
    /// The public key of the store.
    pub key: &'a PublicKey,
}

/// Installs the newest version of a plugin in the range (all versions when `want` is `None`) that this host can
/// load. Only on a request of the user.
pub fn install(
    store: &Store,
    source: &mut Source,
    id: &str,
    want: Option<&VersionReq>,
) -> Result<Installed, StoreError> {
    let plugin = source
        .index
        .plugin(id)
        .ok_or_else(|| StoreError::new("not-found", format!("The index has no plugin `{id}`.")))?;
    let entry = plugin.newest(want, CONTRACT_VERSION).ok_or_else(|| {
        StoreError::new(
            "not-found",
            format!("The index has no version of `{id}` for this CgeoCAD in the range."),
        )
    })?;
    let url = resolve_url(source.index_url, &entry.url);
    let bytes = source.fetch.fetch(&url)?;
    store.install(
        &bytes,
        &Expect {
            id,
            entry,
            key: source.key,
        },
    )
}

/// Installs the update of a plugin, if the index has a newer version. The old versions stay, so that projects
/// that lock them still work and the user can go back.
pub fn update(
    store: &Store,
    source: &mut Source,
    id: &str,
) -> Result<Option<Installed>, StoreError> {
    let installed = store.versions(id);
    let Some(newest) = installed.last() else {
        return Err(StoreError::new(
            "not-found",
            format!("`{id}` is not installed."),
        ));
    };
    match update_available(source.index, id, &newest.version) {
        Some(v) => install(store, source, id, Some(&VersionReq::Exact(v))).map(Some),
        None => Ok(None),
    }
}

/// Removes one version, or all versions when `version` is `None`. Gives the removed versions.
pub fn remove(
    store: &Store,
    id: &str,
    version: Option<&Version>,
) -> Result<Vec<Version>, StoreError> {
    let list: Vec<Version> = match version {
        Some(v) => vec![*v],
        None => store.versions(id).iter().map(|i| i.version).collect(),
    };
    if list.is_empty() {
        return Err(StoreError::new(
            "not-found",
            format!("`{id}` is not installed."),
        ));
    }
    for v in &list {
        store.remove(id, v)?;
    }
    Ok(list)
}
