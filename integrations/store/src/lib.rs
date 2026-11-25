#![forbid(unsafe_code)]
//! The files of the settings folder: the settings, the state of each model,
//! the recent models, the thumbnails and the last parameter sets. Also the
//! model definition file next to a model.

pub mod config;
pub mod definition;
pub mod models;
pub mod presets;
pub mod recent;
pub mod rename;
pub mod thumbs;

pub use config::{cache_dir, config_dir};
