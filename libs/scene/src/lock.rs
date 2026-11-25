//! The lock file `<name>.cgeocad.lock`: the exact plugin versions of a project
//! and the SHA-256 of each plugin package. CgeoCAD writes it. It is YAML:
//!
//! ```yaml
//! # CgeoCAD writes this file. Do not change it.
//! cgeocad_lock: 1
//! plugins:
//!   cabinet: { version: "0.1.2", sha256: "<64 hex digits>" }
//!   slotted-angle: { version: "0.1.0", sha256: "<64 hex digits>" }
//! ```
//!
//! The writer sorts the plugins by id, so that the file changes only when a
//! version changes.

use crate::read::ReadError;
use crate::version::{Version, VersionReq};
use serde_json::Value as Json;
use std::fmt;

/// The format version of the lock file.
pub const LOCK_VERSION: u64 = 1;

/// The name of the lock file of the project file `project_file`.
pub fn lock_file_name(project_file: &str) -> String {
    format!("{project_file}.lock")
}

/// One plugin in the lock file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locked {
    /// The plugin id.
    pub id: String,
    /// The exact version.
    pub version: Version,
    /// The SHA-256 of the plugin package: 64 lower case hex digits.
    pub sha256: String,
}

/// The content of a lock file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lock {
    /// The plugins, in file order.
    pub plugins: Vec<Locked>,
}

/// A difference between a lock file and the ranges of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockProblem {
    /// The project has a plugin that the lock file does not have.
    Missing {
        /// The plugin id.
        id: String,
    },
    /// The version in the lock file is not in the range of the project.
    OutOfRange {
        /// The plugin id.
        id: String,
        /// The locked version.
        version: Version,
        /// The range of the project.
        range: VersionReq,
    },
    /// The lock file has a plugin that the project does not have.
    Extra {
        /// The plugin id.
        id: String,
    },
}

impl fmt::Display for LockProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LockProblem::Missing { id } => write!(f, "the lock file has no version of `{id}`"),
            LockProblem::OutOfRange { id, version, range } => write!(
                f,
                "the lock file has `{id}` {version}, but the project needs {range}"
            ),
            LockProblem::Extra { id } => {
                write!(
                    f,
                    "the lock file has `{id}`, but the project does not use it"
                )
            }
        }
    }
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn err(message: String) -> ReadError {
    ReadError {
        line: None,
        message,
    }
}

impl Lock {
    /// The locked plugin with this id.
    pub fn get(&self, id: &str) -> Option<&Locked> {
        self.plugins.iter().find(|p| p.id == id)
    }

    /// Parses the text of a lock file (YAML, or JSON, which is also YAML).
    pub fn parse(text: &str) -> Result<Lock, ReadError> {
        let root: Json = serde_yaml_ng::from_str(text).map_err(|e| ReadError {
            line: e.location().map(|l| l.line()),
            message: format!("the lock file is not correct YAML: {e}"),
        })?;
        let Some(root) = root.as_object() else {
            return Err(err("the lock file must be a mapping".into()));
        };
        match root.get("cgeocad_lock").and_then(Json::as_u64) {
            Some(n) if n > LOCK_VERSION => {
                return Err(err(format!(
                    "the lock file has version {n}. This CgeoCAD reads version {LOCK_VERSION}. \
                     Update CgeoCAD"
                )));
            }
            Some(n) if n >= 1 => {}
            _ => return Err(err("the lock file has no `cgeocad_lock` version".into())),
        }
        let mut lock = Lock::default();
        let plugins = match root.get("plugins") {
            None | Some(Json::Null) => return Ok(lock),
            Some(Json::Object(m)) => m,
            Some(_) => return Err(err("`plugins` must be a mapping of plugin ids".into())),
        };
        for (id, entry) in plugins {
            let version = entry
                .get("version")
                .and_then(Json::as_str)
                .ok_or_else(|| err(format!("plugin `{id}` has no `version`")))?
                .parse::<Version>()
                .map_err(|e| err(format!("plugin `{id}`: {e}")))?;
            let sha256 = entry
                .get("sha256")
                .and_then(Json::as_str)
                .filter(|s| is_sha256(s))
                .ok_or_else(|| {
                    err(format!(
                        "plugin `{id}`: `sha256` must be 64 lower case hex digits"
                    ))
                })?
                .to_string();
            lock.plugins.push(Locked {
                id: id.clone(),
                version,
                sha256,
            });
        }
        Ok(lock)
    }

    /// The text of the lock file, with the plugins sorted by id.
    pub fn to_text(&self) -> String {
        let mut out = format!(
            "# CgeoCAD writes this file. Do not change it.\ncgeocad_lock: {LOCK_VERSION}\n"
        );
        let mut plugins: Vec<&Locked> = self.plugins.iter().collect();
        plugins.sort_by(|a, b| a.id.cmp(&b.id));
        if plugins.is_empty() {
            out += "plugins: {}\n";
            return out;
        }
        out += "plugins:\n";
        for p in plugins {
            out += &format!(
                "  {}: {{ version: \"{}\", sha256: \"{}\" }}\n",
                Json::String(p.id.clone()),
                p.version,
                p.sha256
            );
        }
        out
    }

    /// The differences between the lock file and the plugin ranges of a
    /// project. No differences: the lock file satisfies the ranges.
    pub fn check(&self, ranges: &[(String, VersionReq)]) -> Vec<LockProblem> {
        let mut out = Vec::new();
        for (id, range) in ranges {
            match self.get(id) {
                None => out.push(LockProblem::Missing { id: id.clone() }),
                Some(l) if !range.matches(&l.version) => out.push(LockProblem::OutOfRange {
                    id: id.clone(),
                    version: l.version,
                    range: *range,
                }),
                Some(_) => {}
            }
        }
        for l in &self.plugins {
            if !ranges.iter().any(|(id, _)| *id == l.id) {
                out.push(LockProblem::Extra { id: l.id.clone() });
            }
        }
        out
    }

    /// Returns true when each range has a locked version in it. Extra
    /// plugins in the lock file do not count.
    pub fn satisfies(&self, ranges: &[(String, VersionReq)]) -> bool {
        self.check(ranges)
            .iter()
            .all(|p| matches!(p, LockProblem::Extra { .. }))
    }
}
