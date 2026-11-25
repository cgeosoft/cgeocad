#![forbid(unsafe_code)]
//! The use cases of CoCAD without a window (PLAN.md, section 4, rule 2).
//! The window, the command line and the MCP server call these functions.
//!
//! - `tree`: the build of a model from its tree. OpenSCAD writes the tree,
//!   `cocad_model_tree` reads the marks, each different shape builds one
//!   time with a disk cache, the rest builds as one mesh.
//! - `marked`: the parts list and the checks of a model with marks.
//! - `units`: the values of the units in `<model>.yml` and the OpenSCAD
//!   arguments `$cocad_values` and `$cocad_settings`.
//! - `library`: the modules of the core SCAD library from their doc blocks.
//! - `report`: the parts list and the checks of a model file, for the
//!   command line and the MCP server.
//! - `project` and the `project_*` files: a project of many objects (a
//!   single model is a project with one object), its builds, undo, save,
//!   results over all objects and its exports.
//! - `plugins`: the include, the library path, the settings and the facts
//!   of the plugins of a model.
//! - `plugin_report`: the parts list and the checks of a model with its
//!   plugins.
//! - `plugin_store`: the installed plugins of the store, their versions and
//!   the version of a model.
//! - `prices`: the store of the plugins, with the two price books.
//!
//! Tests of this unit are in `suite/checks/session/tests/`.

pub mod library;
pub mod marked;
pub mod project;
pub mod project_build;
pub mod project_check;
pub mod project_export;
pub mod project_plugins;
pub mod project_results;
pub mod project_scad;
pub mod project_undo;
pub mod plugin_report;
pub mod plugin_store;
pub mod plugins;
pub mod prices;
pub mod report;
pub mod tree;
pub mod units;
