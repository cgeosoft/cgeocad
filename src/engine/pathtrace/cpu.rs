use super::*;

pub(super) struct Scene {
    pub(super) geo: Arc<Geometry>,
    pub(super) look: Look,
    pub(super) paint: Option<Arc<Paint>>,
    /// The section cut. The rays ignore the removed side of the mesh.
    pub(super) clip: Option<Arc<Clip>>,
    pub(super) key_dir: Vec3,
    pub(super) key_cos: f32,
    pub(super) key_radiance: f32,
}

pub(super) const EPS: f32 = 1e-4;

/// The colors of a studio. The CPU and the GPU tracer use the same values.
pub(super) struct StudioColors {
    /// Environment at the horizon and at the zenith.
    pub(super) horizon: Vec3,
    pub(super) zenith: Vec3,
    /// Strength of the soft box overhead.
    pub(super) top: f32,
    pub(super) floor: Vec3,
}

pub(super) fn studio(s: Studio) -> StudioColors {
    match s {
        Studio::Dark => StudioColors {
            horizon: Vec3::splat(0.012),
            zenith: Vec3::new(0.03, 0.032, 0.038),
            top: 0.35,
            floor: Vec3::splat(0.05),
        },
        Studio::Light => StudioColors {
            horizon: Vec3::splat(0.75),
            zenith: Vec3::new(0.95, 0.96, 0.98),
            top: 0.6,
            floor: Vec3::splat(0.7),
        },
    }
}

impl std::ops::Deref for Scene {
    type Target = Geometry;
    fn deref(&self) -> &Geometry {
        &self.geo
    }
}

impl Scene {
    pub(super) fn cached(mesh: &Arc<Mesh>, look: Look) -> Scene {
        Scene::with(Geometry::cached(mesh), look)
    }

    pub(super) fn with(geo: Arc<Geometry>, look: Look) -> Scene {
        let key_dir = Vec3::new(0.45, -0.55, 0.85).normalize();
        let key_cos = 8f32.to_radians().cos();
        let solid_angle = 2.0 * std::f32::consts::PI * (1.0 - key_cos);
        let key_irradiance = match look.studio {
            Studio::Dark => 2.6,
            Studio::Light => 1.6,
        };
        Scene {
            geo,
            look,
            paint: None,
            clip: None,
            key_dir,
            key_cos,
            key_radiance: key_irradiance / solid_angle,
        }
    }

    /// Environment radiance. `key` adds the key light when the ray sees it.
    pub(super) fn env(&self, d: Vec3, key: bool) -> Vec3 {
        let up = d.z.max(0.0);
        let s = studio(self.look.studio);
        // Sky gradient plus a large soft box overhead.
        let mut c = s.horizon.lerp(s.zenith, up.sqrt()) + Vec3::splat(s.top * up.powi(6));
        if key && d.dot(self.key_dir) > self.key_cos {
            c += Vec3::splat(self.key_radiance);
        }
        c
    }

    pub(super) fn floor_albedo(&self) -> Vec3 {
        studio(self.look.studio).floor
    }

    /// Nearest model hit: (t, triangle, u, v). With a section cut, the hits
    /// on the removed side do not count.
    pub(super) fn hit_mesh(&self, o: Vec3, d: Vec3, t_max: f32) -> Option<(f32, usize, f32, f32)> {
        let inv = d.recip();
        let mut best: Option<(f32, usize, f32, f32)> = None;
        let mut t_best = t_max;
        // With a section cut, a back face wins a near tie with a front face.
        // Where a part touches another part, the ray then finds the back
        // face of the cut part and shows its cut face (see `cap`).
        let tie = |t: f32| match self.clip {
            Some(_) => EPS * (1.0 + t.abs()),
            None => 0.0,
        };
        let mut best_back = false;
        let mut stack = [0u32; 64];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if !slab(node.min, node.max, o, inv, t_best + tie(t_best)) {
                continue;
            }
            if node.count > 0 {
                for i in node.start..node.start + node.count {
                    let tri = &self.tris[i as usize];
                    let Some((t, u, v)) = intersect(tri, o, d) else {
                        continue;
                    };
                    let take = match &self.clip {
                        None => t < t_best,
                        Some(c) => {
                            let back = tri.g.dot(d) > 0.0;
                            let near = (t - t_best).abs() <= tie(t_best);
                            (t < t_best || (near && back && !best_back))
                                && !(near && best_back && !back)
                                && c.keeps(o + d * t, tri.id)
                        }
                    };
                    if take {
                        t_best = t;
                        best_back = tri.g.dot(d) > 0.0;
                        best = Some((t, i as usize, u, v));
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.start;
                stack[sp + 1] = node.start + 1;
                sp += 2;
            }
        }
        best
    }

    /// The cut face in front of the hit `(t, i)` of `hit_mesh`: (t, normal).
    /// When the ray leaves the solid at the hit (a back face) and went into
    /// the kept space after its start, the ray went into the solid through a
    /// cut face. A shadow ray needs no cut face: the hit behind it occludes
    /// too.
    pub(super) fn cap(&self, o: Vec3, d: Vec3, t: f32, i: usize) -> Option<(f32, Vec3)> {
        let clip = self.clip.as_ref()?;
        let tri = &self.tris[i];
        if tri.g.dot(d) <= 0.0 {
            return None;
        }
        clip.entry(o, d, tri.id).filter(|(tc, _)| *tc < t)
    }

    pub(super) fn occluded(&self, o: Vec3, d: Vec3) -> bool {
        self.hit_mesh(o, d, f32::MAX).is_some()
    }

    pub(super) fn trace(&self, mut o: Vec3, mut d: Vec3, rng: &mut Rng) -> Vec3 {
        let mut l = Vec3::ZERO;
        let mut thr = Vec3::ONE;
        let mut specular = true;
        for bounce in 0..6 {
            let floor_t = if d.z < 0.0 && o.z > self.floor {
                (self.floor - o.z) / d.z
            } else {
                f32::MAX
            };
            let hit = self.hit_mesh(o, d, floor_t);
            let cap = hit.and_then(|(t, i, _, _)| self.cap(o, d, t, i));
            let (p, mut n, gn, albedo, rough, spec) = match (hit, cap) {
                (Some((_, i, _, _)), Some((tc, cap))) => {
                    // The ray goes into the solid through the cut face.
                    let albedo = (self.paint.as_ref())
                        .and_then(|paint| paint.color(self.tris[i].id))
                        .unwrap_or(self.look.color);
                    (o + d * tc, cap, cap, albedo, self.look.roughness, 0.05)
                }
                (Some((t, i, u, v)), None) => {
                    let tri = &self.tris[i];
                    let gn = tri.g;
                    let mut n =
                        (tri.n[0] * (1.0 - u - v) + tri.n[1] * u + tri.n[2] * v).normalize();
                    let p = o + d * t;
                    if self.look.layer_lines > 0.0 && n.z.abs() < 0.97 {
                        // Ripple the normal up and down along the side: printed layers.
                        let up = (Vec3::Z - n * n.z).normalize();
                        let phase =
                            (p.z - self.floor) / self.look.layer_lines * std::f32::consts::TAU;
                        n = (n + up * (0.35 * phase.sin())).normalize();
                    }
                    let albedo = (self.paint.as_ref())
                        .and_then(|paint| paint.color(tri.id))
                        .unwrap_or(self.look.color);
                    (p, n, gn, albedo, self.look.roughness, 0.05)
                }
                (None, _) if floor_t < f32::MAX => {
                    let p = o + d * floor_t;
                    // Far floor fades into the backdrop.
                    let dist = (p - self.center).truncate().length() / self.radius;
                    let fade = ((dist - 4.0) / 6.0).clamp(0.0, 1.0);
                    if fade > 0.0 {
                        l += thr * fade * self.env(Vec3::new(d.x, d.y, 0.02).normalize(), false);
                        thr *= 1.0 - fade;
                        if thr.max_element() < 1e-3 {
                            break;
                        }
                    }
                    (p, Vec3::Z, Vec3::Z, self.floor_albedo(), 0.6, 0.02)
                }
                (None, _) => {
                    l += thr * self.env(d, specular);
                    break;
                }
            };
            // Face the ray.
            let (gn, flip) = if gn.dot(d) > 0.0 {
                (-gn, true)
            } else {
                (gn, false)
            };
            if flip {
                n = -n;
            }
            let p = p + gn * EPS * (1.0 + p.abs().max_element() * 1e-4);

            // Direct key light.
            let ld = sample_cone(self.key_dir, self.key_cos, rng);
            let cos_l = n.dot(ld);
            if cos_l > 0.0 && gn.dot(ld) > 0.0 && !self.occluded(p, ld) {
                let omega = 2.0 * std::f32::consts::PI * (1.0 - self.key_cos);
                l += thr
                    * albedo
                    * (1.0 / std::f32::consts::PI)
                    * self.key_radiance
                    * cos_l
                    * omega
                    * (1.0 - spec);
            }

            // Next direction: glossy coat or diffuse base.
            let cos_v = (-d).dot(n).clamp(0.0, 1.0);
            let fresnel = spec + (1.0 - spec) * (1.0 - cos_v).powi(5);
            if rng.f() < fresnel {
                let r = d.reflect(n);
                let exp = 2.0 / (rough * rough * rough + 1e-3);
                d = sample_lobe(r, exp, rng);
                if d.dot(gn) <= 0.0 {
                    break;
                }
                specular = rough < 0.4;
            } else {
                d = sample_cosine(n, rng);
                if d.dot(gn) <= 0.0 {
                    d = sample_cosine(gn, rng);
                }
                thr *= albedo;
                specular = false;
            }
            o = p;

            if bounce >= 2 {
                let q = thr.max_element().min(0.95);
                if rng.f() > q {
                    break;
                }
                thr /= q;
            }
        }
        l
    }

    /// One sample for every pixel, rows spread over all cores.
    pub(super) fn pass(
        &self,
        cam: &Camera,
        w: usize,
        h: usize,
        pass: u32,
        accum: &mut [Vec3],
        cancel: &AtomicBool,
    ) {
        let fwd = (cam.target - cam.eye).normalize();
        let right = fwd.cross(Vec3::Z).normalize_or(Vec3::X);
        let up = right.cross(fwd);
        let th = (cam.fov * 0.5).tan();
        let aspect = w as f32 / h as f32;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let rows_per = h.div_ceil(threads * 4).max(1);
        let chunks: Vec<(usize, &mut [Vec3])> = accum
            .chunks_mut(rows_per * w)
            .enumerate()
            .map(|(i, c)| (i * rows_per, c))
            .collect();
        let queue = Mutex::new(chunks);
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    loop {
                        let Some((y0, rows)) = queue.lock().unwrap().pop() else {
                            break;
                        };
                        if cancel.load(Ordering::Relaxed) {
                            break;
                        }
                        for (k, px) in rows.iter_mut().enumerate() {
                            let (x, y) = (k % w, y0 + k / w);
                            let mut rng = Rng::new((y * w + x) as u64, pass as u64);
                            let sx = ((x as f32 + rng.f()) / w as f32 * 2.0 - 1.0) * th * aspect;
                            let sy = (1.0 - (y as f32 + rng.f()) / h as f32 * 2.0) * th;
                            let d = (fwd + right * sx + up * sy).normalize();
                            let c = self.trace(cam.eye, d, &mut rng);
                            // Clamp fireflies.
                            *px += c.min(Vec3::splat(20.0));
                        }
                    }
                });
            }
        });
    }
}

// ------------------------------------------------------------- sampling ----

pub(super) struct Rng(u64);

impl Rng {
    pub(super) fn new(pixel: u64, pass: u64) -> Rng {
        let mut r = Rng(pixel.wrapping_mul(0x9E3779B97F4A7C15)
            ^ pass.wrapping_mul(0xD1B54A32D192ED03)
            ^ 0x2545F4914F6CDD1D);
        r.next();
        r
    }
    pub(super) fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    pub(super) fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

pub(super) fn basis(n: Vec3) -> (Vec3, Vec3) {
    let a = n.any_orthonormal_vector();
    (a, n.cross(a))
}

pub(super) fn sample_cosine(n: Vec3, rng: &mut Rng) -> Vec3 {
    let (u1, u2) = (rng.f(), rng.f());
    let r = u1.sqrt();
    let phi = std::f32::consts::TAU * u2;
    let (t, b) = basis(n);
    (t * (r * phi.cos()) + b * (r * phi.sin()) + n * (1.0 - u1).max(0.0).sqrt()).normalize()
}

/// Phong-style lobe around `dir`.
pub(super) fn sample_lobe(dir: Vec3, exp: f32, rng: &mut Rng) -> Vec3 {
    let (u1, u2) = (rng.f(), rng.f());
    let cos_t = u1.powf(1.0 / (exp + 1.0));
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let phi = std::f32::consts::TAU * u2;
    let (t, b) = basis(dir);
    (t * (sin_t * phi.cos()) + b * (sin_t * phi.sin()) + dir * cos_t).normalize()
}

pub(super) fn sample_cone(dir: Vec3, cos_max: f32, rng: &mut Rng) -> Vec3 {
    let (u1, u2) = (rng.f(), rng.f());
    let cos_t = 1.0 - u1 * (1.0 - cos_max);
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let phi = std::f32::consts::TAU * u2;
    let (t, b) = basis(dir);
    t * (sin_t * phi.cos()) + b * (sin_t * phi.sin()) + dir * cos_t
}
