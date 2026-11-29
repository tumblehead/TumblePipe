// The GPU path's shadow maps (src/shadow.rs): each caster's corners drawn
// into a light's view, depth only, as shadow::render_maps draws them on the
// CPU: clip z / w * 0.5 + 0.5, a texel's depth at its centre.

struct VsIn {
    @location(0) pos: vec3<f32>,
    // Object to the view's clip space, composed in f64 on the CPU (gpu.rs
    // ShadowInstance), one row per vec4.
    @location(1) c0: vec4<f32>,
    @location(2) c1: vec4<f32>,
    @location(3) c2: vec4<f32>,
    @location(4) c3: vec4<f32>,
};

@vertex
fn vs_shadow(v: VsIn) -> @builtin(position) vec4<f32> {
    var c = v.pos.x * v.c0 + v.pos.y * v.c1 + v.pos.z * v.c2 + v.c3;
    // GL clip z in [-w, w] to wgpu's [0, w], as gpu.wgsl's vertex does.
    c.z = (c.z + c.w) * 0.5;
    return c;
}
