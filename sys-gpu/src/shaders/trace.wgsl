// The path tracer as a compute shader. A port of `src/pathtrace/trace.glsl`
// of 0.8 (and thus of `Scene::trace` in `src/pathtrace.rs`): the same
// materials, sky, key light, floor, section cut and random numbers. Each
// dispatch adds one sample to each pixel.

struct Params {
    size: vec2<u32>,
    pass_index: u32,
    npaint: u32,
    eye: vec4<f32>,
    fwd: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    // tan(fov / 2), aspect, roughness, layer height.
    cam: vec4<f32>,
    // Linear albedo of the model, and the floor height in w.
    color: vec4<f32>,
    horizon: vec4<f32>,
    // Zenith color, and the soft box strength in w.
    zenith: vec4<f32>,
    // Floor albedo, and the radius of the model in w.
    floor_albedo: vec4<f32>,
    center: vec4<f32>,
    // Key light direction, and its cos in w.
    key: vec4<f32>,
    // Key radiance, exposure scale for the tone map, clip ranges, planes.
    misc: vec4<f32>,
    nclip: u32,
    nplanes: u32,
    // The first row of this dispatch.
    row0: u32,
    // The end of the rows of this dispatch.
    row_end: u32,
    planes: array<vec4<f32>, 3>,
};

@group(0) @binding(0) var<uniform> P: Params;
// (v0, id), (e1, g.x), (e2, g.y), (n0, n1, n2, g.z) for each triangle.
@group(0) @binding(1) var<storage, read> tris: array<vec4<u32>>;
// (min, start), (max, count) for each node.
@group(0) @binding(2) var<storage, read> nodes: array<vec4<u32>>;
// (end, color) and (end, offset) ranges.
@group(0) @binding(3) var<storage, read> paint: array<vec4<u32>>;
@group(0) @binding(4) var<storage, read> clips: array<vec4<u32>>;
@group(0) @binding(5) var<storage, read_write> accum: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read_write> image: array<u32>;

const EPS: f32 = 1e-4;
const FMAX: f32 = 3.4028235e38;
const PI: f32 = 3.14159265;
const TAU: f32 = 6.28318531;

var<private> rng: u32;

fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn rnd() -> f32 {
    rng = pcg(rng);
    return f32(rng >> 8u) / 16777216.0;
}

fn sgn(v: f32) -> f32 {
    return select(-1.0, 1.0, v >= 0.0);
}

struct Tri {
    v0: vec3<f32>,
    e1: vec3<f32>,
    e2: vec3<f32>,
    g: vec3<f32>,
    id: u32,
};

fn load_tri(i: u32) -> Tri {
    let a = tris[i * 4u];
    let b = tris[i * 4u + 1u];
    let c = tris[i * 4u + 2u];
    let d = tris[i * 4u + 3u];
    var t: Tri;
    t.v0 = bitcast<vec3<f32>>(a.xyz);
    t.id = a.w;
    t.e1 = bitcast<vec3<f32>>(b.xyz);
    t.e2 = bitcast<vec3<f32>>(c.xyz);
    t.g = bitcast<vec3<f32>>(vec3<u32>(b.w, c.w, d.w));
    return t;
}

// The decode of the octahedral normal (`oct` on the CPU).
fn unoct(p: u32) -> vec3<f32> {
    let e = vec2<f32>(f32(bitcast<i32>(p << 16u) >> 16u), f32(bitcast<i32>(p) >> 16u)) / 32767.0;
    var n = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
    if (n.z < 0.0) {
        n = vec3<f32>((1.0 - abs(n.yx)) * vec2<f32>(sgn(n.x), sgn(n.y)), n.z);
    }
    return normalize(n);
}

fn tri_normal(i: u32, u: f32, v: f32) -> vec3<f32> {
    let d = tris[i * 4u + 3u];
    return normalize(unoct(d.x) * (1.0 - u - v) + unoct(d.y) * u + unoct(d.z) * v);
}

// The first range with an end above `tri`, or `n`.
fn range_paint(tri: u32) -> u32 {
    var lo = 0u;
    var hi = P.npaint;
    while (lo < hi) {
        let mid = (lo + hi) / 2u;
        if (paint[mid].x <= tri) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return lo;
}

fn range_clip(tri: u32) -> u32 {
    var lo = 0u;
    var hi = P.nclip;
    while (lo < hi) {
        let mid = (lo + hi) / 2u;
        if (clips[mid].x <= tri) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return lo;
}

fn albedo_of(id: u32) -> vec3<f32> {
    let k = range_paint(id);
    if (k < P.npaint) {
        return bitcast<vec3<f32>>(paint[k].yzw);
    }
    return P.color.xyz;
}

fn offset_of(id: u32) -> vec3<f32> {
    let k = range_clip(id);
    if (k < P.nclip) {
        return bitcast<vec3<f32>>(clips[k].yzw);
    }
    return vec3<f32>(0.0);
}

fn keeps(p: vec3<f32>, id: u32) -> bool {
    let q = p - offset_of(id);
    for (var k = 0u; k < P.nplanes; k++) {
        if (dot(P.planes[k].xyz, q) + P.planes[k].w < 0.0) {
            return false;
        }
    }
    return true;
}

struct Entry {
    t: f32,
    normal: vec3<f32>,
};

// The t where the ray goes into the kept space, or -1.
fn entry(o: vec3<f32>, d: vec3<f32>, id: u32) -> Entry {
    let q = o - offset_of(id);
    var best = 0.0;
    var found = false;
    var normal = vec3<f32>(0.0);
    for (var k = 0u; k < P.nplanes; k++) {
        let n = P.planes[k].xyz;
        let nd = dot(n, d);
        if (nd > 0.0) {
            let t = -(dot(n, q) + P.planes[k].w) / nd;
            if (!found || t > best) {
                best = t;
                found = true;
                normal = select(vec3<f32>(0.0), -normalize(n), length(n) > 0.0);
            }
        }
    }
    var e: Entry;
    e.t = select(-1.0, best, found && best > 0.0);
    e.normal = normal;
    return e;
}

fn slab(mn: vec3<f32>, mx: vec3<f32>, o: vec3<f32>, inv: vec3<f32>, t_max: f32) -> bool {
    let t0 = (mn - o) * inv;
    let t1 = (mx - o) * inv;
    let lo = min(t0, t1);
    let hi = max(t0, t1);
    let tmin = max(max(max(lo.x, lo.y), lo.z), 0.0);
    let tmax = min(min(min(hi.x, hi.y), hi.z), t_max);
    return tmin <= tmax;
}

struct Isect {
    ok: bool,
    t: f32,
    u: f32,
    v: f32,
};

fn intersect(t: Tri, o: vec3<f32>, d: vec3<f32>) -> Isect {
    var r: Isect;
    r.ok = false;
    let p = cross(d, t.e2);
    let det = dot(t.e1, p);
    if (abs(det) < 1e-12) {
        return r;
    }
    let inv = 1.0 / det;
    let s = o - t.v0;
    // A small tolerance closes the hairline gaps between long thin
    // neighbour triangles.
    let tol = 1e-5;
    r.u = dot(s, p) * inv;
    if (!(r.u >= -tol && r.u <= 1.0 + tol)) {
        return r;
    }
    let q = cross(s, t.e1);
    r.v = dot(d, q) * inv;
    if (r.v < -tol || r.u + r.v > 1.0 + tol) {
        return r;
    }
    let gd = dot(t.g, d);
    r.t = select(dot(t.e2, q) * inv, dot(t.g, t.v0 - o) / gd, abs(gd) > 1e-4);
    r.ok = r.t > EPS;
    return r;
}

struct Hit {
    ok: bool,
    t: f32,
    i: u32,
    u: f32,
    v: f32,
};

// `Scene::hit_mesh`: the nearest model hit before `t_max`.
fn hit_mesh(o: vec3<f32>, d: vec3<f32>, t_max: f32) -> Hit {
    let inv = 1.0 / d;
    var best: Hit;
    best.ok = false;
    best.t = t_max;
    var t_best = t_max;
    let cut = P.nplanes > 0u;
    var best_back = false;
    var stack: array<u32, 64>;
    stack[0] = 0u;
    var sp = 1;
    while (sp > 0) {
        sp--;
        let ni = stack[sp];
        let a = nodes[ni * 2u];
        let b = nodes[ni * 2u + 1u];
        let mn = bitcast<vec3<f32>>(a.xyz);
        let mx = bitcast<vec3<f32>>(b.xyz);
        let start = a.w;
        let count = b.w;
        let tie = select(0.0, EPS * (1.0 + abs(t_best)), cut);
        if (!slab(mn, mx, o, inv, t_best + tie)) {
            continue;
        }
        if (count > 0u) {
            for (var i = start; i < start + count; i++) {
                let tri = load_tri(i);
                let x = intersect(tri, o, d);
                if (!x.ok) {
                    continue;
                }
                var take: bool;
                let back = dot(tri.g, d) > 0.0;
                if (!cut) {
                    take = x.t < t_best;
                } else {
                    // A back face wins a near tie with a front face.
                    let near = abs(x.t - t_best) <= EPS * (1.0 + abs(t_best));
                    take = (x.t < t_best || (near && back && !best_back))
                        && !(near && best_back && !back)
                        && keeps(o + d * x.t, tri.id);
                }
                if (take) {
                    t_best = x.t;
                    best_back = back;
                    best.ok = true;
                    best.t = x.t;
                    best.i = i;
                    best.u = x.u;
                    best.v = x.v;
                }
            }
        } else if (sp + 2 <= 64) {
            stack[sp] = start;
            stack[sp + 1] = start + 1u;
            sp += 2;
        }
    }
    return best;
}

fn occluded(o: vec3<f32>, d: vec3<f32>) -> bool {
    return hit_mesh(o, d, FMAX).ok;
}

struct Basis {
    t: vec3<f32>,
    b: vec3<f32>,
};

// glam `any_orthonormal_vector` and its cross product.
fn basis(n: vec3<f32>) -> Basis {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let bb = n.x * n.y * a;
    var r: Basis;
    r.t = vec3<f32>(bb, s + n.y * n.y * a, -n.y);
    r.b = cross(n, r.t);
    return r;
}

fn sample_cosine(n: vec3<f32>) -> vec3<f32> {
    let u1 = rnd();
    let u2 = rnd();
    let r = sqrt(u1);
    let phi = TAU * u2;
    let k = basis(n);
    return normalize(k.t * (r * cos(phi)) + k.b * (r * sin(phi)) + n * sqrt(max(1.0 - u1, 0.0)));
}

fn sample_lobe(dir: vec3<f32>, ex: f32) -> vec3<f32> {
    let u1 = rnd();
    let u2 = rnd();
    let cos_t = pow(u1, 1.0 / (ex + 1.0));
    let sin_t = sqrt(max(1.0 - cos_t * cos_t, 0.0));
    let phi = TAU * u2;
    let k = basis(dir);
    return normalize(k.t * (sin_t * cos(phi)) + k.b * (sin_t * sin(phi)) + dir * cos_t);
}

fn sample_cone(dir: vec3<f32>, cos_max: f32) -> vec3<f32> {
    let u1 = rnd();
    let u2 = rnd();
    let cos_t = 1.0 - u1 * (1.0 - cos_max);
    let sin_t = sqrt(max(1.0 - cos_t * cos_t, 0.0));
    let phi = TAU * u2;
    let k = basis(dir);
    return k.t * (sin_t * cos(phi)) + k.b * (sin_t * sin(phi)) + dir * cos_t;
}

// `Scene::env`.
fn env(d: vec3<f32>, key: bool) -> vec3<f32> {
    let up = max(d.z, 0.0);
    let up3 = up * up * up;
    var c = mix(P.horizon.xyz, P.zenith.xyz, sqrt(up)) + vec3<f32>(P.zenith.w * up3 * up3);
    if (key && dot(d, P.key.xyz) > P.key.w) {
        c += vec3<f32>(P.misc.x);
    }
    return c;
}

fn max3(v: vec3<f32>) -> f32 {
    return max(v.x, max(v.y, v.z));
}

// `Scene::trace`.
fn trace(o_in: vec3<f32>, d_in: vec3<f32>) -> vec3<f32> {
    var o = o_in;
    var d = d_in;
    var l = vec3<f32>(0.0);
    var thr = vec3<f32>(1.0);
    var specular = true;
    let floor_z = P.color.w;
    let rough_model = P.cam.z;
    let layer = P.cam.w;
    let key_cos = P.key.w;
    for (var bounce = 0; bounce < 6; bounce++) {
        var floor_t = FMAX;
        if (d.z < 0.0 && o.z > floor_z) {
            floor_t = (floor_z - o.z) / d.z;
        }
        let h = hit_mesh(o, d, floor_t);
        var p: vec3<f32>;
        var n: vec3<f32>;
        var gn: vec3<f32>;
        var albedo: vec3<f32>;
        var rough: f32;
        var spec: f32;
        if (h.ok) {
            let tri = load_tri(h.i);
            // The cut face in front of the hit (`Scene::cap`).
            var tc = -1.0;
            var cap = vec3<f32>(0.0);
            if (P.nplanes > 0u && dot(tri.g, d) > 0.0) {
                let e = entry(o, d, tri.id);
                tc = e.t;
                cap = e.normal;
                if (tc >= h.t) {
                    tc = -1.0;
                }
            }
            albedo = albedo_of(tri.id);
            rough = rough_model;
            spec = 0.05;
            if (tc > 0.0) {
                p = o + d * tc;
                n = cap;
                gn = cap;
            } else {
                gn = tri.g;
                n = tri_normal(h.i, h.u, h.v);
                p = o + d * h.t;
                if (layer > 0.0 && abs(n.z) < 0.97) {
                    // Ripple the normal along the side: printed layers.
                    let up = normalize(vec3<f32>(0.0, 0.0, 1.0) - n * n.z);
                    let phase = (p.z - floor_z) / layer * TAU;
                    n = normalize(n + up * (0.35 * sin(phase)));
                }
            }
        } else if (floor_t < FMAX) {
            p = o + d * floor_t;
            // The far floor fades into the backdrop.
            let dist = length((p - P.center.xyz).xy) / P.floor_albedo.w;
            let fade = clamp((dist - 4.0) / 6.0, 0.0, 1.0);
            if (fade > 0.0) {
                l += thr * fade * env(normalize(vec3<f32>(d.x, d.y, 0.02)), false);
                thr *= 1.0 - fade;
                if (max3(thr) < 1e-3) {
                    break;
                }
            }
            n = vec3<f32>(0.0, 0.0, 1.0);
            gn = n;
            albedo = P.floor_albedo.xyz;
            rough = 0.6;
            spec = 0.02;
        } else {
            l += thr * env(d, specular);
            break;
        }
        // Face the ray.
        if (dot(gn, d) > 0.0) {
            gn = -gn;
            n = -n;
        }
        p += gn * EPS * (1.0 + max3(abs(p)) * 1e-4);

        // Direct key light.
        let ld = sample_cone(P.key.xyz, key_cos);
        let cos_l = dot(n, ld);
        if (cos_l > 0.0 && dot(gn, ld) > 0.0 && !occluded(p, ld)) {
            let omega = TAU * (1.0 - key_cos);
            l += thr * albedo * (1.0 / PI) * P.misc.x * cos_l * omega * (1.0 - spec);
        }

        // Next direction: glossy coat or diffuse base.
        let cos_v = clamp(dot(-d, n), 0.0, 1.0);
        let m = 1.0 - cos_v;
        let fresnel = spec + (1.0 - spec) * (m * m * m * m * m);
        if (rnd() < fresnel) {
            let r = reflect(d, n);
            let ex = 2.0 / (rough * rough * rough + 1e-3);
            d = sample_lobe(r, ex);
            if (dot(d, gn) <= 0.0) {
                break;
            }
            specular = rough < 0.4;
        } else {
            d = sample_cosine(n);
            if (dot(d, gn) <= 0.0) {
                d = sample_cosine(gn);
            }
            thr *= albedo;
            specular = false;
        }
        o = p;

        if (bounce >= 2) {
            let q = min(max3(thr), 0.95);
            if (rnd() > q) {
                break;
            }
            thr /= q;
        }
    }
    return l;
}

@compute @workgroup_size(8, 8)
fn trace_pass(@builtin(global_invocation_id) id: vec3<u32>) {
    let x = id.x;
    let y = id.y + P.row0;
    if (x >= P.size.x || y >= min(P.size.y, P.row_end)) {
        return;
    }
    rng = pcg(y * P.size.x + x + pcg(P.pass_index + 0x2545F491u));
    let th = P.cam.x;
    let aspect = P.cam.y;
    let sx = ((f32(x) + rnd()) / f32(P.size.x) * 2.0 - 1.0) * th * aspect;
    let sy = (1.0 - (f32(y) + rnd()) / f32(P.size.y) * 2.0) * th;
    let d = normalize(P.fwd.xyz + P.right.xyz * sx + P.up.xyz * sy);
    var c = trace(P.eye.xyz, d);
    // NaN and infinity give black, as in 0.8.
    if (any(c != c) || any(abs(c) > vec3<f32>(1e30))) {
        c = vec3<f32>(0.0);
    }
    let i = y * P.size.x + x;
    accum[i] += vec4<f32>(min(c, vec3<f32>(20.0)), 1.0);
}

fn srgb(v: f32) -> f32 {
    return select(1.055 * pow(v, 1.0 / 2.4) - 0.055, v * 12.92, v <= 0.0031308);
}

// Exposure, ACES filmic fit and sRGB, as `TONE_FS` of 0.8.
@compute @workgroup_size(8, 8)
fn tone_map(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= P.size.x || id.y >= P.size.y) {
        return;
    }
    let i = id.y * P.size.x + id.x;
    let x = accum[i].rgb * P.misc.y;
    let m = clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
    image[i] = pack4x8unorm(vec4<f32>(srgb(m.r), srgb(m.g), srgb(m.b), 1.0));
}
