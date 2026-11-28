// Lines as quads with a width in pixels. Each segment is 6 vertices.

struct Seg {
    // xyz, and the width in pixels in w.
    a: vec4<f32>,
    b: vec4<f32>,
    color: vec4<f32>,
};

@group(2) @binding(0) var<storage, read> segs: array<Seg>;

struct Inst {
    @location(2) m0: vec4<f32>,
    @location(3) m1: vec4<f32>,
    @location(4) m2: vec4<f32>,
    @location(5) m3: vec4<f32>,
    @location(6) n0: vec4<f32>,
    @location(7) n1: vec4<f32>,
    @location(8) n2: vec4<f32>,
    @location(9) color: vec4<f32>,
    @location(10) shift: vec3<f32>,
    @location(11) flags: u32,
};

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) world: vec3<f32>,
    @location(2) shift: vec3<f32>,
};

// The corner `k` (0 to 5) of the quad of the segment from `pa` to `pb`
// (clip space), `width` pixels wide.
fn corner(pa_in: vec4<f32>, pb_in: vec4<f32>, width: f32, k: u32) -> vec4<f32> {
    var pa = pa_in;
    var pb = pb_in;
    let eps = 1e-6;
    // Cut the segment at the near side of the eye.
    if (pa.w < eps && pb.w < eps) {
        return vec4<f32>(0.0, 0.0, 2.0, 1.0);
    }
    if (pa.w < eps) {
        pa = mix(pa, pb, (eps - pa.w) / (pb.w - pa.w));
    }
    if (pb.w < eps) {
        pb = mix(pb, pa, (eps - pb.w) / (pa.w - pb.w));
    }
    let half = g.viewport.xy * 0.5;
    let sa = pa.xy / pa.w * half;
    let sb = pb.xy / pb.w * half;
    var dir = sb - sa;
    let len = length(dir);
    if (len < 1e-6) {
        dir = vec2<f32>(1.0, 0.0);
    } else {
        dir = dir / len;
    }
    let across = vec2<f32>(-dir.y, dir.x) * (width * g.viewport.z * 0.5);
    // Triangles (0, 1, 2) and (2, 1, 3) of the corners a-, a+, b-, b+.
    var ids = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
    let c = ids[k];
    var p = pa;
    if (c >= 2u) {
        p = pb;
    }
    var side = -1.0;
    if (c == 1u || c == 3u) {
        side = 1.0;
    }
    let off = across * side / half;
    return vec4<f32>(p.xy + off * p.w, p.z, p.w);
}

@vertex
fn vs_seg(@builtin(vertex_index) vi: u32) -> Out {
    let s = segs[vi / 6u];
    var o: Out;
    o.clip = corner(g.view_proj * vec4<f32>(s.a.xyz, 1.0), g.view_proj * vec4<f32>(s.b.xyz, 1.0), s.a.w, vi % 6u);
    o.color = s.color;
    let t = f32((vi % 6u) == 2u || (vi % 6u) == 3u || (vi % 6u) == 5u);
    o.world = mix(s.a.xyz, s.b.xyz, t);
    o.shift = vec3<f32>(0.0);
    return o;
}

// The wireframe of a mesh instance.
@vertex
fn vs_edge(@builtin(vertex_index) vi: u32, i: Inst) -> Out {
    let s = segs[vi / 6u];
    let m = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    let wa = m * vec4<f32>(s.a.xyz, 1.0);
    let wb = m * vec4<f32>(s.b.xyz, 1.0);
    var o: Out;
    var width = s.a.w;
    var color = s.color;
    // The outline of a selected instance has the color and the width of the
    // draw, not of the wireframe.
    if (d.mode == 2u) {
        width = d.color2.x;
        color = d.color;
    }
    o.clip = corner(g.view_proj * wa, g.view_proj * wb, width, vi % 6u);
    o.color = color;
    let t = f32((vi % 6u) == 2u || (vi % 6u) == 3u || (vi % 6u) == 5u);
    o.world = mix(wa.xyz, wb.xyz, t);
    o.shift = i.shift;
    return o;
}

@fragment
fn fs_line(in: Out) -> @location(0) vec4<f32> {
    if (!kept(in.world - in.shift)) {
        discard;
    }
    return vec4<f32>(in.color.rgb * d.tint, in.color.a * d.alpha);
}
