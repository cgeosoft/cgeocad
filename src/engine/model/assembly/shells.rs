use super::*;

/// True when `pieces` are two or more and give more solids than `main`.
pub(super) fn divides(pieces: &[Part], main: &Mesh) -> bool {
    pieces.len() >= 2
        && pieces
            .iter()
            .map(|p| Assembly::solid_count(&p.mesh))
            .sum::<usize>()
            > Assembly::solid_count(main)
}

/// The triangles of `main` that are in no part, with only the vertices that
/// they use.
pub(super) fn leftover(main: &Mesh, parts: &[Part]) -> Mesh {
    // A triangle on a seam between parts has no part color, but all its
    // corners are part corners. The parts show it already.
    let known: HashSet<[u32; 3]> = (parts.iter())
        .flat_map(|p| p.mesh.vertices.iter().map(|&v| vertex_key(v)))
        .collect();
    let colors = crate::parts::face_colors(main, parts);
    let rest = (main.triangles.iter().zip(colors))
        .filter_map(|(t, c)| {
            let corner = |v: &u32| known.contains(&vertex_key(main.vertices[*v as usize]));
            (c.is_none() && !t.iter().all(corner)).then_some(*t)
        })
        .collect();
    // Where two parts touch, for example a stand on a plate, the build of
    // all parts can divide the faces there in a different way, with corners
    // that no part has. These triangles are in no part, but they lie on the
    // surface of a part: they are a seam. A part of the model that is in no
    // part list has its own surface.
    let out = compact(&main.vertices, off_surface(main, rest, parts));
    // A seam that the surface test did not do (see `SURFACE_WORK`) is a
    // flat patch when the parts touch on one face.
    let shells = shell_groups(&out);
    if !shells.iter().any(|s| flat(&out, s)) {
        return out;
    }
    let solid = (shells.into_iter())
        .filter(|s| !flat(&out, s))
        .flatten()
        .map(|t| out.triangles[t as usize]);
    compact(&out.vertices, solid)
}

/// The distance in mm from a part surface below which a leftover triangle
/// is a seam.
pub(super) const ON_SURFACE: f32 = 1e-3;
/// More work than this (leftover triangles times part triangles near them)
/// skips the surface test.
pub(super) const SURFACE_WORK: usize = 20_000_000;

/// The triangles `tris` of `main` whose center is not on the surface of a
/// part. The test is per triangle, against the part triangles in the
/// bounds of `tris`.
pub(super) fn off_surface(main: &Mesh, tris: Vec<[u32; 3]>, parts: &[Part]) -> Vec<[u32; 3]> {
    let corners = |t: &[u32; 3]| t.map(|v| main.vertices[v as usize]);
    let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for v in tris.iter().flat_map(corners) {
        min = min.min(v);
        max = max.max(v);
    }
    let (min, max) = (min - ON_SURFACE, max + ON_SURFACE);
    let near: Vec<[Vec3; 3]> = (parts.iter())
        .flat_map(|p| (0..p.mesh.triangles.len()).map(|i| p.mesh.tri(i)))
        .filter(|[a, b, c]| {
            a.min(*b).min(*c).cmple(max).all() && min.cmple(a.max(*b).max(*c)).all()
        })
        .collect();
    if near.is_empty() || tris.len().saturating_mul(near.len()) > SURFACE_WORK {
        return tris;
    }
    (tris.into_iter())
        .filter(|t| {
            let [a, b, c] = corners(t);
            let center = (a + b + c) / 3.0;
            !near.iter().any(|&n| on_triangle(center, n))
        })
        .collect()
}

/// True when `p` is on the triangle `[a, b, c]`, to `ON_SURFACE`.
pub(super) fn on_triangle(p: Vec3, [a, b, c]: [Vec3; 3]) -> bool {
    let n = (b - a).cross(c - a);
    let n2 = n.length_squared();
    if n2 <= f32::MIN_POSITIVE {
        return false;
    }
    let d = (p - a).dot(n);
    if d * d > ON_SURFACE * ON_SURFACE * n2 {
        return false;
    }
    // `p` moved onto the plane of the triangle: inside when it is on the
    // inner side of each edge. Each value is a barycentric weight times n2.
    let q = p - n * (d / n2);
    let tolerance = -1e-5 * n2;
    (b - a).cross(q - a).dot(n) >= tolerance
        && (c - b).cross(q - b).dot(n) >= tolerance
        && (a - c).cross(q - c).dot(n) >= tolerance
}

/// A mesh of the triangles `tris`, with only the vertices of `vertices`
/// that they use.
pub(super) fn compact(vertices: &[Vec3], tris: impl IntoIterator<Item = [u32; 3]>) -> Mesh {
    let mut out = Mesh::default();
    let mut index = vec![u32::MAX; vertices.len()];
    for t in tris {
        let t = t.map(|v| {
            let v = v as usize;
            if index[v] == u32::MAX {
                index[v] = out.vertices.len() as u32;
                out.vertices.push(vertices[v]);
            }
            index[v]
        });
        out.triangles.push(t);
    }
    out
}

/// True when all corners of the triangles `tris` of `mesh` are in one plane,
/// to 0.001 mm.
pub(super) fn flat(mesh: &Mesh, tris: &[u32]) -> bool {
    let normal = (tris.iter())
        .map(|&t| {
            let [a, b, c] = mesh.tri(t as usize);
            (b - a).cross(c - a)
        })
        .max_by(|x, y| x.length_squared().total_cmp(&y.length_squared()));
    let Some(n) = normal.and_then(|n| n.try_normalize()) else {
        return true;
    };
    let p = mesh.tri(tris[0] as usize)[0];
    (tris.iter())
        .flat_map(|&t| mesh.tri(t as usize))
        .all(|v| (v - p).dot(n).abs() < 1e-3)
}

/// The same key for the same position, as in `Mesh::from_soup`.
pub(super) fn vertex_key(v: Vec3) -> [u32; 3] {
    [
        (v.x + 0.0).to_bits(),
        (v.y + 0.0).to_bits(),
        (v.z + 0.0).to_bits(),
    ]
}

pub(super) fn edge_key(a: u32, b: u32) -> u64 {
    (a.min(b) as u64) << 32 | a.max(b) as u64
}

/// The connected shells of `mesh`: lists of triangle indices, in ascending
/// order. The shells are in the order of their first triangle.
pub(super) fn shell_groups(mesh: &Mesh) -> Vec<Vec<u32>> {
    let n = mesh.triangles.len();
    let mut keys: Vec<(u64, u32)> = Vec::with_capacity(n * 3);
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            keys.push((edge_key(t[k], t[(k + 1) % 3]), i as u32));
        }
    }
    keys.sort_unstable();
    let mut ds = crate::engine::DisjointSet::new(n);
    for w in keys.windows(2) {
        if w[0].0 == w[1].0 {
            ds.union(w[0].1 as usize, w[1].1 as usize);
        }
    }
    let mut group = vec![u32::MAX; n];
    let mut groups: Vec<Vec<u32>> = Vec::new();
    for i in 0..n as u32 {
        let r = ds.find(i as usize);
        if group[r] == u32::MAX {
            group[r] = groups.len() as u32;
            groups.push(Vec::new());
        }
        groups[group[r] as usize].push(i);
    }
    groups
}

/// Puts each cavity shell with its solid, and each sliver shell with the
/// nearest part. Then sorts the parts by volume, the largest first. Each
/// result holds the triangles of the solid first.
pub(super) fn solids(mesh: &Mesh, shells: Vec<Vec<u32>>) -> Vec<Vec<u32>> {
    let measure = |tris: &[u32]| {
        let first = mesh.vertices[mesh.triangles[tris[0] as usize][0] as usize];
        let (mut min, mut max) = (first, first);
        let mut volume = 0.0f64;
        for &t in tris {
            let [a, b, c] = mesh.tri(t as usize);
            min = min.min(a).min(b).min(c);
            max = max.max(a).max(b).max(c);
            volume += a.dot(b.cross(c)) as f64;
        }
        (volume / 6.0, min, max)
    };
    let stats: Vec<(f64, Vec3, Vec3)> = shells.iter().map(|s| measure(s)).collect();
    // Slivers: less than 1 mm^3 and less than a millionth of the total.
    let total: f64 = stats.iter().map(|s| s.0.abs()).sum();
    let tiny = (total * 1e-6).min(1.0);
    let mut real: Vec<bool> = stats.iter().map(|s| s.0.abs() >= tiny).collect();
    if !real.contains(&true) {
        real.fill(true);
    }
    // Solid shells, the smallest first, so a cavity finds its nearest solid.
    let mut solid: Vec<usize> = (0..shells.len())
        .filter(|&i| real[i] && stats[i].0 >= 0.0)
        .collect();
    solid.sort_by(|&a, &b| stats[a].0.total_cmp(&stats[b].0));
    let mut owner: Vec<usize> = (0..shells.len()).collect();
    for (i, &(volume, min, max)) in stats.iter().enumerate() {
        if !real[i] || volume >= 0.0 {
            continue;
        }
        let holds = |&&j: &&usize| {
            let (_, smin, smax) = stats[j];
            smin.cmple(min).all() && max.cmple(smax).all()
        };
        if let Some(&j) = solid.iter().find(holds) {
            owner[i] = j;
        }
    }
    let mut heads: Vec<usize> = (0..shells.len())
        .filter(|&i| real[i] && owner[i] == i)
        .collect();
    for i in (0..shells.len()).filter(|&i| !real[i]) {
        let (_, min, max) = stats[i];
        let gap = |&j: &usize| {
            let (_, jmin, jmax) = stats[j];
            (jmin - max).max(min - jmax).max(Vec3::ZERO).length()
        };
        if let Some(&j) = heads.iter().min_by(|a, b| gap(a).total_cmp(&gap(b))) {
            owner[i] = j;
        }
    }
    let mut net = vec![0.0f64; shells.len()];
    for (i, &o) in owner.iter().enumerate() {
        net[o] += stats[i].0;
    }
    heads.sort_by(|&a, &b| net[b].abs().total_cmp(&net[a].abs()).then(a.cmp(&b)));
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); shells.len()];
    for (i, &o) in owner.iter().enumerate() {
        if o != i {
            members[o].push(i);
        }
    }
    let mut shells: Vec<Option<Vec<u32>>> = shells.into_iter().map(Some).collect();
    heads
        .into_iter()
        .map(|h| {
            let mut tris = shells[h].take().unwrap_or_default();
            for &m in &members[h] {
                tris.extend(shells[m].take().unwrap_or_default());
            }
            tris
        })
        .collect()
}
