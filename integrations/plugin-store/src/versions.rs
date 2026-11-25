//! The choice of a version for a model or a project, the update badge, the accept of an update for one project
//! (O17) and the step back (PLAN.md section 7, "Life of a plugin", steps 3 to 6).
//!
//! The project file has a range for each plugin (`^0.1`), the lock file has the exact version and the SHA-256 of
//! its package (`cocad-scene`). These functions do not write files: they give the new range and the new lock entry,
//! and the app writes the project and its lock file.

use crate::index::Index;
use crate::store::Installed;
use cocad_plugin_api::CONTRACT_VERSION;
use cocad_scene::lock::Locked;
use cocad_scene::{Version, VersionReq};

/// The version to load for one plugin.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice<'a> {
    /// Load this installed version.
    Use(&'a Installed),
    /// The lock file wants this version, but it is not installed. The user can install it (one click).
    MissingLocked(Version),
    /// No installed version is in the range. The user can install one from the index.
    Missing(Option<VersionReq>),
    /// The installed version of the lock file has another SHA-256 than the lock file. It is not loaded.
    Changed {
        /// The version.
        version: Version,
        /// The SHA-256 in the lock file.
        locked: String,
        /// The SHA-256 of the installed package.
        installed: String,
    },
}

/// Chooses the version of a plugin from its installed versions, the range of the project or model and the lock
/// file.
///
/// - A locked version in the range (or with no range) wins. It must be installed with the same SHA-256.
/// - Else the newest installed version in the range that this host can load.
/// - With no range and no lock: the newest installed version that this host can load.
pub fn choose<'a>(
    installed: &'a [Installed],
    range: Option<&VersionReq>,
    lock: Option<&Locked>,
) -> Choice<'a> {
    if let Some(l) = lock
        && range.is_none_or(|r| r.matches(&l.version))
    {
        return match installed.iter().find(|i| i.version == l.version) {
            Some(i) if i.info.sha256 == l.sha256 => Choice::Use(i),
            Some(i) => Choice::Changed {
                version: l.version,
                locked: l.sha256.clone(),
                installed: i.info.sha256.clone(),
            },
            None => Choice::MissingLocked(l.version),
        };
    }
    installed
        .iter()
        .filter(|i| i.compatible() && range.is_none_or(|r| r.matches(&i.version)))
        .max_by_key(|i| i.version)
        .map_or(Choice::Missing(range.copied()), Choice::Use)
}

/// The update badge: the newest version in the index that is newer than `current` and that this host can load.
pub fn update_available(index: &Index, id: &str, current: &Version) -> Option<Version> {
    let newest = index.plugin(id)?.newest(None, CONTRACT_VERSION)?;
    let v = newest.parsed().ok()?;
    (v > *current).then_some(v)
}

/// The range that a project gets when it accepts a version: `^a.b`. For `0.0.c` it is the exact version.
pub fn range_for(version: &Version) -> VersionReq {
    if version.major == 0 && version.minor == 0 {
        VersionReq::Exact(*version)
    } else {
        VersionReq::Caret {
            base: Version::new(version.major, version.minor, 0),
            parts: 2,
        }
    }
}

/// The new range and lock entry of a project after a change of version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accepted {
    /// The plugin id.
    pub id: String,
    /// The new range for the project file.
    pub range: VersionReq,
    /// The new entry for the lock file.
    pub locked: Locked,
    /// The entry of the lock file before the change, if there was one.
    pub previous: Option<Locked>,
}

fn lock_entry(i: &Installed) -> Locked {
    Locked {
        id: i.id().to_string(),
        version: i.version,
        sha256: i.info.sha256.clone(),
    }
}

/// Accepts an installed version for this project only (O17). The range keeps a range of the project that holds
/// the version already, else it becomes `^a.b` of the version.
pub fn accept(new: &Installed, range: Option<&VersionReq>, lock: Option<&Locked>) -> Accepted {
    let range = match range {
        Some(r) if r.matches(&new.version) => *r,
        _ => range_for(&new.version),
    };
    Accepted {
        id: new.id().to_string(),
        range,
        locked: lock_entry(new),
        previous: lock.cloned(),
    }
}

/// The version for one step back: the newest installed version below `current` that this host can load.
pub fn previous<'a>(installed: &'a [Installed], current: &Version) -> Option<&'a Installed> {
    installed
        .iter()
        .filter(|i| i.version < *current && i.compatible())
        .max_by_key(|i| i.version)
}

/// Goes back one step for this project: the range and the lock entry of the previous installed version. `None`
/// when no older compatible version is installed.
pub fn go_back(installed: &[Installed], lock: &Locked) -> Option<Accepted> {
    let p = previous(installed, &lock.version)?;
    Some(Accepted {
        id: p.id().to_string(),
        range: range_for(&p.version),
        locked: lock_entry(p),
        previous: Some(lock.clone()),
    })
}
