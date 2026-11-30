#![forbid(unsafe_code)]
//! The plugin host.
//!
//! - [`Registry`]: the packages. The builtin plugins are compiled in, with their `scad/`, `data/`,
//!   `templates/` and `examples/` files ([`BUILTINS`]).
//! - [`Loader`]: makes the code of a package. [`BuiltinLoader`] is here; the `wasm` and `process` loaders come
//!   from `integrations/plugin-wasm`. Code loads on first need. A panic in plugin code gives a [`Fault`], and
//!   [`PluginHost::restart`] loads it again.
//! - Include ([`include_states`]): which plugins a model uses and includes. Pure functions.
//! - Library path ([`write_libraries`]): the SCAD files of the included plugins in a folder for
//!   `OPENSCADPATH`.
//! - [`Services`]: the [`cgeocad_plugin_api::Host`] functions, with a [`Store`] and the [`Callbacks`] of the app.
//! - Facts ([`facts_from_model`], [`route`]), the [`AnalysisCache`], the merge of rows, findings and overlays
//!   ([`merge`]).
//! - Settings ([`resolve`]) in the order of priority (see `cgeocad_scene::resolve`), and the `$cgeocad_settings` entries.
//! - [`PluginHost`]: actions, panels, documents ([`write_pages`]), templates, and `reshape` with the steps of
//!   the selected object ([`StepState`]).
//! - Setup ([`register_loader`], [`register_package_source`]): the `wasm` loader and the installed packages
//!   that the app adds to each host.

mod cache;
mod documents;
mod facts;
mod fault;
mod host;
mod include;
mod library;
mod loader;
mod merge;
mod prompts;
mod registry;
mod services;
mod settings;
mod setup;
mod types;

pub use cache::{AnalysisCache, PER_PLUGIN, key_text};
pub use documents::{Format, pages_of, write_pages};
pub use facts::{
    CORE_KINDS, Kinds, core_rows, facts_from_model, join_objects, mark_value, marks_of, route,
};
pub use fault::{Fault, guard, in_plugin_call};
pub use host::PluginHost;
pub use include::{
    IncludeState, Included, active_plugins, include_notice, include_plugin, include_states,
    short_version, used_libraries,
};
pub use library::{library_dir, openscad_path, write_libraries};
pub use loader::{BuiltinLoader, Loader, MakePlugin, NoCode, PluginBox};
pub use merge::{
    Merged, core_findings, make_of, make_to_api, merge, merge_rows, row_of, row_to_api,
};
pub use prompts::{PromptText, prompts};
pub use registry::{BUILTINS, Builtin, EmbeddedFile, Files, Package, Registry};
pub use services::{
    BuildScadFn, Callbacks, FetchFn, FileStore, LOG_LINES, LogFn, MemoryStore, Progress, Services,
    ShapeMeshFn, Store, may_fetch, url_host,
};
pub use settings::{
    Layers, Resolved, SettingType, all_settings, changes, resolve, scad_define, scad_entries,
    shared,
};
pub use setup::{PackageSource, clear_setup, register_loader, register_package_source};
pub use types::{
    ActionInfo, CallError, Changes, ModelInput, PluginInfo, SettingChange, StepState, StepsChange,
    TemplateFile, UnitChange, unit_changes,
};

/// The plugin API that the host speaks.
pub use cgeocad_plugin_api as api;
