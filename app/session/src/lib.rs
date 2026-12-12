#![forbid(unsafe_code)]
//! The use cases of CgeoCAD without a window.
//! The window, the command line and the MCP server call these functions.
//!
//! - `model`: single-model tree builds (`tree`), marked parts list and checks
//!   (`marked`, `report`), unit values (`units`), core SCAD library docs
//!   (`library`), and post-build mesh steps (`steps`).
//! - `plugins`: plugin host lifecycle (`host`), plugin-merged model reports
//!   (`report`), installed plugin store (`store`), and price books (`prices`).
//! - `project`: multi-object `.cgeocad` projects (single models open as a
//!   one-object project in memory), builds, scenes, undo, save, and exports.

pub mod model;
pub mod plugins;
pub mod project;

pub use model::{library, marked, report, steps, tree, units};
pub use plugins::{prices, report as plugin_report, store as plugin_store};
pub use project::{
    build as project_build, check as project_check, export as project_export,
    needs as project_needs, objects as project_objects, plugins as project_plugins,
    results as project_results, save as project_save, scad as project_scad, scene as project_scene,
    scenes as project_scenes, undo as project_undo,
};
