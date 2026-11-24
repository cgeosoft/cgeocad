// Full screen fills: the background gradient and the stencil reset. And
// the ground that shows the shadow.

struct FillOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) t: f32,
};

// One triangle that covers the screen. `t` is 0 at the top, 1 at the bottom.
@vertex
fn vs_fill(@builtin(vertex_index) vi: u32) -> FillOut {
    let x = f32((vi << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vi & 2u) * 2.0 - 1.0;
    var o: FillOut;
    o.clip = vec4<f32>(x, y, 0.0, 1.0);
    o.t = (1.0 - y) * 0.5;
    return o;
}

// The gradient from `d.color` (top) to `d.color2` (bottom), in sRGB as egui.
@fragment
fn fs_gradient(in: FillOut) -> @location(0) vec4<f32> {
    return mix(d.color, d.color2, clamp(in.t, 0.0, 1.0));
}

struct GroundOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn vs_ground(@location(0) pos: vec3<f32>) -> GroundOut {
    var o: GroundOut;
    o.clip = g.view_proj * vec4<f32>(pos, 1.0);
    o.world = pos;
    return o;
}

// Black where the sun does not reach the ground, with the shadow strength.
@fragment
fn fs_ground(in: GroundOut) -> @location(0) vec4<f32> {
    let dark = (1.0 - sunlight(in.world)) * g.ground.y;
    return vec4<f32>(0.0, 0.0, 0.0, dark);
}

// For the stencil reset: the color mask is empty.
@fragment
fn fs_none() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}
