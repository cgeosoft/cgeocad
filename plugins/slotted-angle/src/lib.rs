#![forbid(unsafe_code)]
//! The analysis code of the slotted angle plugin: profile data, the raw beam plan, the hole check, the collision
//! check, the Beams tab, the cutting plan window and the beam cut list.
//!
//! The input is the facts of the kind `slotted-angle/angle`. This crate does no I/O.
//! Tests are in `suite/checks/slotted-angle`.

pub mod analysis;
pub mod check;
pub mod drawing;
mod geometry;
pub mod marks;
mod pack;
pub mod panel;
pub mod plan;
pub mod plugin;
pub mod profile;
pub mod settings;

pub use analysis::{Report, run};
pub use plan::{BETWEEN, BeamSpec, EXACT_LIMIT, Plan, RawBeam, piece_holes, plan_beams};
pub use plugin::SlottedAngle;
pub use profile::{HoleKind, Profile};
pub use settings::Settings;
