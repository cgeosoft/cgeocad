use super::*;

pub(super) struct Tri {
    pub(super) v0: Vec3,
    pub(super) e1: Vec3,
    pub(super) e2: Vec3,
    /// Shading normals at the corners (smoothed below 30 degrees).
    pub(super) n: [Vec3; 3],
    /// Face normal, taken from a neighbour for sliver triangles.
    pub(super) g: Vec3,
    /// The index of the triangle in the mesh. The BVH changes the order.
    pub(super) id: u32,
}

#[derive(Clone, Copy)]
pub(super) struct Node {
    pub(super) min: Vec3,
    pub(super) max: Vec3,
    /// Leaf: first triangle. Inner: left child (right = left + 1).
    pub(super) start: u32,
    /// Triangles in a leaf, 0 for an inner node.
    pub(super) count: u32,
}

/// The part of a scene that depends only on the mesh. It is slow to build.
pub(super) struct Geometry {
    pub(super) tris: Vec<Tri>,
    pub(super) nodes: Vec<Node>,
    pub(super) floor: f32,
    pub(super) center: Vec3,
    pub(super) radius: f32,
}

/// The geometry of the mesh that was traced last. A new render of the same
/// mesh (camera or look change) uses it again.
pub(super) type Slot = Mutex<Option<(Weak<Mesh>, Arc<Geometry>)>>;
pub(super) static LAST: Slot = Mutex::new(None);

impl Geometry {
    /// The lock stays held during the build. A second render of the same mesh
    /// then waits for the first build and does not start its own.
    pub(super) fn cached(mesh: &Arc<Mesh>) -> Arc<Geometry> {
        Geometry::cached_in(&LAST, mesh)
    }

    pub(super) fn cached_in(slot: &Slot, mesh: &Arc<Mesh>) -> Arc<Geometry> {
        let mut last = slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((m, geo)) = last.as_ref()
            && std::ptr::eq(m.as_ptr(), Arc::as_ptr(mesh))
        {
            return geo.clone();
        }
        // Release the old geometry before the build, to keep peak memory low.
        *last = None;
        let geo = Arc::new(Geometry::new(mesh));
        *last = Some((Arc::downgrade(mesh), geo.clone()));
        geo
    }

    pub(super) fn new(mesh: &Mesh) -> Geometry {
        let b = mesh.bounds().expect("empty mesh");
        let face_n = robust_normals(mesh);
        let mut vert_faces: Vec<Vec<u32>> = vec![Vec::new(); mesh.vertices.len()];
        for (i, t) in mesh.triangles.iter().enumerate() {
            for &v in t {
                vert_faces[v as usize].push(i as u32);
            }
        }
        let flat = flat_faces(mesh, &face_n);
        let cos30 = 30f32.to_radians().cos();
        let mut tris: Vec<Tri> = mesh
            .triangles
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let [a, bb, c] = mesh.tri(i);
                let fn_ = face_n[i];
                if flat[i] {
                    return Tri {
                        v0: a,
                        e1: bb - a,
                        e2: c - a,
                        n: [fn_; 3],
                        g: fn_,
                        id: i as u32,
                    };
                }
                let n = t.map(|v| {
                    let s: Vec3 = vert_faces[v as usize]
                        .iter()
                        .map(|&f| face_n[f as usize])
                        .filter(|m| m.dot(fn_) > cos30)
                        .sum();
                    s.normalize_or(fn_)
                });
                Tri {
                    v0: a,
                    e1: bb - a,
                    e2: c - a,
                    n,
                    g: fn_,
                    id: i as u32,
                }
            })
            .collect();

        let n = tris.len();
        let mut nodes = Vec::with_capacity(n * 2 / 3 + 1);
        nodes.push(Node {
            min: Vec3::ZERO,
            max: Vec3::ZERO,
            start: 0,
            count: 0,
        });
        build(&mut tris, &mut nodes, 0, 0, n);
        Geometry {
            tris,
            nodes,
            floor: b.min.z - 1e-3,
            center: b.center(),
            radius: (b.size().length() * 0.5).max(1.0),
        }
    }
}

/// Builds the BVH node at `slot` for triangles `start..end`. The two
/// children of an inner node sit next to each other.
pub(super) fn build(
    tris: &mut [Tri],
    nodes: &mut Vec<Node>,
    slot: usize,
    start: usize,
    end: usize,
) {
    let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let (mut cmin, mut cmax) = (min, max);
    for t in &tris[start..end] {
        for p in [t.v0, t.v0 + t.e1, t.v0 + t.e2] {
            min = min.min(p);
            max = max.max(p);
        }
        let c = t.v0 + (t.e1 + t.e2) / 3.0;
        cmin = cmin.min(c);
        cmax = cmax.max(c);
    }
    nodes[slot] = Node {
        min,
        max,
        start: start as u32,
        count: (end - start) as u32,
    };
    if end - start <= 4 {
        return;
    }
    let ext = cmax - cmin;
    let axis = if ext.x >= ext.y && ext.x >= ext.z {
        0
    } else if ext.y >= ext.z {
        1
    } else {
        2
    };
    let mid = (start + end) / 2;
    let key = |t: &Tri| (t.v0 + (t.e1 + t.e2) / 3.0)[axis];
    tris[start..end].select_nth_unstable_by(mid - start, |a, b| key(a).total_cmp(&key(b)));
    let left = nodes.len();
    nodes.push(nodes[slot]);
    nodes.push(nodes[slot]);
    nodes[slot].start = left as u32;
    nodes[slot].count = 0;
    build(tris, nodes, left, start, mid);
    build(tris, nodes, left + 1, mid, end);
}

/// Face normals. Sliver triangles (almost no area for their length) get
/// the normal of their best-shaped neighbour: their own is numerical noise.
pub(super) fn robust_normals(mesh: &Mesh) -> Vec<Vec3> {
    let n = mesh.triangles.len();
    let quality = |i: usize| {
        let [a, b, c] = mesh.tri(i);
        let longest = (b - a)
            .length_squared()
            .max((c - b).length_squared())
            .max((a - c).length_squared());
        (b - a).cross(c - a).length() / longest.max(1e-20)
    };
    let q: Vec<f32> = (0..n).map(quality).collect();
    let mut normals: Vec<Vec3> = (0..n).map(|i| mesh.normal(i)).collect();
    let mut edge_face = std::collections::HashMap::with_capacity(n * 3);
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            edge_face.insert((t[k], t[(k + 1) % 3]), i);
        }
    }
    const SLIVER: f32 = 1e-3;
    // A few rounds, so chains of slivers take the normal from a good face.
    let mut good: Vec<bool> = q.iter().map(|&x| x >= SLIVER).collect();
    for _ in 0..8 {
        let mut changed = false;
        for i in 0..n {
            if good[i] {
                continue;
            }
            let t = mesh.triangles[i];
            // The neighbour that agrees most with the sliver's own (noisy) normal.
            let own = normals[i];
            let best = (0..3)
                .filter_map(|k| edge_face.get(&(t[(k + 1) % 3], t[k])).copied())
                .filter(|&j| good[j])
                .max_by(|&a, &b| own.dot(normals[a]).total_cmp(&own.dot(normals[b])));
            if let Some(j) = best.filter(|&j| own == Vec3::ZERO || own.dot(normals[j]) > 0.9) {
                normals[i] = normals[j];
                good[i] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    normals
}

/// Faces of large planar areas. They keep their face normal; only the narrow
/// facets of curved surfaces ($fn steps) get smooth normals.
pub(super) fn flat_faces(mesh: &Mesh, face_n: &[Vec3]) -> Vec<bool> {
    let n = mesh.triangles.len();
    let mut edge_face = std::collections::HashMap::with_capacity(n * 3);
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            edge_face.insert((t[k], t[(k + 1) % 3]), i);
        }
    }
    let area = |i: usize| {
        let [a, b, c] = mesh.tri(i);
        (b - a).cross(c - a).length() * 0.5
    };
    let total: f32 = (0..n).map(area).sum();
    let mut group = vec![usize::MAX; n];
    let mut flat = vec![false; n];
    for seed in 0..n {
        if group[seed] != usize::MAX {
            continue;
        }
        group[seed] = seed;
        let mut members = vec![seed];
        let mut k = 0;
        while k < members.len() {
            let i = members[k];
            k += 1;
            let t = mesh.triangles[i];
            for e in 0..3 {
                if let Some(&j) = edge_face.get(&(t[(e + 1) % 3], t[e]))
                    && group[j] == usize::MAX
                    && face_n[j].dot(face_n[seed]) > 0.99999
                {
                    group[j] = seed;
                    members.push(j);
                }
            }
        }
        let a: f32 = members.iter().map(|&i| area(i)).sum();
        if members.len() > 2 || a > total * 0.02 {
            for i in members {
                flat[i] = true;
            }
        }
    }
    flat
}

pub(super) fn slab(min: Vec3, max: Vec3, o: Vec3, inv: Vec3, t_max: f32) -> bool {
    let t0 = (min - o) * inv;
    let t1 = (max - o) * inv;
    let tmin = t0.min(t1).max_element().max(0.0);
    let tmax = t0.max(t1).min_element().min(t_max);
    tmin <= tmax
}

pub(super) fn intersect(t: &Tri, o: Vec3, d: Vec3) -> Option<(f32, f32, f32)> {
    let p = d.cross(t.e2);
    let det = t.e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - t.v0;
    // A small tolerance closes the hairline gaps between long thin
    // neighbour triangles, where rays would slip through.
    const TOL: f32 = 1e-5;
    let u = s.dot(p) * inv;
    if !(-TOL..=1.0 + TOL).contains(&u) {
        return None;
    }
    let q = s.cross(t.e1);
    let v = d.dot(q) * inv;
    if v < -TOL || u + v > 1.0 + TOL {
        return None;
    }
    // Distance from the face plane: exact also for slivers, where the
    // barycentric distance drifts and puts the hit under the surface.
    let gd = t.g.dot(d);
    let tt = if gd.abs() > 1e-4 {
        t.g.dot(t.v0 - o) / gd
    } else {
        t.e2.dot(q) * inv
    };
    (tt > EPS).then_some((tt, u, v))
}
