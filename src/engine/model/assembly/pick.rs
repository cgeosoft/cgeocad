use super::*;

impl Assembly {
    /// The part that a ray from `origin` in the direction `dir` hits first,
    /// and the distance to the hit in units of `dir`.
    ///
    /// - `offsets` moves each part, as in the view. A missing offset is zero.
    /// - `planes` are section planes in model space (before the offset). A
    ///   hit at the model point p counts only when
    ///   `plane.truncate().dot(p) + plane.w >= 0.0` for each plane.
    /// - `alpha` is the transparency of each part, 1 when it is missing. A
    ///   hit on a part that is not transparent (1) wins over a nearer hit on
    ///   a transparent part. A part with 0 is hidden: the ray goes through.
    ///
    /// Front and back faces count. Through a section cut, the ray hits a
    /// back face of the part that the cut shows. The search tests each
    /// triangle of each part that the ray can hit (a box test first), so
    /// use it for a click only.
    pub fn pick(
        &self,
        origin: Vec3,
        dir: Vec3,
        offsets: &[Vec3],
        planes: &[Vec4],
        alpha: &[f32],
    ) -> Option<(usize, f32)> {
        self.pick_triangle(origin, dir, offsets, planes, alpha)
            .map(|(i, _, t)| (i, t))
    }

    /// As `pick`, and also the triangle of the hit in `mesh`: (part,
    /// triangle, distance).
    pub fn pick_triangle(
        &self,
        origin: Vec3,
        dir: Vec3,
        offsets: &[Vec3],
        planes: &[Vec4],
        alpha: &[f32],
    ) -> Option<(usize, usize, f32)> {
        let inv = dir.recip();
        let kept = |p: Vec3| planes.iter().all(|c| c.truncate().dot(p) + c.w >= 0.0);
        // The nearest hit on a part that is not transparent, and on a
        // transparent part.
        let mut best: [Option<(usize, usize, f32)>; 2] = [None, None];
        for (i, part) in self.parts.iter().enumerate() {
            let o = origin - offsets.get(i).copied().unwrap_or(Vec3::ZERO);
            let a = alpha.get(i).copied().unwrap_or(1.0);
            if a <= 0.0 {
                continue;
            }
            let slot = &mut best[usize::from(a < 1.0)];
            let mut limit = slot.map_or(f32::INFINITY, |b| b.2);
            match ray_box(o, inv, &part.bounds) {
                Some(t) if t <= limit => {}
                _ => continue,
            }
            for k in part.tris.clone() {
                if let Some(t) = ray_triangle(o, dir, self.mesh.tri(k))
                    && t < limit
                    && kept(o + dir * t)
                {
                    limit = t;
                    *slot = Some((i, k, t));
                }
            }
        }
        best[0].or(best[1])
    }

    /// The part that holds triangle `tri` of the display mesh.
    #[allow(dead_code)]
    pub fn part_of(&self, tri: usize) -> Option<usize> {
        let i = self.parts.partition_point(|p| p.tris.end <= tri);
        (i < self.parts.len()).then_some(i)
    }

    /// The bounds of all parts, each one moved by its offset. A missing
    /// offset is zero.
    pub fn bounds(&self, offsets: &[Vec3]) -> Option<Bounds> {
        let mut parts = self.parts.iter().enumerate().map(|(i, p)| {
            let d = offsets.get(i).copied().unwrap_or(Vec3::ZERO);
            Bounds {
                min: p.bounds.min + d,
                max: p.bounds.max + d,
            }
        });
        let first = parts.next()?;
        Some(parts.fold(first, |a, b| Bounds {
            min: a.min.min(b.min),
            max: a.max.max(b.max),
        }))
    }

    /// The display mesh with each part moved by its offset, for the photo.
    /// The reference parts are not in it. The triangle order stays, so
    /// `paint` applies to it. Without a movement and without reference
    /// parts, this is the display mesh itself, and the path tracer keeps its
    /// geometry cache.
    pub fn moved(&self, offsets: &[Vec3]) -> Arc<Mesh> {
        if offsets.iter().all(|d| *d == Vec3::ZERO) && self.references() == 0 {
            return self.mesh.clone();
        }
        let src = &self.mesh;
        let mut out = Mesh {
            vertices: Vec::with_capacity(src.vertices.len()),
            triangles: Vec::with_capacity(src.triangles.len()),
        };
        // Parts can share a vertex (two shells that touch at a corner), so
        // each part gets its own copy of its vertices.
        let mut owner = vec![u32::MAX; src.vertices.len()];
        let mut index = vec![0u32; src.vertices.len()];
        for (i, p) in self.parts.iter().enumerate().filter(|(_, p)| !p.reference) {
            let d = offsets.get(i).copied().unwrap_or(Vec3::ZERO);
            for t in &src.triangles[p.tris.clone()] {
                out.triangles.push(t.map(|v| {
                    let v = v as usize;
                    if owner[v] != i as u32 {
                        owner[v] = i as u32;
                        index[v] = out.vertices.len() as u32;
                        out.vertices.push(src.vertices[v] + d);
                    }
                    index[v]
                }));
            }
        }
        Arc::new(out)
    }

    /// The albedo of each part for the path tracer. `colors` holds one
    /// sRGB color for each part.
    pub fn paint(&self, colors: &[[u8; 3]]) -> Paint {
        Paint::new(
            self.parts
                .iter()
                .zip(colors)
                .map(|(p, c)| (p.tris.end as u32, pathtrace::linear(*c))),
        )
    }
}

/// The distance along a ray to the triangle `[a, b, c]`, in units of `dir`,
/// or `None` when the ray does not hit it. Front and back faces count
/// (Moller-Trumbore test).
pub fn ray_triangle(origin: Vec3, dir: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det == 0.0 {
        // The ray is parallel to the triangle, or the triangle has no area.
        return None;
    }
    let inv = 1.0 / det;
    let s = origin - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t >= 0.0 && t.is_finite()).then_some(t)
}

/// The distance along a ray to the point where it goes into the box, 0 when
/// it starts in the box, or `None` when it does not touch the box. `inv` is
/// 1 / the direction of the ray. The box gets a small margin, so a hit on a
/// flat face stays in the box.
pub(super) fn ray_box(origin: Vec3, inv: Vec3, b: &Bounds) -> Option<f32> {
    let margin = b.size().max_element() * 1e-4 + 1e-5;
    let t1 = (b.min - margin - origin) * inv;
    let t2 = (b.max + margin - origin) * inv;
    let near = t1.min(t2).max_element().max(0.0);
    let far = t1.max(t2).min_element();
    (near <= far).then_some(near)
}
