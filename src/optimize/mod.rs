//! Print preparation for the Optimize tab. The design is in
//! `docs/optimize-tab.md`.
//!
//! The pipeline, for each print part:
//!
//! 1. `split`: cut a part that does not fit the print area into pieces, with
//!    joints.
//! 2. `orient`: the rotation that puts the part on the bed.
//! 3. `fixes`: change the geometry for the printer (teardrop holes, bridges,
//!    bed chamfer, brim). Each fix finds its places in Rust and writes
//!    OpenSCAD code. `scad` runs OpenSCAD on the part mesh with this code.
//! 4. `plate`: put the parts on the plate.
//! 5. `check`: list the problems that stay.
//!
//! All geometry here is in mm. "Print frame" means: the part in print
//! position, with the bed at z = 0.

// The modules are filled in steps. The Optimize tab uses them at the end.
#![allow(dead_code)]

pub mod bridges;
pub mod brim;
pub mod check;
pub mod ears;
pub mod fixes;
pub mod headless;
pub mod holes;
pub mod orient;
pub mod pipeline;
pub mod plate;
pub mod scad;
pub mod split;
pub mod teardrop;

pub use cocad_geom::ops::{bounds_or_zero, rest_on_bed, sub_mesh, transformed, tri_area};
pub use cocad_geom::section::{loop_area, section};

/// The print area of the printer: width (x), depth (y) and height (z) in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub w: f32,
    pub d: f32,
    pub h: f32,
}

impl Default for Area {
    /// The default for a new installation. The user sets the real value in
    /// the settings.
    fn default() -> Self {
        Area {
            w: 220.0,
            d: 220.0,
            h: 250.0,
        }
    }
}

/// The print settings that the fixes and the check use. The bed chamfer,
/// the brim and the sacrificial layers are whole layers. The thin wall
/// check uses the line width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layers {
    /// Height of the first layer.
    pub first: f32,
    /// Height of the other layers.
    pub height: f32,
    /// Width of one printed line.
    pub line_width: f32,
}

impl Default for Layers {
    fn default() -> Self {
        Layers {
            first: 0.2,
            height: 0.2,
            line_width: 0.45,
        }
    }
}

impl Layers {
    /// The top of layer `i` (0 is the first layer).
    pub fn top(&self, i: usize) -> f32 {
        self.first + self.height * i as f32
    }

    /// The number of whole layers from the bed up to `z` (rounded).
    pub fn count_to(&self, z: f32) -> usize {
        if z <= self.first * 0.5 {
            return 0;
        }
        1 + ((z - self.first) / self.height).round().max(0.0) as usize
    }
}

/// Limits that the fixes and the check use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// A down-facing face steeper than this, in degrees from the vertical,
    /// is an overhang.
    pub overhang_deg: f32,
    /// Bridges longer than this (mm) need a fix or support.
    pub bridge_mm: f32,
    /// Minimum wall (mm) that a fix must leave to the outside.
    pub min_wall: f32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            overhang_deg: 45.0,
            bridge_mm: 12.0,
            min_wall: 0.8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_count_whole_layers() {
        let l = Layers::default();
        assert_eq!(l.count_to(0.0), 0);
        assert_eq!(l.count_to(0.2), 1);
        assert_eq!(l.count_to(0.4), 2);
        assert!((l.top(1) - 0.4).abs() < 1e-6);
    }
}

#[cfg(test)]
mod showcase;
