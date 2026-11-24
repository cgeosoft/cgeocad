//! Moves and parts of a mesh.

use crate::mesh::{Bounds, Mesh};
use glam::{Mat4, Vec3};

/// `mesh` with each vertex moved by `m`. A matrix with a negative
/// determinant (a mirror) also turns the triangles, so that the faces still
/// point out.
pub fn transformed(mesh: &Mesh, m: Mat4) -> Mesh {
    let flip = m.determinant() < 0.0;
    Mesh {
        vertices: mesh
            .vertices
            .iter()
            .map(|v| m.transform_point3(*v))
            .collect(),
        triangles: if flip {
            mesh.triangles.iter().map(|t| [t[0], t[2], t[1]]).collect()
        } else {
            mesh.triangles.clone()
        },
    }
}

/// The triangles `tris` of `mesh` as a mesh of their own. Unused vertices
/// go away.
pub fn sub_mesh(mesh: &Mesh, tris: std::ops::Range<usize>) -> Mesh {
    let mut map = std::collections::HashMap::new();
    let mut out = Mesh::default();
    for t in &mesh.triangles[tris] {
        let t = t.map(|v| {
            *map.entry(v).or_insert_with(|| {
                out.vertices.push(mesh.vertices[v as usize]);
                (out.vertices.len() - 1) as u32
            })
        });
        out.triangles.push(t);
    }
    out
}

/// Moves `mesh` so that its lowest point is at z = 0 and the center of its
/// footprint is at x = y = 0. Returns the matrix of this move.
pub fn rest_on_bed(mesh: &Mesh) -> Mat4 {
    match mesh.bounds() {
        Some(b) => {
            let c = b.center();
            Mat4::from_translation(Vec3::new(-c.x, -c.y, -b.min.z))
        }
        None => Mat4::IDENTITY,
    }
}

/// The area of triangle `i` of `mesh`, in mm².
pub fn tri_area(mesh: &Mesh, i: usize) -> f32 {
    let [a, b, c] = mesh.tri(i);
    (b - a).cross(c - a).length() * 0.5
}

/// The bounds of `mesh`, or a zero box at the origin for an empty mesh.
pub fn bounds_or_zero(mesh: &Mesh) -> Bounds {
    mesh.bounds().unwrap_or(Bounds {
        min: Vec3::ZERO,
        max: Vec3::ZERO,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_keeps_the_volume_positive() {
        let m = crate::mesh::cube(10.0);
        let v = m.volume();
        let mirrored = transformed(&m, Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)));
        assert!((mirrored.volume() - v).abs() < 1e-3);
    }
}
