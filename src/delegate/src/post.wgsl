// The GPU path's post pass: src/composite.rs (ambient_occlusion, blur_pass,
// light, resolve) as compute passes over the render buffer gpu.wgsl drew,
// so only the finished image and its depth leave the card. composite.rs is
// the reference and the tests in gpu.rs hold the two together; the constants
// come from it through `g` rather than being copied here. Keep the two in
// step.
//
// Per layer (sample) of the render buffer: `distances`, `occlude`,
// `blur_across`, `blur_down`, `accumulate`; then `finish` once.

struct Globals {
    // width, height, layers, taps per tier per sample
    size: vec4<u32>,
    // rotation period P, 1 = ambient occlusion on, shading (0 lit, 1 clay,
    // 2 albedo, 3 occlusion), blur radius in pixels
    mode: vec4<u32>,
    // composite::Unproject: scale.0, scale.1, inv.0, inv.1
    scale: vec4<f32>,
    // the projection's terms x8, x12, y9, y13
    proj: vec4<f32>,
    // w11, w15, |proj[5]| * height / 2 (pixels_per_unit), AO_MAX_SCREEN * height
    proj_w: vec4<f32>,
    // AO_TIERS: radius, strength (xy, zw); tier2's z 1 = the radiance
    // cascades bounce light (lit and clay shading)
    tiers01: vec4<f32>,
    tier2: vec4<f32>,
    // AO_FADE_PX.0, AO_FADE_PX.1, AO_GAIN, AO_BIAS
    ao: vec4<f32>,
    // lights::Lighting (gpu.rs Lights): the sky ambient and in w the lamp
    // count; the ground ambient; the Blinn highlight's SPECULAR and
    // SHININESS (composite::light)
    sky: vec4<f32>,
    ground: vec4<f32>,
    spec: vec4<f32>,
    // CLAY_ALBEDO, 1 / layers
    clay: vec4<f32>,
    // BACKDROP_TOP, BACKDROP_BOTTOM (display-referred), 1 = transparent
    // background (no backdrop, alpha = coverage; composite.rs's Frame::alpha),
    // 1 = see-through surfaces to blend over each sample (accum_tex, reveal_tex)
    backdrop: vec4<f32>,
    // composite::rotation_pattern, row by row, 4 a vec4
    pattern: array<vec4<u32>, 4>,
    // the lamps, `sky.w` of them
    lamps: array<Lamp, 16>,
};

// lights::Lamp, as gpu.wgsl's: xyz the unit direction towards it (w 0,
// directional) or its position (w 1 a point, 2 a point lighting the side it
// faces), camera space; rgb its light (a point's at unit distance), w the
// least squared distance; xyz the unit direction a facing lamp emits towards.
struct Lamp {
    at: vec4<f32>,
    color: vec4<f32>,
    axis: vec4<f32>,
};

struct Layer {
    // this layer's sample offset from the pixel centre (x, y down)
    offset: vec4<f32>,
    // layer index, first of its taps in `spirals`
    index: vec4<u32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<uniform> layer: Layer;
// the render buffer: surface colour and, in a, depth (1 = nothing drawn);
// the camera-space normal (oct_encode, xy), the surface's highlight
// (composite::Highlight::pack, z) and distance (w)
@group(0) @binding(2) var albedo_tex: texture_2d_array<f32>;
@group(0) @binding(3) var normal_tex: texture_2d_array<f32>;
// composite::spirals of every layer: cos, sin, distance along the radius
@group(0) @binding(4) var<storage, read> spirals: array<vec4<f32>>;
// this layer's distances, -1 where nothing was drawn (the CPU's NaN)
@group(0) @binding(5) var<storage, read_write> distance: array<f32>;
@group(0) @binding(6) var<storage, read_write> occlusion: array<f32>;
@group(0) @binding(7) var<storage, read_write> across: array<f32>;
@group(0) @binding(8) var<storage, read_write> color: array<vec4<f32>>;
@group(0) @binding(9) var<storage, read_write> depth: array<f32>;
// the see-through surfaces' weighted sums (lit colour times opacity, and
// opacity) and revealage, per layer (composite.rs Samples::accum, reveal);
// read only when g.backdrop.w says there are any
@group(0) @binding(10) var accum_tex: texture_2d_array<f32>;
@group(0) @binding(11) var reveal_tex: texture_2d_array<f32>;
// Radiance cascades' bounce (g.tier2.z != 0): each pixel's light from the
// surfaces about it (w * h of them), each probe's after those (cascade
// after cascade, as in `across`), then w * h more for the blur to go
// across into.
@group(0) @binding(12) var<storage, read_write> bounce: array<vec4<f32>>;

// The scene lights' shadows (src/shadow.rs; shadow::gpu_data lays this out
// and holds every number in it): the maps the frame's casters were drawn
// into (gpu.rs, shadow.wgsl) and what they are looked up with.
struct ShadowView {
    // camera to the view's clip space, one row per vec4
    clip0: vec4<f32>,
    clip1: vec4<f32>,
    clip2: vec4<f32>,
    clip3: vec4<f32>,
    // left, top, side (texels), layer
    rect: vec4<f32>,
    // near, far, texel, 1 = perspective
    params: vec4<f32>,
    // its right, up and back axes, camera space
    right: vec4<f32>,
    up: vec4<f32>,
    back: vec4<f32>,
};

struct LampShadow {
    // kind (0 none, 1 cascades, 2 one view, 3 a cube), first view, softness
    info: vec4<f32>,
    // cascades: the near end of the first and the far end of each
    bounds: vec4<f32>,
};

struct Shadows {
    // map size, 1 = shadows on, cascades, the noise tile's side
    head: vec4<f32>,
    // NORMAL_OFFSET, MIN_NL, PCF_RADIUS, CASCADE_BLEND
    k0: vec4<f32>,
    // PCSS_RADIUS least, greatest
    k1: vec4<f32>,
    // DEPTH_BIAS per cascade
    bias: vec4<f32>,
    lamps: array<LampShadow, 16>,
    // two taps a vec4
    poisson: array<vec4<f32>, 12>,
    search: array<vec4<f32>, 4>,
    // the blue noise, four values a vec4, row by row
    noise: array<vec4<f32>, 1024>,
    views: array<ShadowView>,
};

@group(1) @binding(0) var shadow_maps: texture_depth_2d_array;
@group(1) @binding(1) var<storage, read> sh: Shadows;

fn unproject(sx: f32, sy: f32, d: f32) -> vec3<f32> {
    let ndc_x = sx * g.scale.x - 1.0;
    let ndc_y = 1.0 - sy * g.scale.y;
    let cw = g.proj_w.y - d * g.proj_w.x;
    return vec3<f32>((ndc_x * cw + d * g.proj.x - g.proj.y) * g.scale.z,
                     (ndc_y * cw + d * g.proj.z - g.proj.w) * g.scale.w,
                     -d);
}

fn pixels_per_unit(d: f32) -> f32 {
    let cw = max(abs(-d * g.proj_w.x + g.proj_w.y), 1e-12);
    return g.proj_w.z / cw;
}

fn safe_normalize(a: vec3<f32>) -> vec3<f32> {
    let len = sqrt(dot(a, a));
    if (len > 1e-20) {
        return a * (1.0 / len);
    }
    return vec3<f32>(0.0, 0.0, 1.0);
}

// gpu.wgsl's oct_encode undone: the unit normal.
fn oct_decode(e: vec2<f32>) -> vec3<f32> {
    var n = vec3<f32>(e.x, e.y, 1.0 - abs(e.x) - abs(e.y));
    let t = max(-n.z, 0.0);
    n.x = n.x + select(t, -t, n.x >= 0.0);
    n.y = n.y + select(t, -t, n.y >= 0.0);
    return safe_normalize(n);
}

// composite::Highlight::unpack: strength, exponent; out of range, the rig's.
fn unpack_highlight(packed: f32) -> vec2<f32> {
    if (!(packed >= 0.0 && packed < 16777216.0)) {
        return g.spec.xy;
    }
    let word = u32(packed);
    return vec2<f32>(f32(word & 65535u) / 1024.0, f32(word >> 16u));
}

fn texel(at: vec2<u32>) -> vec2<i32> {
    return vec2<i32>(i32(at.x), i32(at.y));
}

fn inside(id: vec3<u32>) -> bool {
    return id.x < g.size.x && id.y < g.size.y;
}

@compute @workgroup_size(8, 8)
fn distances(@builtin(global_invocation_id) id: vec3<u32>) {
    if (!inside(id)) {
        return;
    }
    let l = i32(layer.index.x);
    let z = textureLoad(albedo_tex, texel(id.xy), l, 0).w;
    var d = -1.0;
    if (z < 1.0) {
        d = textureLoad(normal_tex, texel(id.xy), l, 0).w;
    }
    distance[id.y * g.size.x + id.x] = d;
}

fn tier(t: u32) -> vec2<f32> {
    if (t == 0u) {
        return g.tiers01.xy;
    }
    if (t == 1u) {
        return g.tiers01.zw;
    }
    return g.tier2.xy;
}

// composite::ambient_occlusion, one sample.
@compute @workgroup_size(8, 8)
fn occlude(@builtin(global_invocation_id) id: vec3<u32>) {
    if (!inside(id)) {
        return;
    }
    let w = g.size.x;
    let h = g.size.y;
    let at = id.y * w + id.x;
    let d = distance[at];
    if (d < 0.0) {
        occlusion[at] = 1.0;
        return;
    }
    let ox = layer.offset.x;
    let oy = layer.offset.y;
    let fx = f32(id.x) + 0.5;
    let fy = f32(id.y) + 0.5;
    let p = unproject(fx + ox, fy + oy, d);
    let n = oct_decode(textureLoad(normal_tex, texel(id.xy), i32(layer.index.x), 0).xy);
    let period = g.mode.x;
    let cell = (id.y % period) * period + id.x % period;
    let turn = g.pattern[cell / 4u][cell % 4u];
    let taps = g.size.w;
    let first = layer.index.y + turn * taps;
    let ppu = pixels_per_unit(d);
    let bias = g.ao.w;
    var ao = 1.0;
    for (var t = 0u; t < 3u; t = t + 1u) {
        let rs = tier(t);
        let r_px = min(rs.x * ppu, g.proj_w.w);
        let fade = smoothstep(g.ao.x, g.ao.y, r_px);
        if (fade <= 0.0) {
            continue; // finer than a pixel here
        }
        let inv_r = ppu / r_px;
        var occluded = 0.0;
        for (var k = 0u; k < taps; k = k + 1u) {
            let tap = spirals[first + k];
            let dist = max(r_px * tap.z, 1.0);
            var qx = fx + tap.x * dist;
            var qy = fy - tap.y * dist;
            if (qx < 0.0 || qy < 0.0 || qx >= f32(w) || qy >= f32(h)) {
                continue;
            }
            qx = floor(qx);
            qy = floor(qy);
            let dq = distance[u32(qy) * w + u32(qx)];
            if (dq < 0.0) {
                continue; // nothing drawn there
            }
            let q = unproject(qx + 0.5 + ox, qy + 0.5 + oy, dq);
            let v = q - p;
            let vv = dot(v, v);
            if (vv <= 1e-12) {
                continue;
            }
            let inv_len = 1.0 / sqrt(vv);
            let falloff = smoothstep(0.0, 1.0, 2.0 - 2.0 * inv_r / inv_len);
            occluded = occluded + max(dot(v, n) * inv_len - bias, 0.0) * falloff;
        }
        let o = min(g.ao.z * occluded / (f32(taps) * (1.0 - bias)), 1.0);
        ao = ao * clamp(1.0 - fade * rs.y * o, 0.0, 1.0);
    }
    occlusion[at] = ao;
}

fn blur_source(at: u32, from_occlusion: bool) -> f32 {
    if (from_occlusion) {
        return occlusion[at];
    }
    return across[at];
}

fn pow8(x: f32) -> f32 {
    let x2 = x * x;
    let x4 = x2 * x2;
    return x4 * x4;
}

// composite::blur_pass, one sample: across rows from `occlusion` into
// `across`, or down columns from `across` back into `occlusion`.
fn blur(id: vec3<u32>, horizontal: bool) -> f32 {
    let w = g.size.x;
    let h = g.size.y;
    let at = id.y * w + id.x;
    let l = i32(layer.index.x);
    let n = textureLoad(normal_tex, texel(id.xy), l, 0);
    if (n.w <= 0.0) {
        return blur_source(at, horizontal); // nothing drawn
    }
    let nn = oct_decode(n.xy);
    let radius = g.mode.w;
    let period = g.mode.x;
    let inv_gap = 1.0 / max(0.02 * n.w, 1e-6);
    var pos = id.y;
    var len = h;
    if (horizontal) {
        pos = id.x;
        len = w;
    }
    var lo = 0u;
    if (pos > radius) {
        lo = pos - radius;
    }
    let hi = min(pos + radius, len - 1u);
    var sums = array<f32, 4>(0.0, 0.0, 0.0, 0.0);
    var weights = array<f32, 4>(0.0, 0.0, 0.0, 0.0);
    var phase = lo % period;
    for (var q = lo; q <= hi; q = q + 1u) {
        var xy = vec2<u32>(id.x, q);
        if (horizontal) {
            xy = vec2<u32>(q, id.y);
        }
        let m = textureLoad(normal_tex, texel(xy), l, 0);
        if (m.w > 0.0) {
            let agree = pow8(max(dot(nn, oct_decode(m.xy)), 0.0));
            let gap = abs(m.w - n.w) * inv_gap;
            var spatial = 1.0;
            if (max(q, pos) - min(q, pos) == radius) {
                spatial = 0.5;
            }
            let wgt = spatial * agree / (1.0 + gap * gap);
            sums[phase] = sums[phase] + blur_source(xy.y * w + xy.x, horizontal) * wgt;
            weights[phase] = weights[phase] + wgt;
        }
        phase = phase + 1u;
        if (phase == period) {
            phase = 0u;
        }
    }
    var sum = 0.0;
    var weight = 0.0;
    for (var i = 0u; i < period; i = i + 1u) {
        let wt = weights[i];
        if (wt > 0.0) {
            let share = min(wt, 1.0);
            sum = sum + sums[i] / wt * share;
            weight = weight + share;
        }
    }
    if (weight > 0.0) {
        return sum / weight;
    }
    return blur_source(at, horizontal);
}

@compute @workgroup_size(8, 8)
fn blur_across(@builtin(global_invocation_id) id: vec3<u32>) {
    if (!inside(id)) {
        return;
    }
    across[id.y * g.size.x + id.x] = blur(id, true);
}

@compute @workgroup_size(8, 8)
fn blur_down(@builtin(global_invocation_id) id: vec3<u32>) {
    if (!inside(id)) {
        return;
    }
    occlusion[id.y * g.size.x + id.x] = blur(id, false);
}

// The bounce's blur: the occlusion's depth and normal weights (taps on
// this surface only, depth within 2%), tapering
// over a wider reach (the coarsest probes' spacing twice over, every other
// pixel), across rows from the bounce into the scratch past the probes,
// down columns back. The probes' few directions each would otherwise show
// as blotches a probe wide.
const BOUNCE_BLUR_PX: u32 = 16u;

fn blur_bounce(id: vec3<u32>, horizontal: bool) -> vec3<f32> {
    let w = g.size.x;
    let h = g.size.y;
    let plane = w * h;
    let scratch = plane + rc_offset(RC_CASCADES);
    var src = scratch;
    if (horizontal) {
        src = 0u;
    }
    let at = id.y * w + id.x;
    let l = i32(layer.index.x);
    let n = textureLoad(normal_tex, texel(id.xy), l, 0);
    if (n.w <= 0.0) {
        return bounce[src + at].xyz;
    }
    let nn = oct_decode(n.xy);
    let inv_gap = 1.0 / max(0.02 * n.w, 1e-6);
    var pos = id.y;
    var len = h;
    if (horizontal) {
        pos = id.x;
        len = w;
    }
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    for (var k = -i32(BOUNCE_BLUR_PX); k <= i32(BOUNCE_BLUR_PX); k = k + 2) {
        let q = i32(pos) + k;
        if (q < 0 || q >= i32(len)) {
            continue;
        }
        var xy = vec2<u32>(id.x, u32(q));
        if (horizontal) {
            xy = vec2<u32>(u32(q), id.y);
        }
        let m = textureLoad(normal_tex, texel(xy), l, 0);
        let gap = abs(m.w - n.w) * inv_gap;
        // This surface only, as in the merge (depth within 2%).
        if (m.w > 0.0 && gap < 1.0) {
            let agree = pow8(max(dot(nn, oct_decode(m.xy)), 0.0));
            let f = f32(k) / f32(BOUNCE_BLUR_PX);
            let wgt = (1.0 - f * f) * agree / (1.0 + gap * gap);
            sum = sum + bounce[src + xy.y * w + xy.x].xyz * wgt;
            weight = weight + wgt;
        }
    }
    if (weight > 0.0) {
        return sum / weight;
    }
    return bounce[src + at].xyz;
}

@compute @workgroup_size(8, 8)
fn blur_bounce_across(@builtin(global_invocation_id) id: vec3<u32>) {
    if (!inside(id)) {
        return;
    }
    let plane = g.size.x * g.size.y;
    bounce[plane + rc_offset(RC_CASCADES) + id.y * g.size.x + id.x] = vec4<f32>(blur_bounce(id, true), 0.0);
}

@compute @workgroup_size(8, 8)
fn blur_bounce_down(@builtin(global_invocation_id) id: vec3<u32>) {
    if (!inside(id)) {
        return;
    }
    bounce[id.y * g.size.x + id.x] = vec4<f32>(blur_bounce(id, false), 0.0);
}

// TP #109 phase 2: occlusion from a multi-resolution probe gather
// (screen-space radiance cascades as azeroth runs them: every cascade
// marches from its probe out to its full range, no interval split), in
// place of `occlude` under Frame::ao_cascades, from the first sample only
// (gpu.rs post_pass); GPU only, the CPU path has none. Each
// cascade reaches RC_RADII: a probe every 2, 4, 8
// pixels looking in 4, 16, 64 directions over the hemisphere about its
// normal, its occlusion the mean over them of 1 - t / radius at the first
// hit t. The probes sit in `across` (free until the blur), cascade
// after cascade; `occlude_cascades` merges each cascade's four nearest
// probes into the pixel, weighted by how well their depth and normal agree.
//
// They bounce light too (lit and clay shading, g.tier2.z): `radiance` first
// writes the light each pixel sends on into `color`; a probe's ray that hits
// adds the light of the pixel it hit, and the probe keeps the mean over its
// directions in `bounce`. The merge takes the bounce of the cascade whose
// occlusion it keeps (the light from what took the sky away),
// `blur_bounce_*` smooth it, and `accumulate` adds it times the surface's
// colour: one bounce of the ambient and the lamps, shadowed. Measured
// against Karma's one diffuse bounce on a coloured room (scratch stage,
// 16 px blocks): the bounce follows Karma's with correlation 0.73 to 0.84
// per channel at about four fifths of its strength (what lies off screen or
// past the reach adds none).

const RC_CASCADES: u32 = 3u;
// Each cascade's reach (scene units) and the most of the screen's height
// it may span: the last reaches across a room, which the bounce needs and
// which brings the occlusion closer to a dome's (Karma, no bounce: 0.83
// correlation over 16 px blocks, 0.69 at 2.4 units and 40%).
const RC_RADII = array<f32, 3>(0.15, 0.6, 6.0);
const RC_MAX_SCREEN: f32 = 0.7;

fn rc_radius(c: u32) -> f32 {
    return RC_RADII[c];
}

fn rc_max_px() -> f32 {
    return RC_MAX_SCREEN * f32(g.size.y);
}

fn rc_spacing(c: u32) -> u32 {
    return 2u << c;
}

fn rc_directions(c: u32) -> u32 {
    return 4u << (2u * c);
}

fn rc_steps(c: u32) -> u32 {
    return 8u + 4u * c;
}

fn rc_grid(c: u32) -> vec2<u32> {
    let s = rc_spacing(c);
    return vec2<u32>((g.size.x + s - 1u) / s, (g.size.y + s - 1u) / s);
}

fn rc_offset(c: u32) -> u32 {
    var o = 0u;
    for (var k = 0u; k < c; k = k + 1u) {
        let gk = rc_grid(k);
        o = o + gk.x * gk.y;
    }
    return o;
}

// The pixel a probe stands on: the middle of its block, on screen.
fn rc_pixel(c: u32, probe: vec2<u32>) -> vec2<u32> {
    let s = rc_spacing(c);
    return min(probe * s + vec2<u32>(s / 2u), vec2<u32>(g.size.x - 1u, g.size.y - 1u));
}

// Camera space to the screen (pixels, y down) and distance: `unproject`
// undone.
fn project(q: vec3<f32>) -> vec3<f32> {
    let d = -q.z;
    let cw = g.proj_w.y - d * g.proj_w.x;
    if (abs(cw) < 1e-12 || g.scale.z == 0.0 || g.scale.w == 0.0) {
        return vec3<f32>(-1.0, -1.0, d);
    }
    let ndc_x = (q.x / g.scale.z - d * g.proj.x + g.proj.y) / cw;
    let ndc_y = (q.y / g.scale.w - d * g.proj.z + g.proj.w) / cw;
    return vec3<f32>((ndc_x + 1.0) / g.scale.x, (1.0 - ndc_y) / g.scale.y, d);
}

fn rc_noise(xy: vec2<u32>) -> f32 {
    let side = u32(sh.head.w);
    let at = (xy.y % side) * side + xy.x % side;
    return sh.noise[at / 4u][at % 4u];
}

// One cascade's probe: its occlusion, -1 where it stands on nothing.
@compute @workgroup_size(8, 8)
fn probes(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = id.z;
    if (c >= RC_CASCADES) {
        return;
    }
    let grid = rc_grid(c);
    if (id.x >= grid.x || id.y >= grid.y) {
        return;
    }
    let out = rc_offset(c) + id.y * grid.x + id.x;
    let px = rc_pixel(c, id.xy);
    let w = g.size.x;
    let h = g.size.y;
    let plane = w * h;
    let gi = g.tier2.z != 0.0;
    let d = distance[px.y * w + px.x];
    if (d < 0.0) {
        across[out] = -1.0;
        return;
    }
    let ppu = pixels_per_unit(d);
    let r_px = min(rc_radius(c) * ppu, rc_max_px());
    if (smoothstep(g.ao.x, g.ao.y, r_px) <= 0.0) {
        across[out] = 0.0; // finer than a pixel here
        if (gi) {
            bounce[plane + out] = vec4<f32>(0.0);
        }
        return;
    }
    let radius = r_px / ppu;
    let p0 = unproject(f32(px.x) + 0.5 + layer.offset.x, f32(px.y) + 0.5 + layer.offset.y, d);
    let n = oct_decode(textureLoad(normal_tex, texel(px), i32(layer.index.x), 0).xy);
    // A frame about the normal.
    var t1 = cross(n, vec3<f32>(0.0, 1.0, 0.0));
    if (dot(t1, t1) < 1e-6) {
        t1 = cross(n, vec3<f32>(1.0, 0.0, 0.0));
    }
    t1 = normalize(t1);
    let t2 = cross(n, t1);
    let p = p0 + n * (radius * 0.02);
    // Turned per probe by blue noise and per sample by the layer's share.
    let turn = rc_noise(px) + f32(layer.index.x) / f32(max(g.size.z, 1u));
    let jitter = rc_noise(px + vec2<u32>(17u, 31u));
    let dirs = rc_directions(c);
    let steps = rc_steps(c);
    let thickness = radius;
    var occluded = 0.0;
    var gathered = vec3<f32>(0.0);
    for (var k = 0u; k < dirs; k = k + 1u) {
        // Cosine-weighted over the hemisphere: a spiral of `dirs` points,
        // none within AO_BIAS of the tangent plane (a curved surface's
        // tessellation, and the depth's quantising, would occlude them).
        let u1 = (f32(k) + 0.5) / f32(dirs) * (1.0 - g.ao.w * g.ao.w);
        let a = 6.2831855 * fract(f32(k) * 0.618034 + turn);
        let r = sqrt(u1);
        let wdir = t1 * (r * cos(a)) + t2 * (r * sin(a)) + n * sqrt(max(1.0 - u1, 0.0));
        for (var i = 0u; i < steps; i = i + 1u) {
            let f = (f32(i) + jitter) / f32(steps);
            let t = radius * f * f + radius * 0.02;
            // The pixel whose sample (at its centre + the layer's offset)
            // is nearest.
            let q = project(p + wdir * t) - vec3<f32>(layer.offset.x, layer.offset.y, 0.0);
            if (q.x < 0.0 || q.y < 0.0 || q.x >= f32(w) || q.y >= f32(h)) {
                break; // off screen: open sky
            }
            let ix = u32(q.x);
            let iy = u32(q.y);
            let dq = distance[iy * w + ix];
            if (dq < 0.0) {
                continue;
            }
            let behind = q.z - dq;
            if (behind > 0.0 && behind < thickness) {
                // The surface the pixel holds occludes only from above the
                // probe's tangent plane (AO_BIAS, as `occlude`'s taps): a
                // convex surface's own never is, however steeply the pixel's
                // one depth stands for the place the step landed on.
                let s = unproject(f32(ix) + 0.5 + layer.offset.x, f32(iy) + 0.5 + layer.offset.y, dq);
                let v = s - p0;
                if (dot(v, n) > g.ao.w * sqrt(dot(v, v))) {
                    let reach = 1.0 - t / radius;
                    occluded = occluded + reach;
                    if (gi) {
                        gathered = gathered + color[iy * w + ix].xyz;
                    }
                    break;
                }
            }
        }
    }
    across[out] = occluded / f32(dirs);
    if (gi) {
        bounce[plane + out] = vec4<f32>(gathered / f32(dirs), 0.0);
    }
}

// The probes merged into the pixel: `occlude`'s place.
@compute @workgroup_size(8, 8)
fn occlude_cascades(@builtin(global_invocation_id) id: vec3<u32>) {
    if (!inside(id)) {
        return;
    }
    let w = g.size.x;
    let at = id.y * w + id.x;
    let d = distance[at];
    let gi = g.tier2.z != 0.0;
    let plane = w * g.size.y;
    if (d < 0.0) {
        occlusion[at] = 1.0;
        if (gi) {
            bounce[at] = vec4<f32>(0.0);
        }
        return;
    }
    let l = i32(layer.index.x);
    let n = oct_decode(textureLoad(normal_tex, texel(id.xy), l, 0).xy);
    let inv_gap = 1.0 / max(0.02 * d, 1e-6);
    let ppu = pixels_per_unit(d);
    // Every cascade marched its full reach, so each sees the nearer ones'
    // occluders too: the most any of them saw.
    var occluded = 0.0;
    var bounced = vec3<f32>(0.0);
    for (var c = 0u; c < RC_CASCADES; c = c + 1u) {
        let fade = smoothstep(g.ao.x, g.ao.y, min(rc_radius(c) * ppu, rc_max_px()));
        if (fade <= 0.0) {
            continue;
        }
        let s = f32(rc_spacing(c));
        let grid = rc_grid(c);
        let base = rc_offset(c);
        // Probe space: probe (i, j) stands near pixel centre (i + 0.5) s.
        let fp = (vec2<f32>(id.xy) + 0.5) / s - 0.5;
        let i0 = vec2<i32>(floor(fp));
        let fr = fp - floor(fp);
        var sum = 0.0;
        var light_sum = vec3<f32>(0.0);
        var light_weight = 0.0;
        var weight = 0.0;
        for (var k = 0u; k < 4u; k = k + 1u) {
            let o = vec2<i32>(i32(k & 1u), i32(k >> 1u));
            let pi = clamp(i0 + o, vec2<i32>(0), vec2<i32>(grid) - 1);
            let v = across[base + u32(pi.y) * grid.x + u32(pi.x)];
            if (v < 0.0) {
                continue;
            }
            let px = rc_pixel(c, vec2<u32>(pi));
            let m = textureLoad(normal_tex, texel(px), l, 0);
            let bx = select(1.0 - fr.x, fr.x, o.x == 1);
            let by = select(1.0 - fr.y, fr.y, o.y == 1);
            let agree = pow8(max(dot(n, oct_decode(m.xy)), 0.0));
            let gap = abs(m.w - d) * inv_gap;
            let wgt = bx * by * (agree / (1.0 + gap * gap) + 1e-6);
            sum = sum + v * wgt;
            if (gi && gap < 1.0) {
                // Only from probes on this surface (depth within 2%, and
                // facing as it does, without the occlusion's fallback for
                // when none does): another surface's, the floor's behind a
                // box's top or at its foot, has the light that came off this
                // one.
                let lw = bx * by * agree / (1.0 + gap * gap);
                light_sum = light_sum + bounce[plane + base + u32(pi.y) * grid.x + u32(pi.x)].xyz * lw;
                light_weight = light_weight + lw;
            }
            weight = weight + wgt;
        }
        if (weight > 0.0) {
            let o = fade * sum / weight;
            if (o >= occluded) {
                occluded = o;
                bounced = vec3<f32>(0.0);
                if (light_weight > 0.0) {
                    bounced = fade * light_sum / light_weight;
                }
            }
        }
    }
    occlusion[at] = clamp(1.0 - occluded, 0.0, 1.0);
    if (gi) {
        bounce[at] = vec4<f32>(bounced, 0.0);
    }
}

fn srgb_to_linear(v: f32) -> f32 {
    if (v <= 0.04045) {
        return v / 12.92;
    }
    return pow((v + 0.055) / 1.055, 2.4);
}

// lights::Lamp::toward (gpu.wgsl's toward).
struct Toward {
    l: vec3<f32>,
    e: vec3<f32>,
};

fn toward(i: u32, p: vec3<f32>) -> Toward {
    let lamp = g.lamps[i];
    var t: Toward;
    if (lamp.at.w == 0.0) {
        t.l = lamp.at.xyz;
        t.e = lamp.color.xyz;
        return t;
    }
    let d = lamp.at.xyz - p;
    let dd = dot(d, d);
    t.l = vec3<f32>(0.0, 0.0, 1.0);
    if (dd > 0.0) {
        t.l = d * (1.0 / sqrt(dd));
    }
    var f = 1.0 / max(dd, lamp.color.w);
    if (lamp.at.w == 2.0) {
        f = f * max(-dot(lamp.axis.xyz, t.l), 0.0);
    }
    t.e = lamp.color.xyz * f;
    return t;
}

fn view_clip(v: ShadowView, p: vec3<f32>) -> vec4<f32> {
    return p.x * v.clip0 + p.y * v.clip1 + p.z * v.clip2 + v.clip3;
}

// shadow::View::linear: depth in [0, 1] as distance along the view's axis.
fn view_linear(v: ShadowView, d: f32) -> f32 {
    let n = v.params.x;
    let f = v.params.y;
    if (v.params.w != 0.0) {
        return 2.0 * f * n / ((f + n) - (2.0 * d - 1.0) * (f - n));
    }
    return n + d * (f - n);
}

// shadow::Lookup::sample's state for one looked-up point: where it is in
// the map, the viewport, its plane (shadow::Plane) and the bias.
struct Look {
    view: u32,
    tx: f32,
    ty: f32,
    lo: vec2<f32>,
    hi: vec2<f32>,
    layer: i32,
    r: f32,
    g: f32,
    h: f32,
    nd: f32,
    nd_x: f32,
    nd_y: f32,
    bias: f32,
};

// shadow::Plane::at
fn plane_at(k: Look, du: f32, dv: f32) -> f32 {
    if (sh.views[k.view].params.w == 0.0) {
        return k.r + du * k.g - dv * k.h;
    }
    if (abs(k.nd) < 1e-6) {
        return k.r;
    }
    let ratio = (k.nd + du * k.nd_x + dv * k.nd_y) / k.nd;
    if (ratio > 0.1) {
        return k.r / ratio;
    }
    return k.r;
}

// shadow::Lookup::sample's tap: the stored distance of the texel at offset
// (du, dv) (an empty texel infinitely far) and the surface's plane there
// less the bias.
fn shadow_tap(k: Look, du: f32, dv: f32) -> vec2<f32> {
    let x = clamp(floor(k.tx + du), k.lo.x, k.hi.x);
    let y = clamp(floor(k.ty + dv), k.lo.y, k.hi.y);
    let stored = textureLoad(shadow_maps, vec2<i32>(i32(x), i32(y)), k.layer, 0);
    var s = 3.0e38;
    if (stored < 1.0) {
        s = view_linear(sh.views[k.view], stored);
    }
    return vec2<f32>(s, plane_at(k, x + 0.5 - k.tx, y + 0.5 - k.ty) - k.bias);
}

fn turned(o: vec2<f32>, radius: f32, rot: vec2<f32>) -> vec2<f32> {
    return vec2<f32>((rot.x * o.x - rot.y * o.y) * radius, (rot.y * o.x + rot.x * o.y) * radius);
}

// shadow::Lookup::sample: view `vi`'s filtered visibility at `p`; `pcss` the
// light's softness when the filter is sized from it, else negative.
fn shadow_sample(vi: u32, p: vec3<f32>, n: vec3<f32>, slope: f32, bias_texels: f32, pcss: f32, local: bool, rot: vec2<f32>) -> f32 {
    let v = sh.views[vi];
    let at = view_clip(v, p);
    if (at.w <= 0.0) {
        return 1.0;
    }
    var texel = v.params.z;
    if (v.params.w != 0.0) {
        texel = v.params.z * at.w;
    }
    let q = p + n * (sh.k0.x * texel * slope);
    let c = view_clip(v, q);
    if (c.w <= 0.0) {
        return 1.0;
    }
    let iw = 1.0 / c.w;
    let u = c.x * iw * 0.5 + 0.5;
    let w = 0.5 - c.y * iw * 0.5;
    if (u < 0.0 || u > 1.0 || w < 0.0 || w > 1.0) {
        return 1.0;
    }
    let side = v.rect.z;
    var k: Look;
    k.view = vi;
    k.tx = v.rect.x + u * side;
    k.ty = v.rect.y + w * side;
    k.lo = vec2<f32>(v.rect.x, v.rect.y);
    k.hi = vec2<f32>(v.rect.x + side - 1.0, v.rect.y + side - 1.0);
    k.layer = i32(v.rect.w);
    k.r = view_linear(v, c.z * iw * 0.5 + 0.5);
    let nr = dot(n, v.right.xyz);
    let nu = dot(n, v.up.xyz);
    let nb = dot(n, v.back.xyz);
    k.g = 0.0;
    k.h = 0.0;
    k.nd = 0.0;
    k.nd_x = 0.0;
    k.nd_y = 0.0;
    if (v.params.w != 0.0) {
        let half = v.params.z * side * 0.5;
        k.nd = nr * (c.x / c.w * half) + nu * (c.y / c.w * half) - nb;
        k.nd_x = nr * v.params.z;
        k.nd_y = -nu * v.params.z;
    } else {
        let steep = 1.0 / sh.k0.y;
        let nbc = max(nb, sh.k0.y);
        k.g = clamp(nr / nbc, -steep, steep) * texel;
        k.h = clamp(nu / nbc, -steep, steep) * texel;
    }
    let tangent = sqrt(max(slope * slope - 1.0, 0.0));
    k.bias = (bias_texels + min(tangent, 1.0)) * texel;

    var radius = sh.k0.z;
    if (pcss >= 0.0) {
        var sum = 0.0;
        var count = 0.0;
        let s0 = shadow_tap(k, 0.0, 0.0);
        if (s0.x < s0.y) {
            sum = sum + s0.x;
            count = count + 1.0;
        }
        for (var i = 0u; i < 8u; i = i + 1u) {
            let pair = sh.search[i / 2u];
            var o = pair.xy;
            if (i % 2u == 1u) {
                o = pair.zw;
            }
            let d = turned(o, sh.k1.y, rot);
            let t = shadow_tap(k, d.x, d.y);
            if (t.x < t.y) {
                sum = sum + t.x;
                count = count + 1.0;
            }
        }
        if (count < 0.5) {
            radius = sh.k1.x;
        } else {
            let blocker = sum / count;
            var width = (k.r - blocker) * pcss;
            if (local) {
                width = width / max(blocker, 1e-6);
            }
            radius = clamp(width / (2.0 * texel), sh.k1.x, sh.k1.y);
        }
    }
    let t0 = shadow_tap(k, 0.0, 0.0);
    var lit = 0.0;
    if (t0.x >= t0.y) {
        lit = 1.0;
    }
    for (var i = 0u; i < 24u; i = i + 1u) {
        let pair = sh.poisson[i / 2u];
        var o = pair.xy;
        if (i % 2u == 1u) {
            o = pair.zw;
        }
        let d = turned(o, radius, rot);
        let t = shadow_tap(k, d.x, d.y);
        if (t.x >= t.y) {
            lit = lit + 1.0;
        }
    }
    return lit * (1.0 / 25.0);
}

// shadow::Lookup::visibility: how much of lamp `i`'s light reaches `p` of
// normal `n`, `l` the unit direction to the lamp.
fn visibility(i: u32, p: vec3<f32>, n: vec3<f32>, l: vec3<f32>, rot: vec2<f32>) -> f32 {
    let info = sh.lamps[i].info;
    let kind = u32(info.x);
    let first = u32(info.y);
    let slope = 1.0 / clamp(dot(n, l), sh.k0.y, 1.0);
    if (kind == 1u) {
        let depth = -p.z;
        let b = sh.lamps[i].bounds;
        let cascades = u32(sh.head.z);
        if (depth > b[cascades]) {
            return 1.0;
        }
        var c = 0u;
        while (c + 1u < cascades && depth > b[c + 1u]) {
            c = c + 1u;
        }
        var pcss = -1.0;
        if (c == 0u) {
            pcss = info.z;
        }
        var vis = shadow_sample(first + c, p, n, slope, sh.bias[c], pcss, false, rot);
        if (c + 1u < cascades) {
            let start = b[c + 1u] - sh.k0.w * (b[c + 1u] - b[c]);
            if (depth > start) {
                let t = smoothstep(start, b[c + 1u], depth);
                if (t >= 0.001) {
                    let next = shadow_sample(first + c + 1u, p, n, slope, sh.bias[c + 1u], -1.0, false, rot);
                    vis = vis + (next - vis) * t;
                }
            }
        }
        return vis;
    }
    if (kind == 2u) {
        return shadow_sample(first, p, n, slope, sh.bias[0], info.z, true, rot);
    }
    if (kind == 3u) {
        var best = 0u;
        var most = -3.0e38;
        for (var f = 0u; f < 6u; f = f + 1u) {
            let c = view_clip(sh.views[first + f], p);
            if (c.w > most) {
                most = c.w;
                best = f;
            }
        }
        return shadow_sample(first + best, p, n, slope, sh.bias[0], info.z, true, rot);
    }
    return 1.0;
}

// shadow::turn and shadow::rotation: the filter's turn at pixel `xy` of
// this layer, as (cos, sin).
fn shadow_rotation(xy: vec2<u32>) -> vec2<f32> {
    let side = u32(sh.head.w);
    let at = (xy.y % side) * side + xy.x % side;
    let quad = sh.noise[at / 4u];
    let t0 = quad[at % 4u] + f32(layer.index.x) / f32(max(g.size.z, 1u));
    let t = t0 - floor(t0);
    let a = 6.2831855 * t;
    return vec2<f32>(cos(a), sin(a));
}

// composite::light_seen: the surface at camera-space point `p` with the
// highlight `hl_in` (strength, exponent), each lamp's light scaled by how
// much of it reaches the surface when the frame has shadows, the filter
// turned by `rot`.
fn light(shading: u32, surface: vec3<f32>, hl_in: vec2<f32>, n: vec3<f32>, v: vec3<f32>, p: vec3<f32>, rot: vec2<f32>) -> vec3<f32> {
    if (shading == 2u) {
        return surface;
    }
    if (shading == 3u) {
        return vec3<f32>(1.0);
    }
    var base = surface;
    var hl = hl_in;
    if (shading == 1u) {
        base = g.clay.xyz;
        hl = g.spec.xy;
    }
    var k = g.ground.xyz + (g.sky.xyz - g.ground.xyz) * (0.5 + 0.5 * n.y);
    let count = u32(g.sky.w);
    var spec = vec3<f32>(0.0);
    let shadows = sh.head.y != 0.0;
    for (var i = 0u; i < count; i = i + 1u) {
        let t = toward(i, p);
        let cos = max(dot(n, t.l), 0.0);
        if (cos <= 0.0) {
            continue;
        }
        var e = t.e;
        if (shadows) {
            e = e * visibility(i, p, n, t.l, rot);
        }
        k = k + e * cos;
        let nh = max(dot(n, safe_normalize(t.l + v)), 0.0);
        if (nh > 0.0 && hl.x > 0.0) {
            spec = spec + e * (hl.x * pow(nh, hl.y));
        }
    }
    return base * k + spec;
}

// The light each pixel sends on (radiance cascades' bounce): its diffuse
// colour lit by the ambient and the lamps, shadowed, no highlight. Into
// `color`, free until the first sample's `accumulate`.
@compute @workgroup_size(8, 8)
fn radiance(@builtin(global_invocation_id) id: vec3<u32>) {
    if (!inside(id)) {
        return;
    }
    let at = id.y * g.size.x + id.x;
    let l = i32(layer.index.x);
    let a = textureLoad(albedo_tex, texel(id.xy), l, 0);
    if (a.w >= 1.0) {
        color[at] = vec4<f32>(0.0);
        return;
    }
    let nd = textureLoad(normal_tex, texel(id.xy), l, 0);
    let p = unproject(f32(id.x) + 0.5 + layer.offset.x, f32(id.y) + 0.5 + layer.offset.y, nd.w);
    var rot = vec2<f32>(1.0, 0.0);
    if (sh.head.y != 0.0) {
        rot = shadow_rotation(id.xy);
    }
    var base = a.xyz;
    if (g.mode.z == 1u) {
        base = g.clay.xyz;
    }
    color[at] = vec4<f32>(light(g.mode.z, base, vec2<f32>(0.0), oct_decode(nd.xy), safe_normalize(-p), p, rot), 0.0);
}

// composite::resolve: this layer's sample of each pixel, lit and occluded
// (or the backdrop), added to the pixel's sum; the nearest depth kept. The
// sum's w counts the samples that hit a surface (the coverage, for a
// transparent background); a transparent background adds 0 for the others.
@compute @workgroup_size(8, 8)
fn accumulate(@builtin(global_invocation_id) id: vec3<u32>) {
    if (!inside(id)) {
        return;
    }
    let w = g.size.x;
    let h = g.size.y;
    let at = id.y * w + id.x;
    let l = i32(layer.index.x);
    let a = textureLoad(albedo_tex, texel(id.xy), l, 0);
    let z = a.w;
    var c: vec3<f32>;
    var covered = 0.0;
    if (z < 1.0) {
        covered = 1.0;
        let nd = textureLoad(normal_tex, texel(id.xy), l, 0);
        let sx = f32(id.x) + 0.5 + layer.offset.x;
        let sy = f32(id.y) + 0.5 + layer.offset.y;
        let p = unproject(sx, sy, nd.w);
        let v = safe_normalize(-p);
        var ao = 1.0;
        if (g.mode.y == 1u) {
            ao = occlusion[at];
        }
        var rot = vec2<f32>(1.0, 0.0);
        if (sh.head.y != 0.0) {
            rot = shadow_rotation(id.xy);
        }
        c = light(g.mode.z, a.xyz, unpack_highlight(nd.z), oct_decode(nd.xy), v, p, rot) * ao;
        if (g.tier2.z != 0.0 && g.mode.z < 2u) {
            var base = a.xyz;
            if (g.mode.z == 1u) {
                base = g.clay.xyz;
            }
            c = c + base * bounce[at].xyz;
        }
    } else {
        var t = 0.0;
        if (h > 1u) {
            t = f32(id.y) / f32(h - 1u);
        }
        var b = 0.0;
        if (g.backdrop.z == 0.0) {
            b = srgb_to_linear(g.backdrop.x + (g.backdrop.y - g.backdrop.x) * t);
        }
        c = vec3<f32>(b, b, b);
    }
    // composite::resolve's see-through blend: what is behind shows by the
    // revealage, the surfaces' weighted mean colour by the rest; where
    // nothing opaque is, the rest is coverage too.
    if (g.backdrop.w != 0.0) {
        let s = textureLoad(accum_tex, texel(id.xy), l, 0);
        if (s.w > 0.0) {
            let r = textureLoad(reveal_tex, texel(id.xy), l, 0).x;
            let over = 1.0 / s.w;
            let k = 1.0 - r;
            c = vec3<f32>(c.x * r + s.x * over * k, c.y * r + s.y * over * k, c.z * r + s.z * over * k);
            if (z >= 1.0) {
                covered = k;
            }
        }
    }
    if (layer.index.x == 0u) {
        color[at] = vec4<f32>(c, covered);
        depth[at] = min(1.0, z);
    } else {
        color[at] = color[at] + vec4<f32>(c, covered);
        depth[at] = min(depth[at], z);
    }
}

// Each pixel the average of its samples; alpha the coverage for a
// transparent background, else 1.
@compute @workgroup_size(8, 8)
fn finish(@builtin(global_invocation_id) id: vec3<u32>) {
    if (!inside(id)) {
        return;
    }
    let at = id.y * g.size.x + id.x;
    let s = color[at];
    var a = 1.0;
    if (g.backdrop.z != 0.0) {
        a = s.w * g.clay.w;
    }
    color[at] = vec4<f32>(s.x * g.clay.w, s.y * g.clay.w, s.z * g.clay.w, a);
}
