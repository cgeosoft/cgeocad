//! Multicolor models. The model definition lists the parts with
//! `multicolor: true`, and gives each part its color:
//!
//! ```yaml
//! multicolor: true
//! parts:
//!   - id: plate
//!     color: white
//!   - id: star
//!     color: red
//! ```
//!
//! Each part renders on its own with `-D part="plate"` (see `part_param.rs`
//! for the part parameter). The order of the list sets the filament number.
//! A part without a color in the definition can set it with
//! `echo(cocad_color = "red")`: CoCAD reads it from the OpenSCAD log. Models
//! before CoCAD 0.8 list the parts in a `cocad_part` dropdown.

pub use cocad_params::multicolor::*;

use crate::mesh::Mesh;
use crate::openscad::{self, Config};
use crate::params::{self, Param, Value};
use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub struct Part {
    pub name: String,
    pub color: [u8; 3],
    pub mesh: Mesh,
}

/// The part color of each triangle of `mesh`, the model with all parts.
/// A triangle gets the color of the part that holds two or more of its
/// corners. Other triangles, for example from parts of the model that are
/// in no part, get `None`.
pub fn face_colors(mesh: &Mesh, parts: &[Part]) -> Vec<Option<[u8; 3]>> {
    const SHARED: usize = usize::MAX;
    let key = |v: glam::Vec3| {
        [
            (v.x + 0.0).to_bits(),
            (v.y + 0.0).to_bits(),
            (v.z + 0.0).to_bits(),
        ]
    };
    let mut owner: HashMap<[u32; 3], usize> = HashMap::new();
    for (i, part) in parts.iter().enumerate() {
        for v in &part.mesh.vertices {
            owner
                .entry(key(*v))
                .and_modify(|o| {
                    if *o != i {
                        *o = SHARED;
                    }
                })
                .or_insert(i);
        }
    }
    mesh.triangles
        .iter()
        .map(|t| {
            let mut votes: Vec<usize> = Vec::with_capacity(3);
            let mut shared = 0;
            for &v in t {
                match owner.get(&key(mesh.vertices[v as usize])) {
                    Some(&SHARED) => shared += 1,
                    Some(&o) => votes.push(o),
                    None => {}
                }
            }
            votes.sort_unstable();
            // Two corners of one part, or one corner and the other two on a
            // seam between parts.
            let winner = match votes.as_slice() {
                [a, b, ..] if a == b => Some(*a),
                [_, b, c] if b == c => Some(*b),
                [a] if shared == 2 => Some(*a),
                _ => None,
            };
            winner.map(|i| parts[i].color)
        })
        .collect()
}

/// Renders all parts at the same time. The value of the part parameter has
/// no effect. Each part has its name from the definition, else its value.
pub fn render(
    cfg: &Config,
    file: &Path,
    params: &[Param],
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<Part>> {
    let Some((param, l)) = list(params) else {
        bail!("the model has no multicolor part list");
    };
    let param = param.name.as_str();
    let prefix = format!("{param}=");
    let mut defines = params::defines(params);
    defines.retain(|d| !d.starts_with(&prefix));
    let defines = &defines;
    std::thread::scope(|scope| {
        let jobs: Vec<_> = (l.choices.iter())
            .enumerate()
            .map(|(i, c)| {
                scope.spawn(move || {
                    let mut defs = defines.clone();
                    defs.push(format!("{param}={}", Value::Str(c.value.clone()).to_scad()));
                    let out = openscad::render(cfg, file, &defs, cancel)
                        .with_context(|| format!("part '{}'", c.label))?;
                    Ok(Part {
                        name: c.label.clone(),
                        color: color(c.color, &out.log, i),
                        mesh: out.mesh,
                    })
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| job.join().expect("a render thread stopped"))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, color: [u8; 3], soup: &[[glam::Vec3; 3]]) -> Part {
        Part {
            name: name.into(),
            color,
            mesh: Mesh::from_soup(soup),
        }
    }

    #[test]
    fn faces_take_the_color_of_their_part() {
        use glam::Vec3;
        let v = |x: f32, y: f32| Vec3::new(x, y, 0.0);
        let a = [v(0.0, 0.0), v(1.0, 0.0), v(0.0, 1.0)];
        let b = [v(1.0, 0.0), v(2.0, 0.0), v(1.0, 1.0)];
        let other = [v(5.0, 5.0), v(6.0, 5.0), v(5.0, 6.0)];
        let parts = [part("a", [1, 0, 0], &[a]), part("b", [0, 0, 1], &[b])];
        let model = Mesh::from_soup(&[a, b, other]);
        assert_eq!(
            face_colors(&model, &parts),
            [Some([1, 0, 0]), Some([0, 0, 1]), None]
        );
    }
}
