// Data of the frame and of one draw. The other shaders start with this file.

struct Globals {
    view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    eye: vec4<f32>,
    // Width, height, line scale, 0.
    viewport: vec4<f32>,
    planes: array<vec4<f32>, 3>,
    // Direction to the sun, and 1 when the shadow is on.
    light: vec4<f32>,
    // Plane count, cut faces on.
    info: vec4<u32>,
    // Ground height, shadow strength, shadow texel size.
    ground: vec4<f32>,
};

struct Draw {
    color: vec4<f32>,
    color2: vec4<f32>,
    mask: u32,
    mode: u32,
    tint: f32,
    alpha: f32,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_cmp: sampler_comparison;
@group(1) @binding(0) var<uniform> d: Draw;

const SELECTED: u32 = 1u;
const HOVER: u32 = 8u;
const MIRROR: u32 = 16u;
const CAP: u32 = 32u;
const CLEAR: u32 = 64u;

// False when a plane of `d.mask` removes the point.
fn kept(p: vec3<f32>) -> bool {
    for (var i = 0u; i < 3u; i++) {
        if ((d.mask & (1u << i)) != 0u && i < g.info.x) {
            let c = g.planes[i];
            if (dot(c.xyz, p) + c.w < 0.0) {
                return false;
            }
        }
    }
    return true;
}

// 1 in the light, 0 in the shadow. 1 when the shadow is off.
fn sunlight(world: vec3<f32>) -> f32 {
    if (g.light.w < 0.5) {
        return 1.0;
    }
    let lp = g.light_vp * vec4<f32>(world, 1.0);
    let ndc = lp.xyz / lp.w;
    let uv = ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5, 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || ndc.z > 1.0) {
        return 1.0;
    }
    let t = g.ground.z;
    let z = ndc.z - 0.002;
    var sum = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let o = vec2<f32>(f32(x), f32(y)) * t;
            sum += textureSampleCompareLevel(shadow_map, shadow_cmp, uv + o, z);
        }
    }
    return sum / 9.0;
}
