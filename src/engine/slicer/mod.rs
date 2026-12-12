//! A small FDM slicer for previews. It cuts the mesh into layers and makes
//! walls and line infill. The results are approximate: no travel moves,
//! no supports, no bridges, simple top/bottom detection.

use crate::mesh::Mesh;
use crate::render::{Overlay, OverlayStep, Tube};
use cgeocad_geom::section::{area, cut};
use glam::Vec2;

mod paths;
use paths::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub layer_height: f32,
    pub first_layer: f32,
    pub line_width: f32,
    pub walls: u32,
    /// Sparse infill density, 0..1.
    pub infill: f32,
    /// Solid layers at the bottom and at the top.
    pub solid_layers: u32,
    /// Print speed in mm/s.
    pub speed: f32,
    pub filament_diameter: f32,
    /// g/cm^3 (PLA 1.24).
    pub density: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            layer_height: 0.2,
            first_layer: 0.2,
            line_width: 0.45,
            walls: 2,
            infill: 0.15,
            solid_layers: 4,
            speed: 80.0,
            filament_diameter: 1.75,
            density: 1.24,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    OuterWall,
    InnerWall,
    Infill,
    Solid,
}

#[derive(Clone, Debug)]
pub struct Path {
    pub kind: Kind,
    pub pts: Vec<Vec2>,
    pub closed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Layer {
    /// Top of the layer, in model coordinates.
    pub z: f32,
    /// Layer thickness.
    pub height: f32,
    pub paths: Vec<Path>,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub layers: usize,
    /// Extruded path length in mm.
    pub path_mm: f64,
    pub filament_m: f64,
    pub grams: f64,
    pub seconds: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Sliced {
    pub layers: Vec<Layer>,
    pub stats: Stats,
    pub line_width: f32,
}

/// The color of a path kind in the 3D view and the legend.
pub fn kind_color(k: Kind) -> [f32; 3] {
    match k {
        Kind::OuterWall => crate::render::ORANGE,
        Kind::InnerWall => [1.0, 0.82, 0.4],
        Kind::Infill => [0.88, 0.35, 0.28],
        Kind::Solid => [0.75, 0.47, 0.87],
    }
}

/// The toolpaths as an overlay of the 3D view: one step for each layer,
/// one tube for each path, in the color of its kind.
pub fn overlay(s: &Sliced) -> Overlay {
    Overlay {
        steps: (s.layers.iter())
            .map(|layer| OverlayStep {
                tubes: (layer.paths.iter())
                    .map(|p| Tube {
                        pts: p.pts.clone(),
                        closed: p.closed,
                        z: layer.z,
                        height: layer.height,
                        width: s.line_width,
                        color: kind_color(p.kind).map(|x| (x * 255.0) as u8),
                    })
                    .collect(),
                lines: Vec::new(),
            })
            .collect(),
        items: Vec::new(),
    }
}

pub fn slice(mesh: &Mesh, s: &Settings) -> Sliced {
    let Some(b) = mesh.bounds() else {
        return Sliced::default();
    };
    let height = b.max.z - b.min.z;
    if height <= 0.0 || s.layer_height <= 0.0 {
        return Sliced::default();
    }

    // Cut heights (middle of each layer) relative to the model bottom.
    let mut tops = vec![s.first_layer.min(height)];
    while *tops.last().unwrap() + s.layer_height * 0.5 < height {
        tops.push(tops.last().unwrap() + s.layer_height);
    }
    let cuts: Vec<f32> = tops
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let h = if i == 0 {
                s.first_layer
            } else {
                s.layer_height
            };
            b.min.z + (t - h * 0.5).min(height - 1e-4)
        })
        .collect();

    // Put each triangle in the buckets of the layers it crosses.
    let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); cuts.len()];
    for (ti, t) in mesh.triangles.iter().enumerate() {
        let zs = t.map(|v| mesh.vertices[v as usize].z);
        let (lo, hi) = (zs[0].min(zs[1]).min(zs[2]), zs[0].max(zs[1]).max(zs[2]));
        let first = cuts.partition_point(|&c| c < lo);
        for (li, &c) in cuts.iter().enumerate().skip(first) {
            if c >= hi {
                break;
            }
            buckets[li].push(ti as u32);
        }
    }

    let n = cuts.len();
    // Stage 1: outlines and walls of every layer.
    let geo: Vec<LayerGeo> = par_map(n, |li| {
        let loops = cut(mesh, &buckets[li], cuts[li]);
        let (walls, inner) = walls(&loops, s);
        (loops, walls, inner)
    });
    // Stage 2: infill. Skin goes where the layers above or below have no material.
    let layers: Vec<Layer> = par_map(n, |li| {
        let mut paths = geo[li].1.clone();
        paths.extend(infill(&geo, li, s));
        Layer {
            z: b.min.z + tops[li],
            height: if li == 0 {
                tops[0]
            } else {
                tops[li] - tops[li - 1]
            },
            paths,
        }
    });

    let mut stats = Stats {
        layers: layers.len(),
        ..Default::default()
    };
    let mut volume = 0.0f64;
    for (i, l) in layers.iter().enumerate() {
        let h = if i == 0 {
            s.first_layer
        } else {
            s.layer_height
        } as f64;
        for p in &l.paths {
            let len = path_len(p) as f64;
            stats.path_mm += len;
            volume += len * s.line_width as f64 * h;
        }
    }
    let r = s.filament_diameter as f64 / 2.0;
    stats.filament_m = volume / (std::f64::consts::PI * r * r) / 1000.0;
    stats.grams = volume / 1000.0 * s.density as f64;
    // Rough: print moves plus 20% for travel and acceleration, 2 s per layer change.
    stats.seconds = stats.path_mm / s.speed.max(1.0) as f64 * 1.2 + layers.len() as f64 * 2.0;
    Sliced {
        layers,
        stats,
        line_width: s.line_width,
    }
}

fn path_len(p: &Path) -> f32 {
    let mut l: f32 = p.pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    if p.closed && p.pts.len() > 2 {
        l += p.pts[0].distance(*p.pts.last().unwrap());
    }
    l
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/slicer.rs"]
mod tests;
