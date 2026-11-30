#![forbid(unsafe_code)]
//! The contract between CgeoCAD and a plugin, as Rust types.
//!
//! The types mirror `wit/cgeocad-plugin.wit`. A builtin plugin uses them now. The same source can become a WASM
//! component later. The values that the WIT file sends as `json` text are `serde_json::Value` here.
//!
//! This crate does no I/O.

pub mod describe;
pub mod event;
pub mod manifest;
pub mod overlay;
pub mod quantity;
mod toml_lite;
pub mod traits;
pub mod types;
pub mod widget;

pub use describe::{Describe, KindInfo, Setting};
pub use event::{Event, EventKind};
pub use manifest::{Manifest, ManifestError, Runtime};
pub use overlay::Overlay;
pub use traits::{Host, NullHost, Plugin};
pub use types::{
    Analysis, Fact, Failure, Finding, Level, Make, MaterialUse, Mesh, PartRow, Reshaped,
};
pub use widget::{Panel, Tab, Widget};

/// The version of the contract that this crate gives.
pub const CONTRACT_VERSION: &str = "0.1";

/// The text of the WIT file of the contract.
pub const WIT: &str = include_str!("../wit/cgeocad-plugin.wit");

/// Tells if a host with the contract version `host` can load a plugin made for the contract version `plugin`.
///
/// Before 1.0, the host accepts only the same minor version (`0.1` loads `0.1`, not `0.2`).
/// From 1.0, the host accepts the same major version with the same or an older minor version.
/// A patch number (`0.1.3`) is permitted and has no effect. A text that is not a version gives `false`.
pub fn compatible(host: &str, plugin: &str) -> bool {
    let (Some(h), Some(p)) = (major_minor(host), major_minor(plugin)) else {
        return false;
    };
    if h.0 == 0 || p.0 == 0 {
        return h == p;
    }
    h.0 == p.0 && p.1 <= h.1
}

fn major_minor(text: &str) -> Option<(u64, u64)> {
    let mut parts = text.trim().split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    match parts.next() {
        None => {}
        Some(patch) => {
            patch.parse::<u64>().ok()?;
        }
    }
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor))
}
