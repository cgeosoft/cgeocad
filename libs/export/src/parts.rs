//! A part of a multicolor model, and the part color of each triangle.

use cocad_geom::mesh::Mesh;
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
