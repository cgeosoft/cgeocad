#![forbid(unsafe_code)]
//! The use cases of CgeoCAD without a window.
//! The window, the command line and the MCP server call these functions.
//!
//! - `tree`: the build of a model from its tree. OpenSCAD writes the tree,
//!   `cgeocad_model_tree` reads the marks, each different shape builds one
//!   time with a disk cache, the rest builds as one mesh.
//! - `marked`: the parts list and the checks of a model with marks.
//! - `units`: the values of the units in the data of the model and the OpenSCAD
//!   arguments `$cgeocad_values` and `$cgeocad_settings`.
//! - `library`: the modules of the core SCAD library from their doc blocks.
//! - `report`: the parts list and the checks of a model file, for the
//!   command line and the MCP server.
//! - `project` and the `project_*` files: a project of many objects (a
//!   single model is a project with one object), its builds, undo, save,
//!   results over all objects and its exports.
//! - `plugins`: the include, the library path, the settings and the facts
//!   of the plugins of a model.
//! - `project_needs`: the plugins that the models of a project use and do
//!   not include, and the include of all of them.
//! - `plugin_report`: the parts list and the checks of a model with its
//!   plugins.
//! - `plugin_store`: the installed plugins of the store, their versions and
//!   the version of a model.
//! - `prices`: the store of the plugins, with the two price books.
//! - `steps`: the mesh steps of an object, which plugins with `reshape` run
//!   after the build.

pub mod library;
pub mod marked;
pub mod plugin_report;
pub mod plugin_store;
pub mod plugins;
pub mod prices;
pub mod project;
pub mod project_build;
pub mod project_check;
pub mod project_export;
pub mod project_needs;
pub mod project_objects;
pub mod project_plugins;
pub mod project_results;
pub mod project_save;
pub mod project_scene;
pub mod project_scenes;
pub mod project_scad;
pub mod project_undo;
pub mod report;
pub mod steps;
pub mod tree;
pub mod units;
