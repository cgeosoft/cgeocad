#![forbid(unsafe_code)]
//! The plugin store (PLAN.md section 7, "Life of a plugin" and "Versions and releases", section 14 "Safety").
//!
//! - [`index`]: the index file `plugins/index-1.json` of the website.
//! - [`sign`]: the ed25519 signature check (minisign format).
//! - [`package`]: the package file `<id>-<version>.cocad-plugin` (a zip file).
//! - [`store`]: install with the hash and signature check, the version folders, remove.
//! - [`versions`]: the version for a project from its range and lock file, the update badge, accept for one
//!   project, one step back.
//! - [`scad_check`]: a SCAD library from the store uses only its own folder and the core.
//! - [`permissions`]: the permissions of a plugin in plain words, for the install window.
//! - [`local`]: an index of a local folder and the fetch callback.
//! - [`cli`] and [`dev`]: the functions behind `cocad plugin list / install / update / remove / dev`.
//!
//! The network is a callback ([`local::Fetch`]), so that tests need no network. The store reads and writes only
//! its own folder. Nothing here runs plugin code, and nothing installs a plugin when a file opens (P14).
//!
//! Tests are in `suite/checks/plugin-store`.

pub mod cli;
pub mod dev;
pub mod error;
pub mod index;
pub mod local;
pub mod package;
pub mod permissions;
pub mod scad_check;
pub mod sign;
pub mod store;
pub mod versions;

pub use error::StoreError;
pub use index::{Index, IndexPlugin, IndexVersion};
pub use package::{Package, read_package, write_package};
pub use sign::PublicKey;
pub use store::{Expect, Installed, Store};
pub use versions::{Choice, choose};
