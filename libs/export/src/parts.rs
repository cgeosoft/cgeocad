//! A part of a multicolor model, and the part color of each triangle.

use cgeocad_geom::mesh::Mesh;
use std::collections::HashMap;

/// One part: its name, its color and its mesh.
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
