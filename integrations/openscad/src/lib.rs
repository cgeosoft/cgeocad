#![forbid(unsafe_code)]
//! Runs the OpenSCAD program: the search for the binary, the probe of its
//! features, the build of a model into a mesh and the CSG export.

pub mod csg;
pub mod errors;
pub mod library;
pub mod parts;
mod run;
pub mod shapes;

pub use cgeocad_store::config::Config;
pub use errors::{plain_error, short_error};
pub use run::*;
