//! Sculpt plugin: steps that change the mesh of an object after the OpenSCAD build.
//!
//! - A step ([`step`]) has a region (a named part or a box), a detail length and a list of operations
//!   ([`ops`]): smooth, inflate, round shapes, flare, lift, twist, bend, noise, move and scale.
//! - Each number can be an expression of the parameters of the object ([`expr`]), so the step follows a change of
//!   the model. The app runs the steps again after each build, without an AI agent.
//! - The mesh stays one welded mesh ([`mesh`]): the refinement splits edges without holes, and the operations only
//!   move points. A closed mesh stays closed.
//! - [`Sculpt`]: the plugin of the contract, with `reshape`, the Sculpt tab and the guide for an agent
//!   ([`GUIDE`]).
//!
//! The crate has no files, no network, no clock and no threads. The math functions give the same bits on all
//! targets ([`math`]).

#![forbid(unsafe_code)]

mod events;
pub mod expr;
mod guide;
pub mod math;
pub mod mesh;
pub mod noise;
pub mod ops;
pub mod panel;
mod plugin;
pub mod presets;
pub mod profile;
pub mod region;
pub mod step;

pub use guide::{GUIDE, GUIDE_NAME};
pub use plugin::{ID, Sculpt, describe, reshape, vars_of};

/// The plugin manifest (`plugin.toml`).
pub const MANIFEST: &str = include_str!("../plugin.toml");
