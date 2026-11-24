#![forbid(unsafe_code)]
//! The analysis code of the cabinet plugin: clearance of drawers and trays, travel of the slides, hardware rows
//! (slides in pairs, hinges by door height, the fasteners of the marks) and the Cabinet card with the open
//! drawers.
//!
//! The input is the facts of the marks of `<cocad/cabinet.scad>` and the core marks `hardware`, `part`, `unit`
//! and `field`. All mark kinds and keys are in [`marks`]. This crate does no I/O. Tests are in
//! `suite/checks/cabinet`.

pub mod analysis;
pub mod marks;
pub mod panel;
pub mod plugin;

pub use analysis::{Settings, analyze, rows};
pub use plugin::{Cabinet, ID, describe};
