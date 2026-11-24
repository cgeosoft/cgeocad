// The overlay tubes (for example the slicer toolpaths) and the overlay
// faces. Same light as the toolpaths of 0.8.

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_path(@location(0) pos: vec3<f32>, @location(1) nrm: vec4<f32>, @location(2) col: vec4<f32>) -> Out {
    var o: Out;
    o.clip = g.view_proj * vec4<f32>(pos, 1.0);
    o.world = pos;
    o.nrm = nrm.xyz;
    o.color = col;
    return o;
}

@fragment
fn fs_path(in: Out, @builtin(front_facing) ff: bool) -> @location(0) vec4<f32> {
    if (!kept(in.world)) {
        discard;
    }
    var n = normalize(in.nrm);
    if (d.mode == 1u && !ff) {
        // Faces show the same light on both sides.
        n = -n;
    }
    let v = normalize(g.eye.xyz - in.world);
    let key = normalize(vec3<f32>(0.45, 0.3, 1.0));
    let diff = 0.3 + 0.45 * max(dot(n, key), 0.0) + 0.3 * max(dot(n, v), 0.0);
    let spec = pow(max(dot(n, normalize(key + v)), 0.0), 32.0) * 0.18;
    return vec4<f32>((in.color.rgb * diff + vec3<f32>(spec)) * d.tint, in.color.a);
}
