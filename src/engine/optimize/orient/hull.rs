use super::*;

/// The convex hull of `p`, counter clockwise, without collinear points
/// (monotone chain).
pub(super) fn hull2(mut p: Vec<DVec2>) -> Vec<DVec2> {
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let turn = |o: DVec2, a: DVec2, b: DVec2| (a - o).perp_dot(b - o);
    let mut h: Vec<DVec2> = Vec::with_capacity(p.len() + 1);
    for &q in &p {
        while h.len() >= 2 && turn(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
            h.pop();
        }
        h.push(q);
    }
    let lower = h.len() + 1;
    for &q in p.iter().rev().skip(1) {
        while h.len() >= lower && turn(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
            h.pop();
        }
        h.push(q);
    }
    h.pop();
    h
}

/// The area of a counter clockwise polygon.
pub(super) fn poly_area(p: &[DVec2]) -> f64 {
    (0..p.len())
        .map(|i| p[i].perp_dot(p[(i + 1) % p.len()]))
        .sum::<f64>()
        * 0.5
}

/// The contact polygon of `pts` (points in one plane with the outward
/// normal `down`): its area, and true when `com` seen along `down` is in
/// the polygon (the part stands on it and does not fall over).
pub(super) fn support(pts: impl Iterator<Item = DVec3>, down: DVec3, com: DVec3) -> (f64, bool) {
    let (e1, e2) = down.normalize().any_orthonormal_pair();
    let to2 = |p: DVec3| DVec2::new(p.dot(e1), p.dot(e2));
    let poly = hull2(pts.map(to2).collect());
    if poly.len() < 3 {
        return (0.0, false);
    }
    let c = to2(com);
    let area = poly_area(&poly);
    let inside = (0..poly.len()).all(|i| {
        let a = poly[i];
        let e = poly[(i + 1) % poly.len()] - a;
        e.perp_dot(c - a) >= -1e-9 * e.length()
    });
    (area, area >= MIN_CONTACT && inside)
}

/// A face of the convex hull: joined coplanar hull facets.
pub(super) struct HullFace {
    /// The outward normal: this direction points down when the part lies
    /// on the face.
    pub(super) down: DVec3,
    /// The area of the face.
    pub(super) area: f64,
    /// The center of mass is above the face.
    pub(super) stable: bool,
}

/// The faces of the convex hull of `prep`. Each face is a set of
/// connected hull facets in one plane.
pub(super) fn hull_faces(prep: &Prep, com: DVec3) -> Vec<HullFace> {
    let facets = convex_hull(&prep.pts);
    let pts = &prep.pts;
    let info: Vec<(DVec3, f64)> = facets
        .iter()
        .map(|f| {
            let [a, b, c] = f.map(|i| pts[i]);
            let n = (b - a).cross(c - a);
            (n.normalize_or_zero(), n.length() * 0.5)
        })
        .collect();
    let mut owner: HashMap<(usize, usize), usize> = HashMap::new();
    for (i, f) in facets.iter().enumerate() {
        for k in 0..3 {
            owner.insert((f[k], f[(k + 1) % 3]), i);
        }
    }
    let mut order: Vec<usize> = (0..facets.len()).collect();
    order.sort_by(|&a, &b| info[b].1.total_cmp(&info[a].1));

    let mut group = vec![usize::MAX; facets.len()];
    let mut out = Vec::new();
    for &s in &order {
        if group[s] != usize::MAX || info[s].0 == DVec3::ZERO {
            continue;
        }
        // Grow the face from its largest facet. All facets must be near
        // the plane of this facet, so a curved surface does not join.
        let (n0, _) = info[s];
        let d0 = n0.dot(pts[facets[s][0]]);
        let id = out.len();
        group[s] = id;
        let mut members = vec![s];
        let mut next = 0;
        while next < members.len() {
            let f = facets[members[next]];
            next += 1;
            for k in 0..3 {
                let Some(&g) = owner.get(&(f[(k + 1) % 3], f[k])) else {
                    continue;
                };
                let near = facets[g]
                    .iter()
                    .all(|&v| (n0.dot(pts[v]) - d0).abs() <= MERGE_DIST);
                if group[g] == usize::MAX && info[g].0.dot(n0) >= MERGE_COS && near {
                    group[g] = id;
                    members.push(g);
                }
            }
        }
        let down = members
            .iter()
            .map(|&f| info[f].0 * info[f].1)
            .sum::<DVec3>()
            .normalize_or_zero();
        if down == DVec3::ZERO {
            continue;
        }
        let mut corners: Vec<usize> = members.iter().flat_map(|&f| facets[f]).collect();
        corners.sort_unstable();
        corners.dedup();
        let (area, stable) = support(corners.iter().map(|&i| pts[i]), down, com);
        out.push(HullFace { down, area, stable });
    }
    out
}

/// A facet of the 3D convex hull during the build.
pub(super) struct Facet {
    pub(super) v: [usize; 3],
    pub(super) n: DVec3,
    pub(super) d: f64,
    /// Points outside this facet that are not on the hull yet.
    pub(super) outside: Vec<usize>,
    pub(super) alive: bool,
}

impl Facet {
    pub(super) fn new(pts: &[DVec3], v: [usize; 3]) -> Facet {
        let [a, b, c] = v.map(|i| pts[i]);
        let n = (b - a).cross(c - a).normalize_or_zero();
        Facet {
            v,
            n,
            d: n.dot(a),
            outside: Vec::new(),
            alive: true,
        }
    }

    pub(super) fn dist(&self, p: DVec3) -> f64 {
        self.n.dot(p) - self.d
    }
}

/// The triangles of the 3D convex hull of `pts` (quickhull), counter
/// clockwise seen from outside. Empty when the points are flat. Points
/// nearer to the hull than a small tolerance are inside.
pub(super) fn convex_hull(pts: &[DVec3]) -> Vec<[usize; 3]> {
    let Some((lo, hi)) = bounds(pts) else {
        return Vec::new();
    };
    let scale = (hi - lo).max_element();
    if pts.len() < 4 || scale <= 0.0 {
        return Vec::new();
    }
    let eps = scale * 1e-6;

    // The first tetrahedron: the farthest pair of extreme points, the point
    // farthest from their line, and the point farthest from that plane.
    let mut ext = [0usize; 6];
    for (i, p) in pts.iter().enumerate() {
        for k in 0..3 {
            if p[k] < pts[ext[2 * k]][k] {
                ext[2 * k] = i;
            }
            if p[k] > pts[ext[2 * k + 1]][k] {
                ext[2 * k + 1] = i;
            }
        }
    }
    let (mut i0, mut i1, mut far) = (0, 0, -1.0);
    for a in 0..6 {
        for b in a + 1..6 {
            let d = pts[ext[a]].distance_squared(pts[ext[b]]);
            if d > far {
                (i0, i1, far) = (ext[a], ext[b], d);
            }
        }
    }
    if far.sqrt() <= eps {
        return Vec::new();
    }
    let dir = (pts[i1] - pts[i0]).normalize();
    let line_dist = |p: DVec3| {
        let r = p - pts[i0];
        (r - dir * r.dot(dir)).length()
    };
    let i2 = argmax(pts, line_dist);
    if line_dist(pts[i2]) <= eps {
        return Vec::new();
    }
    let n = (pts[i1] - pts[i0]).cross(pts[i2] - pts[i0]).normalize();
    let plane_dist = |p: DVec3| n.dot(p - pts[i0]).abs();
    let i3 = argmax(pts, plane_dist);
    if plane_dist(pts[i3]) <= eps {
        return Vec::new();
    }

    let tet = [i0, i1, i2, i3];
    let mut faces: Vec<Facet> = Vec::new();
    for (f, opp) in [
        ([0, 1, 2], 3),
        ([0, 1, 3], 2),
        ([0, 2, 3], 1),
        ([1, 2, 3], 0),
    ] {
        let mut v = f.map(|k| tet[k]);
        if Facet::new(pts, v).dist(pts[tet[opp]]) > 0.0 {
            v.swap(1, 2);
        }
        faces.push(Facet::new(pts, v));
    }
    let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        for k in 0..3 {
            edges.insert((f.v[k], f.v[(k + 1) % 3]), i);
        }
    }
    for (i, p) in pts.iter().enumerate() {
        if tet.contains(&i) {
            continue;
        }
        if let Some(f) = faces.iter_mut().find(|f| f.dist(*p) > eps) {
            f.outside.push(i);
        }
    }

    let mut mark: Vec<u32> = vec![0; faces.len()];
    let mut stamp = 0u32;
    let mut fi = 0;
    while fi < faces.len() {
        if !faces[fi].alive || faces[fi].outside.is_empty() {
            fi += 1;
            continue;
        }
        let face = &faces[fi];
        let (k, _) = face
            .outside
            .iter()
            .enumerate()
            .map(|(k, &i)| (k, face.dist(pts[i])))
            .fold((0, f64::MIN), |b, c| if c.1 > b.1 { c } else { b });
        let pi = face.outside[k];
        let p = pts[pi];

        // The facets that see p, and the horizon: their edges to facets
        // that do not see p.
        stamp += 1;
        mark[fi] = stamp;
        let mut visible = vec![fi];
        let mut horizon: Vec<(usize, usize)> = Vec::new();
        let mut next = 0;
        while next < visible.len() {
            let v = faces[visible[next]].v;
            next += 1;
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                match edges.get(&(b, a)) {
                    Some(&g) if mark[g] == stamp => {}
                    Some(&g) if faces[g].dist(p) > eps => {
                        mark[g] = stamp;
                        visible.push(g);
                    }
                    _ => horizon.push((a, b)),
                }
            }
        }
        if !one_loop(&horizon) {
            // Rounding made the horizon invalid. Ignore this point: it is
            // very near the hull.
            faces[fi].outside.swap_remove(k);
            continue;
        }

        let mut orphans = Vec::new();
        for &f in &visible {
            faces[f].alive = false;
            orphans.append(&mut faces[f].outside);
            let v = faces[f].v;
            for k in 0..3 {
                edges.remove(&(v[k], v[(k + 1) % 3]));
            }
        }
        let first_new = faces.len();
        for &(a, b) in &horizon {
            let id = faces.len();
            for e in [(a, b), (b, pi), (pi, a)] {
                edges.insert(e, id);
            }
            faces.push(Facet::new(pts, [a, b, pi]));
        }
        mark.resize(faces.len(), 0);
        for o in orphans {
            if o == pi {
                continue;
            }
            if let Some(f) = faces[first_new..].iter_mut().find(|f| f.dist(pts[o]) > eps) {
                f.outside.push(o);
            }
        }
    }
    faces.iter().filter(|f| f.alive).map(|f| f.v).collect()
}

/// The index of the point with the largest value of `f`.
pub(super) fn argmax(pts: &[DVec3], f: impl Fn(DVec3) -> f64) -> usize {
    let mut best = (0, f64::MIN);
    for (i, p) in pts.iter().enumerate() {
        let v = f(*p);
        if v > best.1 {
            best = (i, v);
        }
    }
    best.0
}

/// True when the directed edges make one closed loop.
pub(super) fn one_loop(edges: &[(usize, usize)]) -> bool {
    if edges.len() < 3 {
        return false;
    }
    let mut next = HashMap::with_capacity(edges.len());
    for &(a, b) in edges {
        if next.insert(a, b).is_some() {
            return false;
        }
    }
    let start = edges[0].0;
    let mut v = start;
    for step in 1..=edges.len() {
        match next.get(&v) {
            Some(&w) => v = w,
            None => return false,
        }
        if v == start {
            return step == edges.len();
        }
    }
    false
}
