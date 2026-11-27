#![forbid(unsafe_code)]
//! The files of the settings folder: the settings, the state of each model,
//! the recent models, the thumbnails, the last parameter sets and the
//! temporary projects. Also the data of a model in a project file.

pub mod config;
pub mod definition;
pub mod models;
pub mod presets;
pub mod recent;
pub mod rename;
pub mod temp_projects;
pub mod thumbs;

pub use config::{cache_dir, config_dir};
pub use definition::DefPlace;

/// FNV-1a 64: a hash that stays the same between runs and versions.
pub(crate) fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}
