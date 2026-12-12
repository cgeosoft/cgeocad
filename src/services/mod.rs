//! Application-wide services and crate bridges shared by CLI, MCP, and GUI.

pub mod examples;
pub mod export;
pub mod plugin_setup;
pub mod settings;
pub mod update;

/// The model definition: the format (`cgeocad_params`) and its file
/// (`cgeocad_store`).
pub mod definition {
    pub use cgeocad_params::definition::*;
    pub use cgeocad_store::definition::*;
}

/// Runs of the OpenSCAD program (`cgeocad_openscad`) and the settings folder.
pub mod openscad {
    pub use cgeocad_openscad::*;
    pub use cgeocad_store::config_dir;
}

/// Multicolor models: the part list (`cgeocad_params`), the parts and their
/// face colors (`cgeocad_export`) and the build of each part
/// (`cgeocad_openscad`).
pub mod parts {
    pub use cgeocad_export::parts::{Part, face_colors};
    pub use cgeocad_openscad::parts::render;
    pub use cgeocad_params::multicolor::*;
}

/// Parameter sets: apply a set (`cgeocad_params`), and the files
/// (`cgeocad_store`).
pub mod presets {
    pub use cgeocad_params::presets::*;
    pub use cgeocad_store::presets::*;
}
