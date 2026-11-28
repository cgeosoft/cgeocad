#![forbid(unsafe_code)]
//! The data model of a CgeoCAD project. No GUI and no I/O: text and bytes
//! go in, text and bytes come out.
//!
//! - `read::parse` and `write::save` read and write the `.cgeocad` file.
//! - `ops::Op` changes a project and gives the inverse change, for undo.
//! - `place` makes matrices from places, and has snap and bounds helpers.
//! - `resolve` gives the visible objects of a scene with their final
//!   values, and merges the layers of values and settings.
//! - `lock` reads and writes `<name>.cgeocad.lock`. `version` has versions
//!   and ranges.
//! - `compare` finds the differences between the parts of two scenes.
//! - `glb` writes a binary glTF 2.0 file.
//! - `package` gives the file list of **Export > Package**.

mod layout;
mod yaml;

pub mod changes;
pub mod compare;
pub mod glb;
pub mod lock;
pub mod model;
pub mod ops;
pub mod package;
pub mod place;
pub mod read;
pub mod resolve;
pub mod version;
pub mod write;

pub use model::*;
pub use place::Place;
pub use read::{Issue, Level, Loaded, ReadError, parse};
pub use version::{Version, VersionReq};
pub use write::{save, to_yaml};
