// Shaded meshes with instances. The light model is the one of the OpenGL
// renderer of 0.8 (`src/render.rs`), with an optional sun shadow.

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
    @location(0) world: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) shift: vec3<f32>,
    @location(4) @interpolate(flat) flags: u32,
};

const PURPLE: vec3<f32> = vec3<f32>(0.55, 0.18, 0.62);

@vertex
fn vs_mesh(@location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, i: Inst) -> Out {
    let m = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    let nm = mat3x3<f32>(i.n0.xyz, i.n1.xyz, i.n2.xyz);
    let w = m * vec4<f32>(pos, 1.0);
    var o: Out;
    o.clip = g.view_proj * w;
    o.world = w.xyz;
    o.nrm = nm * nrm;
    o.color = i.color;
    o.shift = i.shift;
    o.flags = i.flags;
    return o;
}

@fragment
fn fs_mesh(in: Out, @builtin(front_facing) ff: bool) -> @location(0) vec4<f32> {
    if (!kept(in.world - in.shift)) {
        discard;
    }
    let a = in.color.a;
    var base = in.color.rgb;
    var n = normalize(in.nrm);
    let front = ff != ((in.flags & MIRROR) != 0u);
    if (!front) {
        // Back faces show inside-out or open geometry. In a cut, the inside
        // shows in a dark part color, as the cut face.
        n = -n;
        if ((in.flags & CAP) != 0u) {
            base = in.color.rgb;
        } else if (g.info.x == 0u && a >= 1.0) {
            base = PURPLE;
        } else if (g.info.y == 1u && a >= 1.0) {
            base = in.color.rgb * 0.8;
        } else {
            base = in.color.rgb * 0.55;
        }
    }
    var hl = 0.0;
    if ((in.flags & SELECTED) != 0u) {
        hl = 1.0;
    } else if ((in.flags & HOVER) != 0u) {
        hl = 0.5;
    }
    let sun = sunlight(in.world);
    let v = normalize(g.eye.xyz - in.world);
    let key = normalize(vec3<f32>(0.45, 0.3, 1.0));
    let fill = normalize(vec3<f32>(-0.6, -0.4, 0.2));
    let diff = 0.22 + 0.5 * max(dot(n, key), 0.0) * sun + 0.15 * max(dot(n, fill), 0.0)
        + 0.25 * max(dot(n, v), 0.0);
    let spec = pow(max(dot(n, normalize(key + v)), 0.0), 48.0) * 0.3 * sun;
    let edge = 1.0 - max(dot(n, v), 0.0);
    let rim = pow(edge, 3.0) * 0.18;
    var c = base * diff * (1.0 + 0.1 * hl) + vec3<f32>(spec) + rim * vec3<f32>(1.0, 0.85, 0.7);
    // The selection: a white rim around the part. The outline of the part
    // (`vs_edge` with mode 2) is the main mark: the color of the part stays.
    c += hl * pow(edge, 2.0) * vec3<f32>(0.45);
    return vec4<f32>(pow(max(c, vec3<f32>(0.0)), vec3<f32>(0.95)), a);
}

struct ShadowOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) shift: vec3<f32>,
};

// The depth of the opaque instances, seen from the sun.
@vertex
fn vs_shadow(@location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, i: Inst) -> ShadowOut {
    let m = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    let w = m * vec4<f32>(pos, 1.0);
    var o: ShadowOut;
    o.clip = g.light_vp * w;
    o.world = w.xyz;
    o.shift = i.shift;
    return o;
}

// The part that the section removes casts no shadow.
@fragment
fn fs_shadow(in: ShadowOut) {
    if (!kept(in.world - in.shift)) {
        discard;
    }
}
