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
    // cascades bounce light (lit and clay shading), its w 1 = the occlusion
    // is theirs (on, Frame::ao_cascades)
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
    // The sky and ground material surfaces reflect (lights::Lighting::sky_shine)
    sky_shine: vec4<f32>,
    ground_shine: vec4<f32>,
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
// faces, 3 a line's centre), camera space; rgb its light (a point's at unit
// distance), w the least squared distance; xyz the unit direction a facing
// lamp emits towards, a line's axis; its diffuse, specular and a line's half
// length.
struct Lamp {
    at: vec4<f32>,
    color: vec4<f32>,
    // a line's axis, a rect's half height
    axis: vec4<f32>,
    // diffuse, specular, a line's half length (a rect's half width, a disk's
    // or sphere's radius), the cone's inner cosine
    extra: vec4<f32>,
    // the unit direction it faces (its -Z), the focus
    aim: vec4<f32>,
    // the focus tint, the cone's outer cosine (lights.rs Shaping)
    tint: vec4<f32>,
    // its X (an IES profile's horizontal 0 is its -X), the profile's angle
    // scale; 0: no profile
    side: vec4<f32>,
};

struct Layer {
    // this layer's sample offset from the pixel centre (x, y down), the
    // first layer's (zw: the radiance cascades are gathered from it)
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
// The lamps' IES tables (gpu.rs Lights::ies).
@group(0) @binding(13) var<storage, read> ies: array<f32>;
// The textured domes (gpu.rs Lights::domes).
@group(0) @binding(14) var<storage, read> domes: array<vec4<f32>>;
// The directional albedo table (energy::table): A, B.
@group(0) @binding(15) var<storage, read> energy: array<vec2<f32>>;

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
    // where it is drawn from, camera space (a perspective view's light point)
    eye: vec4<f32>,
};

struct LampShadow {
    // kind (0 none, 1 cascades, 2 one view, 3 a cube), first view, softness,
    // points cast from (each one view or cube)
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

// composite::Unproject::towards_eye: from camera-space point `p` towards
// the camera, to its origin or, orthographic (w11 0), along its +Z.
fn towards_eye(p: vec3<f32>) -> vec3<f32> {
    if (g.proj_w.x == 0.0) {
        return vec3<f32>(0.0, 0.0, 1.0);
    }
    return safe_normalize(-p);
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

// The bounce's blur: the merge's weights (taps on this surface only,
// within 2% of the distance off its plane and facing as it does), tapering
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
    let here = unproject(f32(id.x) + 0.5 + layer.offset.x, f32(id.y) + 0.5 + layer.offset.y, n.w);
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
        let there = unproject(f32(xy.x) + 0.5 + layer.offset.x, f32(xy.y) + 0.5 + layer.offset.y, m.w);
        let gap = abs(dot(there - here, nn)) * inv_gap;
        // This surface only, as in the merge: depth alone took the floor's
        // light, the box's own, into the box's top it faces as.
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
// place of `occlude` under Frame::ao_cascades, gathered from the first
// sample only (gpu.rs post_pass); GPU only, the CPU path has none. Each
// cascade reaches RC_RADII: a probe every 2, 4, 8
// pixels looking in 4, 16, 64 directions over the hemisphere about its
// normal, its occlusion the mean over them of 1 - t / radius at the first
// hit t. A ray steps out from the probe, farther apart the farther out.
// Where a step first lands behind the depth, the gap since the last step
// not behind is halved RC_REFINE times towards where it went behind
// (`rc_refine_in`), and that is the hit if it occludes: through the
// surface, or behind an outline from in front of what lies past it (a
// solid's hidden side), but from over nothing only through the surface
// (`rc_pierces`); further steps behind are no new hit. Where a step from
// in front lands on nothing drawn or off the screen, the gap is halved
// towards what it crossed (`rc_refine`). The
// probes sit in `across` (free until the blur), cascade
// after cascade; `occlude_cascades` merges each cascade's four nearest
// probes into the pixel, weighted by how well their depth and normal agree.
// Every other sample takes the first sample's occlusion and bounce from
// the pixel and its neighbours whose first sample lay on its own surface
// (`cascades_on`, in `accumulate`): taken from the pixel's alone, a sample
// across an outline took the other surface's and the outline came out
// stepped (8 samples, a Cornell box at 1K: 0.028 off the samples gathered
// each on their own along its outlines, 0.0056 now, 0.0024 off them).
//
// They bounce light too (lit and clay shading, g.tier2.z): `radiance` first
// writes the light each pixel sends on into `color`; a probe's ray that hits
// adds the light of the pixel it hit, and the probe keeps the mean over its
// directions in `bounce` (cosine-weighted, so the mean is the light the
// surface takes, in the units `accumulate` multiplies by its colour). The
// merge takes the bounce of the cascade whose occlusion it keeps (the
// light from what took the sky away), `blur_bounce_*` smooth it, and
// `accumulate` adds it times the surface's colour: one bounce of the
// ambient and the lamps, shadowed. The occlusion is the sky's: it scales
// the ambient, the domes and the lamps that cast no shadow, while a lamp
// casting one takes its shadow alone (lamp_occlusion).
//
// More bounces (TP #128, Frame::bounces, Karma's diffuse limit): after the
// first gather, `radiance_bounced` writes each pixel's light again with the
// bounce it took added (times its diffuse colour), then `probes`,
// `occlude_cascades_light` (the light alone; the occlusion stays the first
// merge's) and `blur_bounce_*` gather it once more, once per extra bounce.
// Within the frame, from the first sample, so a farm frame is the viewer's:
// nothing carries over from the frame before. Each gather is a weighted
// mean of what the rays hit, so each bounce adds at most the albedo times
// what the last one did, and never takes light away.
//
// Measured against Karma 22's one diffuse bounce (diffuse limit 1, its
// glossy reflections taken out with reflect limit 0) on a Cornell box
// framed whole at 1K, the bounce alone (Karma's diffuse limit 1 less 0,
// TumbleView's 1 bounce less its picture with the occlusion off): the
// whole frame 1.00 of Karma's, the ceiling 1.03; the tall box lowered into
// view (its top no longer hidden) 1.10 and 1.09; the room without the
// boxes 0.99 and 1.01. Two plates facing each other take the closed form
// within 7%.
// The ceiling had been 0.86 of Karma's (and Karma's own reflections of the
// floor, 15% of its ceiling, had made it look 0.64): every step behind
// the depth counted as a hit, so a ray that went behind a box's outline
// took the colour of the face in front, the box's dim front for its bright
// hidden top, its bright top for its dark hidden back (the back wall above
// a box twice Karma's), and a ray past a plate's edge took the plate's
// light (1.3 to 1.8 times the closed form). A hidden side is now lit where
// the ray went behind the outline (`sent_hidden`, unshadowed), facing the
// ray across the face it saw; and the lift off the probe's surface, 2% of
// the reach (0.12 of a 6 unit room), is a pixel and a half at most.
// Before that the bounce had been a third of Karma's on the ceiling: a step
// past a surface by the screen's edge or the box's outline landing off the
// screen or on nothing drawn counted as open sky, the reach was held to
// 0.7 of the screen, and the occlusion took half the light off the
// lamp-lit walls on top of their shadows. What lies off screen, or past
// the reach, still adds none.

const RC_CASCADES: u32 = 3u;
// Each cascade's reach (scene units) and the most of the screen's height
// it may span: the last reaches across a room, which the bounce needs and
// which brings the occlusion closer to a dome's (Karma, no bounce: 0.83
// correlation over 16 px blocks, 0.69 at 2.4 units and 40%). At 0.7 of the
// screen a Cornell box's ceiling, framed whole, could not reach the floor
// it takes its light from (a fifth darker); past 1.5 nothing changed.
const RC_RADII = array<f32, 3>(0.15, 0.6, 6.0);
const RC_MAX_SCREEN: f32 = 1.5;
// How often a ray's last step is halved towards what it crossed.
const RC_REFINE: u32 = 5u;
// How far behind a surface's plane, as a share of its distance, a ray
// that came over nothing drawn may land and still have gone through it.
const RC_PIERCE: f32 = 0.005;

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

// Where a probe's ray landed: off the screen (0), on the probe's own pixel
// (1), on a pixel with nothing drawn (2), in front of the pixel's depth (3)
// or behind it (4); the pixel, its distance and how far behind.
struct Land {
    state: u32,
    at: vec2<u32>,
    d: f32,
    behind: f32,
};

fn rc_land(q_in: vec3<f32>, px: vec2<u32>) -> Land {
    var l = Land(0u, vec2<u32>(0u), 0.0, 0.0);
    // The pixel whose sample (at its centre + the layer's offset) is nearest.
    let q = project(q_in) - vec3<f32>(layer.offset.x, layer.offset.y, 0.0);
    if (q.x < 0.0 || q.y < 0.0 || q.x >= f32(g.size.x) || q.y >= f32(g.size.y)) {
        return l;
    }
    l.at = vec2<u32>(u32(q.x), u32(q.y));
    // The probe's own pixel holds its own surface, which never occludes
    // it. Unprojected again below it came out a rounding error off p0, in a
    // direction of its own, which passed the tangent-plane test about half
    // the time: rows of false occlusion down to 0.6 on a floor the finer
    // cascades span a pixel or two of.
    if (l.at.x == px.x && l.at.y == px.y) {
        l.state = 1u;
        return l;
    }
    l.d = distance[l.at.y * g.size.x + l.at.x];
    if (l.d < 0.0) {
        l.state = 2u;
        return l;
    }
    l.behind = q.z - l.d;
    l.state = select(3u, 4u, l.behind > 0.0);
    return l;
}

// A ray went from in front of the depth at `lo` to behind it, onto nothing
// or off the screen at `hi`: the gap halved RC_REFINE times towards where.
fn rc_refine(p: vec3<f32>, dir: vec3<f32>, lo_in: f32, hi_in: f32, px: vec2<u32>) -> f32 {
    var lo = lo_in;
    var hi = hi_in;
    for (var b = 0u; b < RC_REFINE; b = b + 1u) {
        let mid = 0.5 * (lo + hi);
        let s = rc_land(p + dir * mid, px).state;
        if (s == 1u || s == 3u) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    return hi;
}

// A ray went from in front of the depth or over nothing drawn at `lo` to
// behind it at `hi`: the gap halved RC_REFINE times towards where it went
// behind (x the last step not behind, y the first behind).
fn rc_refine_in(p: vec3<f32>, dir: vec3<f32>, lo_in: f32, hi_in: f32, px: vec2<u32>) -> vec2<f32> {
    var lo = lo_in;
    var hi = hi_in;
    for (var b = 0u; b < RC_REFINE; b = b + 1u) {
        let mid = 0.5 * (lo + hi);
        if (rc_land(p + dir * mid, px).state == 4u) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    return vec2<f32>(lo, hi);
}

// Whether a ray that went behind the surface at `l` (at `q`, `gap` along
// the ray since it was not) went through it: `q` lies within that gap of
// the surface's plane (and a hair, for the depth's quantising). Behind an
// outline it lies as far behind as the surface's edge is from what is
// behind it.
fn rc_pierces(l: Land, q: vec3<f32>, dir: vec3<f32>, gap: f32) -> bool {
    let s = unproject(f32(l.at.x) + 0.5 + layer.offset.x, f32(l.at.y) + 0.5 + layer.offset.y, l.d);
    let m = oct_decode(textureLoad(normal_tex, texel(l.at), i32(layer.index.x), 0).xy);
    let below = dot(s - q, m);
    return below <= abs(dot(dir, m)) * gap + RC_PIERCE * l.d;
}

// Whether the surface a ray landed behind occludes the probe at `p0`
// facing `n`: within `thickness` of it, and only from above the probe's
// tangent plane (AO_BIAS, as `occlude`'s taps): a convex surface's own
// never is, however steeply the pixel's one depth stands for the place
// the step landed on.
fn rc_occludes(l: Land, p0: vec3<f32>, n: vec3<f32>, thickness: f32) -> bool {
    if (l.state != 4u || l.behind >= thickness) {
        return false;
    }
    let s = unproject(f32(l.at.x) + 0.5 + layer.offset.x, f32(l.at.y) + 0.5 + layer.offset.y, l.d);
    let v = s - p0;
    return dot(v, n) > g.ao.w * sqrt(dot(v, v));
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
    // Lifted off the surface by a pixel and a half (at most 2% of the
    // reach): 2% of the last cascade's reach is 0.12 of a 6 unit room,
    // which brought a ceiling that much nearer what it faces.
    let lift = min(radius * 0.02, 1.5 / ppu);
    let p = p0 + n * lift;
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
        // The last step and where it landed: in front of the depth (or on
        // the probe itself), over nothing drawn, or behind the depth.
        var last = 0.0;
        var was = 1u;
        for (var i = 0u; i < steps; i = i + 1u) {
            let f = (f32(i) + jitter) / f32(steps);
            let t = radius * f * f + lift;
            let l = rc_land(p + wdir * t, px);
            if (l.state == 1u || l.state == 3u) {
                last = t;
                was = l.state;
                continue;
            }
            var hit_t = -1.0;
            var hit = l;
            var hidden = false;
            if (l.state == 4u) {
                // Behind the depth: a hit only on the way in. Staying behind
                // is no new hit: every step behind counted, so a ray past a
                // plate's edge, under it, took its light (two plates, the
                // far end of one took 1.8 times what the closed form gives).
                if (was != 4u) {
                    // Where it went behind, through what was in front or
                    // over nothing.
                    let lohi = rc_refine_in(p, wdir, last, t, px);
                    let lr = rc_land(p + wdir * lohi.y, px);
                    // From in front: through the surface, or behind an
                    // outline onto a solid's hidden side (the thickness
                    // keeps it). From over nothing only through the
                    // surface: within the last refined gap of its plane.
                    // Behind an outline against nothing, the ray passed
                    // beyond a surface's edge.
                    let through = rc_pierces(lr, p + wdir * lohi.y, wdir, lohi.y - lohi.x);
                    if (rc_occludes(lr, p0, n, thickness) && (was != 2u || through)) {
                        hit_t = lohi.y;
                        hit = lr;
                        hidden = !through;
                    }
                }
            } else if (was != 2u && was != 4u) {
                // Onto nothing or off the screen from in front: what it
                // crossed, if anything, lies between the two. The far steps
                // are a sixth of the reach apart and more, and the step past
                // a surface near the screen's edge or its outline landed off
                // it or on nothing drawn, which counted as open sky: a
                // Cornell box's ceiling took a third of the light the floor
                // and walls send it.
                let tr = rc_refine(p, wdir, last, t, px);
                let lr = rc_land(p + wdir * tr, px);
                if (rc_occludes(lr, p0, n, thickness)) {
                    hit_t = tr;
                    hit = lr;
                }
            }
            if (hit_t >= 0.0) {
                occluded = occluded + 1.0 - hit_t / radius;
                if (gi) {
                    if (hidden) {
                        gathered = gathered + sent_hidden(hit.at, p + wdir * hit_t, wdir);
                    } else {
                        gathered = gathered + color[hit.at.y * w + hit.at.x].xyz;
                    }
                }
                break;
            }
            if (l.state == 0u) {
                break; // off screen: open sky
            }
            last = t;
            was = l.state;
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
    merge_cascades(id, true);
}

// A later bounce's merge (gpu.rs post_pass, Frame::bounces): the probes'
// light alone into `bounce`, the occlusion left as the first merge and its
// blur made it. The probes march the same rays every bounce, so the cascade
// each pixel keeps, and with it the occlusion, is the first merge's.
@compute @workgroup_size(8, 8)
fn occlude_cascades_light(@builtin(global_invocation_id) id: vec3<u32>) {
    merge_cascades(id, false);
}

fn merge_cascades(id: vec3<u32>, occlusion_too: bool) {
    if (!inside(id)) {
        return;
    }
    let w = g.size.x;
    let at = id.y * w + id.x;
    let d = distance[at];
    let gi = g.tier2.z != 0.0;
    let plane = w * g.size.y;
    if (d < 0.0) {
        if (occlusion_too) {
            occlusion[at] = 1.0;
        }
        if (gi) {
            bounce[at] = vec4<f32>(0.0);
        }
        return;
    }
    let l = i32(layer.index.x);
    let n = oct_decode(textureLoad(normal_tex, texel(id.xy), l, 0).xy);
    let inv_gap = 1.0 / max(0.02 * d, 1e-6);
    let ppu = pixels_per_unit(d);
    var here = vec3<f32>(0.0);
    if (gi) {
        here = unproject(f32(id.x) + 0.5 + layer.offset.x, f32(id.y) + 0.5 + layer.offset.y, d);
    }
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
            // Light only from probes on this surface: within 2% of the
            // distance off its plane, and facing as it does, without the
            // occlusion's fallback for when none does. Another surface's has
            // the light that came off this one: the floor's at a box's foot,
            // which faces as the box's top does and, a coarse cascade's probe
            // a dozen pixels down, can stand as far off as it (by depth alone
            // the box took its own light back).
            var off = 2.0;
            if (gi) {
                let there = unproject(f32(px.x) + 0.5 + layer.offset.x, f32(px.y) + 0.5 + layer.offset.y, m.w);
                off = abs(dot(there - here, n)) * inv_gap;
            }
            if (off < 1.0) {
                let lw = bx * by * agree / (1.0 + off * off);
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
    if (occlusion_too) {
        occlusion[at] = clamp(1.0 - occluded, 0.0, 1.0);
    }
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
    // the cosine the surface takes it at (lights.rs Lamp::lit)
    c: f32,
};

// lights::lambert: the cosine a surface of unit normal `n` takes a sphere's
// light at, seen from unit `l`, sin^2 of its angular radius `s` (0: a
// point): Snyder's integral of the cosine over the part above the horizon,
// over pi s.
fn lambert(n: vec3<f32>, l: vec3<f32>, s_in: f32) -> f32 {
    let c = dot(n, l);
    if (s_in <= 0.0 || (c > 0.0 && c * c > s_in)) {
        return max(c, 0.0);
    }
    let s = min(s_in, 0.9999);
    let sin = sqrt(max(1.0 - c * c, 0.0));
    let x = sqrt(1.0 / s - 1.0);
    let y = -x * c / max(sin, 1e-6);
    if (y >= 1.0) {
        return 0.0;
    }
    if (y <= -1.0) {
        return max(c, 0.0);
    }
    let st = sin * sqrt(1.0 - y * y);
    return max(((c * acos(y) - x * st) * s + atan(st / x)) / (3.14159265358979 * s), 0.0);
}

// lights::edge: the edge from `q + a` to `q + b`'s angle times the unit
// normal of the plane through them, less its far limit q x (b - a) / |q|^2
// (nothing round a closed polygon), so a small far light keeps f32's digits.
fn edge(q: vec3<f32>, a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    let far = cross(q, b - a);
    let near = cross(a, b);
    let c = far + near;
    let len = length(c);
    let qq = dot(q, q);
    if (!(len > 0.0 && qq > 0.0)) {
        return vec3<f32>(0.0);
    }
    let lead = -(dot(q, a + b) + dot(a, b));
    let dd = qq - lead;
    let s = len / dd;
    let w = atan2(len, dd) / len;
    var past = w - 1.0 / qq;
    if (dd > 0.0 && s < 0.1) {
        let s2 = s * s;
        past = s2 * (-1.0 / 3.0 + s2 * (1.0 / 5.0 + s2 * (-1.0 / 7.0 + s2 / 9.0))) / dd + lead / (dd * qq);
    }
    return far * past + near * w;
}

// lights::Lamp::over_area's corners: corner `i` of `sides` of a rect lamp
// (half sizes extra.z, axis.w) or a disk lamp (radius extra.z), as its
// offset from the centre.
fn area_corner(lamp: Lamp, x: vec3<f32>, y: vec3<f32>, i: u32, sides: u32) -> vec3<f32> {
    var a = 0.0;
    var b = 0.0;
    if (sides == 4u) {
        a = lamp.extra.z;
        if (i == 1u || i == 2u) {
            a = -a;
        }
        b = lamp.axis.w;
        if (i >= 2u) {
            b = -b;
        }
    } else {
        let t = 2.0 * 3.14159265358979 * f32(i) / f32(sides);
        let r = lamp.extra.z * 1.0233267;
        a = r * cos(t);
        b = r * sin(t);
    }
    return x * a + y * b;
}

// lights::Lamp::over_area: a rect (w 2) or disk (w 4, a 12-gon of its area)
// lamp's vector irradiance at `p`, and the exact integral of the cosine
// over the part above the horizon of `n` over its whole light; none behind
// it.
fn over_area(lamp: Lamp, p: vec3<f32>, n: vec3<f32>) -> Toward {
    var t: Toward;
    let z = -lamp.aim.xyz;
    t.l = z;
    t.e = vec3<f32>(0.0);
    t.c = 0.0;
    if (dot(p - lamp.at.xyz, lamp.aim.xyz) <= 0.0) {
        return t;
    }
    let x = lamp.side.xyz;
    let y = cross(z, x);
    let q = lamp.at.xyz - p;
    var sides = 4u;
    var area = 4.0 * lamp.extra.z * lamp.axis.w;
    if (lamp.at.w == 4.0) {
        sides = 12u;
        area = 3.14159265358979 * lamp.extra.z * lamp.extra.z;
    }
    if (!(area > 0.0)) {
        return t;
    }
    var f = vec3<f32>(0.0);
    var g = vec3<f32>(0.0);
    var out = vec3<f32>(0.0);
    var back = vec3<f32>(0.0);
    var cuts = 0u;
    var prev = area_corner(lamp, x, y, sides - 1u, sides);
    for (var i = 0u; i < sides; i = i + 1u) {
        let u = area_corner(lamp, x, y, i, sides);
        let e = edge(q, prev, u);
        f = f + e;
        let ha = dot(n, q + prev);
        let hb = dot(n, q + u);
        // Where the edge crosses the horizon: prev + (u - prev) ha / (ha - hb).
        let cut = prev + (u - prev) * (ha / (ha - hb));
        if (ha >= 0.0 && hb >= 0.0) {
            g = g + e;
        } else if (ha >= 0.0) {
            g = g + edge(q, prev, cut);
            out = cut;
            cuts = cuts | 1u;
        } else if (hb >= 0.0) {
            g = g + edge(q, cut, u);
            back = cut;
            cuts = cuts | 2u;
        }
        prev = u;
    }
    if (cuts == 3u) {
        g = g + edge(q, out, back);
    }
    var sgn = 1.0;
    if (dot(f, z) < 0.0) {
        sgn = -1.0;
    }
    let len = 0.5 * length(f);
    if (len > 0.0 && len < 3.0e38) {
        t.l = f * (0.5 * sgn / len);
        t.e = lamp.color.xyz * (len / area);
        t.c = max(0.5 * sgn * dot(n, g) / len, 0.0);
    }
    return t;
}

// lights::Lamp::along_line: a line lamp's (w 3) vector irradiance at `p`.
fn along_line(lamp: Lamp, p: vec3<f32>) -> Toward {
    var t: Toward;
    t.l = vec3<f32>(0.0, 0.0, 1.0);
    t.e = vec3<f32>(0.0);
    t.c = 0.0;
    let a = lamp.axis.xyz;
    let q = lamp.at.xyz - p;
    let s = dot(q, a);
    let perp = q - a * s;
    let h = sqrt(max(dot(perp, perp), lamp.color.w));
    let half_len = lamp.extra.z;
    let x0 = (s - half_len) / h;
    let x1 = (s + half_len) / h;
    let dx = x1 - x0;
    let pp = (1.0 + x0 * x0) * (1.0 + x1 * x1);
    var angle = 1.0 / (1.0 + x0 * x0);
    if (dx > 1e-6) {
        angle = atan2(dx, 1.0 + x0 * x1) / dx;
    }
    let across = (1.0 - x0 * x1) / pp + angle;
    let w = 1.0 / (2.0 * h * h);
    let v = perp * (across * w / h) + a * ((x0 + x1) / pp * w);
    let len = length(v);
    if (len > 0.0 && len < 3.0e38) {
        t.l = v / len;
        t.e = lamp.color.xyz * len;
    }
    return t;
}

// lights.rs Shaping::at: what a lamp's cone and focus leave of its light
// where the direction from it is at `cos` from its -Z.
fn shaped(lamp: Lamp, cos: f32) -> vec3<f32> {
    let outer = lamp.tint.w;
    let x = clamp((cos - outer) / max(lamp.extra.w - outer, 1e-6), 0.0, 1.0);
    let c = x * x * (3.0 - 2.0 * x);
    if (lamp.aim.w <= 0.0) {
        return vec3<f32>(c);
    }
    var f = 0.0;
    if (cos > 0.0) {
        f = pow(cos, lamp.aim.w);
    }
    return c * (lamp.tint.xyz + (vec3<f32>(1.0) - lamp.tint.xyz) * f);
}

// ies.rs Ies::factor and sample: what lamp i's IES profile scales its light
// by towards unit direction `dir` (from its centre) at `cos` from its -Z;
// its table at i * IES_V * IES_H in `ies`, read bilinearly. (`from` is a
// reserved word.)
const IES_V: u32 = 128u;
const IES_H: u32 = 24u;
fn ies_factor(i: u32, lamp: Lamp, dir: vec3<f32>, cos: f32) -> f32 {
    let s = lamp.side.w;
    if (s == 0.0) {
        return 1.0;
    }
    var v = degrees(acos(clamp(cos, -1.0, 1.0)));
    if (s > 0.0) {
        v = v / s;
    } else {
        v = 180.0 - (180.0 - v) / -s;
    }
    let y = cross(-lamp.aim.xyz, lamp.side.xyz);
    let fx = dot(dir, lamp.side.xyz);
    let fy = dot(dir, y);
    var h = 0.0;
    if (fx != 0.0 || fy != 0.0) {
        h = degrees(atan2(-fy, -fx));
    }
    let fv = clamp(v, 0.0, 180.0) / 180.0 * f32(IES_V - 1u);
    let v0 = min(u32(floor(fv)), IES_V - 2u);
    let tv = fv - f32(v0);
    let fh = (h - 360.0 * floor(h / 360.0)) / 360.0 * f32(IES_H);
    let h0 = u32(floor(fh)) % IES_H;
    let h1 = (h0 + 1u) % IES_H;
    let th = fh - floor(fh);
    let base = i * IES_V * IES_H;
    let a0 = ies[base + h0 * IES_V + v0];
    let r0 = a0 + (ies[base + h0 * IES_V + v0 + 1u] - a0) * tv;
    let a1 = ies[base + h1 * IES_V + v0];
    let r1 = a1 + (ies[base + h1 * IES_V + v0 + 1u] - a1) * tv;
    return r0 + (r1 - r0) * th;
}

// dome.rs Dome::at and DomeLamp::at: what the textured domes add to the
// ambient for camera-space unit normal `n`, each dome's map (its
// irradiance over the latlong in its frame) read bilinearly, round in u.
const DOME_W: u32 = 64u;
const DOME_H: u32 = 32u;
const MAX_DOMES: u32 = 4u;
const PI: f32 = 3.14159265358979;
fn dome_at(i: u32, d: vec3<f32>) -> vec3<f32> {
    var u = 0.0;
    if (d.x != 0.0 || d.z != 0.0) {
        u = atan2(d.x, -d.z) / (2.0 * PI);
    }
    u = u - floor(u);
    let v = acos(clamp(d.y, -1.0, 1.0)) / PI;
    let fx = u * f32(DOME_W) - 0.5;
    let x0f = floor(fx);
    let tx = fx - x0f;
    let x0 = u32(i32(x0f) + i32(DOME_W)) % DOME_W;
    let x1 = (x0 + 1u) % DOME_W;
    let fy = clamp(v * f32(DOME_H) - 0.5, 0.0, f32(DOME_H - 1u));
    let y0 = min(u32(fy), DOME_H - 2u);
    let ty = fy - f32(y0);
    let base = 1u + 4u * MAX_DOMES + i * DOME_W * DOME_H;
    let a0 = domes[base + y0 * DOME_W + x0].xyz;
    let r0 = a0 + (domes[base + y0 * DOME_W + x1].xyz - a0) * tx;
    let a1 = domes[base + (y0 + 1u) * DOME_W + x0].xyz;
    let r1 = a1 + (domes[base + (y0 + 1u) * DOME_W + x1].xyz - a1) * tx;
    return r0 + (r1 - r0) * ty;
}

fn dome_light(n: vec3<f32>) -> vec3<f32> {
    var k = vec3<f32>(0.0);
    let count = u32(domes[0].x);
    for (var i = 0u; i < count; i = i + 1u) {
        let b = 1u + 4u * i;
        let d = vec3<f32>(dot(domes[b].xyz, n), dot(domes[b + 1u].xyz, n), dot(domes[b + 2u].xyz, n));
        k = k + domes[b + 3u].xyz * dome_at(i, d);
    }
    return k;
}

// composite::Highlight::unpack's material, else the rig (energy.rs).
struct Material {
    // 1: a material; 0: the rig (none of the rest).
    is: bool,
    f0: f32,
    roughness: f32,
    metallic: f32,
    compensate: bool,
};

fn unpack_material(packed: f32) -> Material {
    var mat: Material;
    mat.is = packed >= 8388608.0 && packed < 16777216.0;
    if (!mat.is) {
        return mat;
    }
    let word = u32(packed);
    let f = f32((word >> 8u) & 255u) / 255.0;
    mat.f0 = f * f;
    mat.roughness = f32(word & 255u) / 255.0;
    mat.metallic = f32((word >> 17u) & 63u) / 63.0;
    mat.compensate = ((word >> 16u) & 1u) == 1u;
    return mat;
}

const ENERGY_MU: u32 = 32u;
const ENERGY_R: u32 = 32u;
const MIN_ROUGHNESS: f32 = 0.3;

// energy::albedo: the table's A and B at n.v `mu` and roughness `r`.
fn energy_at(mu: f32, r: f32) -> vec2<f32> {
    let x = clamp(mu, 0.0, 1.0) * f32(ENERGY_MU - 1u);
    let y = clamp((r - MIN_ROUGHNESS) / (1.0 - MIN_ROUGHNESS), 0.0, 1.0) * f32(ENERGY_R - 1u);
    let i0 = min(u32(x), ENERGY_MU - 2u);
    let j0 = min(u32(y), ENERGY_R - 2u);
    let tx = x - f32(i0);
    let ty = y - f32(j0);
    let a = energy[j0 * ENERGY_MU + i0];
    let b = energy[j0 * ENERGY_MU + i0 + 1u];
    let c = energy[(j0 + 1u) * ENERGY_MU + i0];
    let d = energy[(j0 + 1u) * ENERGY_MU + i0 + 1u];
    let lo = a + (b - a) * tx;
    let hi = c + (d - c) * tx;
    return lo + (hi - lo) * ty;
}

fn smith_lambda(mu: f32, a2: f32) -> f32 {
    let c = max(mu, 1e-4);
    return 0.5 * (sqrt(1.0 + a2 * (1.0 / (c * c) - 1.0)) - 1.0);
}

// energy::ggx
fn ggx(nl: f32, nv: f32, nh_in: f32, r: f32) -> f32 {
    let a = r * r;
    let a2 = a * a;
    let nh = clamp(nh_in, 0.0, 1.0);
    let d = nh * nh * (a2 - 1.0) + 1.0;
    let masking = 1.0 / (1.0 + smith_lambda(nl, a2) + smith_lambda(nv, a2));
    return a2 / (d * d) * masking / (4.0 * max(nv, 1e-4));
}

// energy::f90
fn f90_of(f0: f32) -> f32 {
    return clamp(50.0 * f0, 0.0, 1.0);
}

// energy::schlick, per channel
fn schlick(f0: vec3<f32>, f90: f32, c: f32) -> vec3<f32> {
    let q = 1.0 - clamp(c, 0.0, 1.0);
    let q2 = q * q;
    return f0 + (vec3<f32>(f90) - f0) * (q2 * q2 * q);
}

// composite::Layers::of
struct Layers {
    diffuse: vec3<f32>,
    reflect: vec3<f32>,
    f0: vec3<f32>,
    f90: f32,
    roughness: f32,
};

fn layers_of(base: vec3<f32>, mat: Material, nv: f32) -> Layers {
    var out: Layers;
    let r = clamp(mat.roughness, MIN_ROUGHNESS, 1.0);
    let e = energy_at(nv, r);
    let f90_d = f90_of(mat.f0);
    let dielectric = mat.f0 * e.x + f90_d * e.y;
    var metal = mat.metallic;
    if (mat.compensate) {
        metal = metal / max(e.x + e.y, 1e-3);
    }
    let dm = 1.0 - mat.metallic;
    out.f0 = vec3<f32>(dm * mat.f0) + metal * base;
    out.f90 = dm * f90_d + metal * f90_of(max(max(base.x, base.y), base.z));
    out.diffuse = base * (dm * (1.0 - dielectric));
    out.reflect = out.f0 * e.x + vec3<f32>(out.f90 * e.y);
    out.roughness = r;
    return out;
}

// The colour a surface takes its diffuse light by, the bounce's too: the
// albedo for the rig, a material's diffuse layer (composite::Layers::of).
fn diffuse_colour(base: vec3<f32>, packed: f32, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let mat = unpack_material(packed);
    if (!mat.is) {
        return base;
    }
    return layers_of(base, mat, max(dot(n, v), 0.0)).diffuse;
}

// What the ambient and the domes send along camera-space direction `r`
// into a material surface's reflection (lights::DomeLamp::shine_at).
fn shine_along(r: vec3<f32>) -> vec3<f32> {
    var env = g.ground_shine.xyz + (g.sky_shine.xyz - g.ground_shine.xyz) * (0.5 + 0.5 * r.y);
    let count = u32(domes[0].x);
    for (var i = 0u; i < count; i = i + 1u) {
        let b = 1u + 4u * i;
        let d = vec3<f32>(dot(domes[b].xyz, r), dot(domes[b + 1u].xyz, r), dot(domes[b + 2u].xyz, r));
        let shine = vec3<f32>(domes[b].w, domes[b + 1u].w, domes[b + 2u].w);
        env = env + shine * dome_at(i, d);
    }
    return env;
}

fn toward(i: u32, p: vec3<f32>, n: vec3<f32>) -> Toward {
    let lamp = g.lamps[i];
    var t: Toward;
    if (lamp.at.w == 0.0) {
        t.l = lamp.at.xyz;
        t.e = lamp.color.xyz;
        t.c = max(dot(n, t.l), 0.0);
        return t;
    }
    let d = lamp.at.xyz - p;
    let dd = dot(d, d);
    var to = -lamp.aim.xyz;
    if (dd > 0.0) {
        to = d * (1.0 / sqrt(dd));
    }
    if (lamp.at.w == 3.0) {
        t = along_line(lamp, p);
        t.c = max(dot(n, t.l), 0.0);
    } else if (lamp.at.w == 2.0 || lamp.at.w == 4.0) {
        t = over_area(lamp, p, n);
    } else {
        t.l = to;
        let f = 1.0 / max(dd, lamp.color.w);
        t.e = lamp.color.xyz * f;
        t.c = lambert(n, to, min(lamp.extra.z * lamp.extra.z * f, 1.0));
    }
    let cos = -dot(lamp.aim.xyz, to);
    t.e = t.e * shaped(lamp, cos) * ies_factor(i, lamp, -to, cos);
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
// light's softness when the filter is sized from it, else negative; `ninth`
// a point of a light casting from shadow::RECT_POINTS or HERO_POINTS, filtered with the
// first shadow::NINTH_TAPS taps (two fixed loops: a loop to a variable
// count cost more than the taps it saved).
fn shadow_sample(vi: u32, p: vec3<f32>, n: vec3<f32>, slope: f32, bias_texels: f32, pcss: f32, local: bool, rot: vec2<f32>, ninth: bool) -> f32 {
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
    // shadow::Tuning: a local light's penumbra is the light's, not the
    // map's.
    var least = sh.k1.x;
    var widest = sh.k1.y;
    if (local) {
        least = sh.k1.w;
        widest = sh.k1.z;
    }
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
            let d = turned(o, widest, rot);
            let t = shadow_tap(k, d.x, d.y);
            if (t.x < t.y) {
                sum = sum + t.x;
                count = count + 1.0;
            }
        }
        if (count < 0.5) {
            // A local light's map with no blocker in reach: lit.
            if (local) {
                return 1.0;
            }
            radius = least;
        } else {
            let blocker = sum / count;
            var width = (k.r - blocker) * pcss;
            if (local) {
                width = width / max(blocker, 1e-6);
            }
            radius = clamp(width / (2.0 * texel), least, widest);
        }
    }
    let t0 = shadow_tap(k, 0.0, 0.0);
    var lit = 0.0;
    if (t0.x >= t0.y) {
        lit = 1.0;
    }
    if (ninth) {
        for (var i = 0u; i < 16u; i = i + 1u) {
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
        return lit * (1.0 / 17.0);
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
        var vis = shadow_sample(first + c, p, n, slope, sh.bias[c], pcss, false, rot, false);
        if (c + 1u < cascades) {
            let start = b[c + 1u] - sh.k0.w * (b[c + 1u] - b[c]);
            if (depth > start) {
                let t = smoothstep(start, b[c + 1u], depth);
                if (t >= 0.001) {
                    let next = shadow_sample(first + c + 1u, p, n, slope, sh.bias[c + 1u], -1.0, false, rot, false);
                    vis = vis + (next - vis) * t;
                }
            }
        }
        return vis;
    }
    if (kind == 2u || kind == 3u) {
        let points = u32(info.w);
        // shadow::RECT_FACES a rect's or disk's point, a cube's six.
        var stride = 5u;
        if (kind == 3u) {
            stride = 6u;
        }
        if (points <= 1u) {
            return shadow_sample(shadow_face(first, stride, p), p, n, slope, sh.bias[0], info.z, true, rot, false);
        }
        // shadow::Lookup::visibility: each point's visibility, weighted by
        // the light it gives.
        var sum = 0.0;
        var total = 0.0;
        // shadow::AREA_POINTS
        let ninth = points > 4u;
        for (var j = 0u; j < points; j = j + 1u) {
            let vi = shadow_face(first + j * stride, stride, p);
            let v = sh.views[vi];
            let d = v.eye.xyz - p;
            let dd = dot(d, d);
            if (dd <= 0.0) {
                continue;
            }
            let lj = d * (1.0 / sqrt(dd));
            var w = max(dot(n, lj), 0.0) / dd;
            if (kind == 2u) {
                // The rect's or disk's own cosine: its first face looks
                // along its facing.
                w = w * max(dot(sh.views[first + j * stride].back.xyz, lj), 0.0);
            }
            if (w <= 0.0) {
                continue;
            }
            let sj = 1.0 / clamp(dot(n, lj), sh.k0.y, 1.0);
            sum = sum + w * shadow_sample(vi, p, n, sj, sh.bias[0], info.z, true, rot, ninth);
            total = total + w;
        }
        if (total > 0.0) {
            return sum / total;
        }
        return 1.0;
    }
    return 1.0;
}

// shadow::Lookup::facing: the view of the `stride` from `first` (a cube's
// six faces, else one) the point is most in front of.
fn shadow_face(first: u32, stride: u32, p: vec3<f32>) -> u32 {
    if (stride == 1u) {
        return first;
    }
    var best = 0u;
    var most = -3.0e38;
    for (var f = 0u; f < stride; f = f + 1u) {
        let c = view_clip(sh.views[first + f], p);
        if (c.w > most) {
            most = c.w;
            best = f;
        }
    }
    return first + best;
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

// The occlusion lamp `i`'s light takes, of `occ`: x (the ambient's) for a
// lamp that casts no shadow, y for one whose shadow this frame draws.
fn lamp_occlusion(i: u32, occ: vec2<f32>) -> f32 {
    return select(occ.x, occ.y, sh.head.y != 0.0 && sh.lamps[i].info.x != 0.0);
}

// composite::light_seen: the surface at camera-space point `p` with the
// packed highlight `packed` (composite::Highlight::pack): a material's
// (light_material), else the rig's (light_rig), scaled by `occ` (1, 1:
// as lit).
fn light(shading: u32, surface: vec3<f32>, packed: f32, n: vec3<f32>, v: vec3<f32>, p: vec3<f32>, rot: vec2<f32>, occ: vec2<f32>) -> vec3<f32> {
    let m = unpack_material(packed);
    if (shading == 0u && m.is) {
        return light_material(surface, m, n, v, p, rot, occ);
    }
    return light_rig(shading, surface, g.spec.xy, n, v, p, rot, occ);
}

// The light the ambient, the domes and each lamp by its cosine and diffuse
// give a surface's diffuse layer (k in composite::light_material).
fn diffuse_light(n: vec3<f32>, p: vec3<f32>, rot: vec2<f32>) -> vec3<f32> {
    var k = g.ground.xyz + (g.sky.xyz - g.ground.xyz) * (0.5 + 0.5 * n.y);
    if (u32(domes[0].x) > 0u) {
        k = k + dome_light(n);
    }
    let count = u32(g.sky.w);
    let shadows = sh.head.y != 0.0;
    for (var i = 0u; i < count; i = i + 1u) {
        let t = toward(i, p, n);
        if (t.c <= 0.0) {
            continue;
        }
        var e = t.e;
        if (shadows) {
            e = e * visibility(i, p, n, t.l, rot);
        }
        k = k + e * (t.c * g.lamps[i].extra.x);
    }
    return k;
}

// composite::light_material: the diffuse layer lit, the ambient and domes
// reflected from the mirror direction, each lamp's GGX highlight; the
// ambient, the domes and each lamp casting no shadow scaled by `occ.x`,
// each lamp casting one by `occ.y` (lamp_occlusion).
fn light_material(base: vec3<f32>, m: Material, n: vec3<f32>, v: vec3<f32>, p: vec3<f32>, rot: vec2<f32>, occ: vec2<f32>) -> vec3<f32> {
    let nv = dot(n, v);
    let layers = layers_of(base, m, max(nv, 0.0));
    var k = g.ground.xyz + (g.sky.xyz - g.ground.xyz) * (0.5 + 0.5 * n.y);
    if (u32(domes[0].x) > 0u) {
        k = k + dome_light(n);
    }
    k = k * occ.x;
    let env = shine_along(n * (2.0 * nv) - v);
    let count = u32(g.sky.w);
    var spec = vec3<f32>(0.0);
    let shadows = sh.head.y != 0.0;
    for (var i = 0u; i < count; i = i + 1u) {
        let t = toward(i, p, n);
        if (t.c <= 0.0) {
            continue;
        }
        var e = t.e;
        if (shadows) {
            e = e * visibility(i, p, n, t.l, rot);
        }
        e = e * lamp_occlusion(i, occ);
        let extra = g.lamps[i].extra;
        let nl = dot(n, t.l);
        k = k + e * (t.c * extra.x);
        // No highlight from a lamp whose light comes from below the horizon.
        if (nl > 0.0 && extra.y != 0.0) {
            let h = safe_normalize(t.l + v);
            let lobe = ggx(nl, nv, dot(n, h), layers.roughness) * extra.y;
            spec = spec + e * lobe * schlick(layers.f0, layers.f90, dot(v, h));
        }
    }
    return layers.diffuse * k + layers.reflect * env * occ.x + spec;
}

// The rig's light (composite::light_seen's own path): the albedo (clay's in
// clay shading) by the ambient, the domes and each lamp, and the Blinn
// highlight `hl_in` (strength, exponent), each lamp's light scaled by how
// much of it reaches the surface when the frame has shadows, the filter
// turned by `rot`; scaled by `occ` as in light_material.
fn light_rig(shading: u32, surface: vec3<f32>, hl_in: vec2<f32>, n: vec3<f32>, v: vec3<f32>, p: vec3<f32>, rot: vec2<f32>, occ: vec2<f32>) -> vec3<f32> {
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
    if (u32(domes[0].x) > 0u) {
        k = k + dome_light(n);
    }
    k = k * occ.x;
    let count = u32(g.sky.w);
    var spec = vec3<f32>(0.0);
    let shadows = sh.head.y != 0.0;
    for (var i = 0u; i < count; i = i + 1u) {
        let t = toward(i, p, n);
        let cos = t.c;
        if (cos <= 0.0) {
            continue;
        }
        var e = t.e;
        if (shadows) {
            e = e * visibility(i, p, n, t.l, rot);
        }
        e = e * lamp_occlusion(i, occ);
        let extra = g.lamps[i].extra;
        k = k + e * (cos * extra.x);
        let nh = max(dot(n, safe_normalize(t.l + v)), 0.0);
        // No highlight from a lamp whose light comes from below the horizon.
        if (nh > 0.0 && hl.x > 0.0 && dot(n, t.l) > 0.0) {
            spec = spec + e * (hl.x * pow(nh, hl.y) * extra.y);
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
    color[at] = vec4<f32>(sent_on(id, false), 0.0);
}

// A later bounce's light sent on (gpu.rs post_pass, Frame::bounces): as
// `radiance`, plus the bounce the pixel took (`bounce`, the last gather
// merged and blurred) times the colour it takes its diffuse light by, as
// `accumulate` adds it. So the next gather carries the light one bounce
// further: n gathers are Karma's diffuse limit n. A metal takes and sends on
// none (its diffuse layer is black); a black surface sends on nothing.
@compute @workgroup_size(8, 8)
fn radiance_bounced(@builtin(global_invocation_id) id: vec3<u32>) {
    if (!inside(id)) {
        return;
    }
    let at = id.y * g.size.x + id.x;
    // w 1: a later bounce's (`sent_hidden` adds the bounce taken too).
    color[at] = vec4<f32>(sent_on(id, true), 1.0);
}

// The colour a surface takes its bounce by (`accumulate`'s, a later
// bounce's): clay's in clay shading, else its diffuse colour.
fn bounce_colour(albedo: vec3<f32>, packed: f32, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    if (g.mode.z == 1u) {
        return g.clay.xyz;
    }
    return diffuse_colour(albedo, packed, n, v);
}

fn sent_on(id: vec3<u32>, bounced: bool) -> vec3<f32> {
    let at = id.y * g.size.x + id.x;
    let l = i32(layer.index.x);
    let a = textureLoad(albedo_tex, texel(id.xy), l, 0);
    if (a.w >= 1.0) {
        return vec3<f32>(0.0);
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
    let n = oct_decode(nd.xy);
    let v = towards_eye(p);
    // A material surface sends on its diffuse layer's light (none from a
    // metal); the rig's, the albedo's as before.
    var sent: vec3<f32>;
    if (g.mode.z == 0u && unpack_material(nd.z).is) {
        sent = diffuse_colour(base, nd.z, n, v) * diffuse_light(n, p, rot);
    } else {
        sent = light_rig(g.mode.z, base, vec2<f32>(0.0), n, v, p, rot, vec2<f32>(1.0));
    }
    if (bounced) {
        sent = sent + bounce_colour(a.xyz, nd.z, n, v) * bounce[at].xyz;
    }
    return sent;
}

// The light a hidden side of what pixel `at` shows sends on to a ray along
// `dir` that went behind its outline at `q`: `sent_on`'s, in the pixel's
// colours, lit at `q` facing back along the ray across the face the pixel
// shows (the ray's direction less its part along that face's normal: a
// box's top met past the front's outline, its back past the top's). The
// face in front's own light, as before, put a box's bright top on its
// dark back and its dim front on its bright top. Unshadowed: with the
// shadow maps (PCSS) inside the march, the post pass took 42 ms, not 24
// (1080p, 8 samples, the Cornell box); without them 25. Lit once a probe
// (where and facing as its hidden rays were on average) it cost nothing,
// but the mean facing lost an eighth of the ceiling's bounce.
fn sent_hidden(at: vec2<u32>, q: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let l = i32(layer.index.x);
    let a = textureLoad(albedo_tex, texel(at), l, 0);
    let nd = textureLoad(normal_tex, texel(at), l, 0);
    let seen = oct_decode(nd.xy);
    var m = -dir - seen * dot(-dir, seen);
    if (dot(m, m) < 1e-4) {
        m = -dir;
    }
    m = normalize(m);
    var base = a.xyz;
    if (g.mode.z == 1u) {
        base = g.clay.xyz;
    }
    let v = towards_eye(q);
    var sent: vec3<f32>;
    if (g.mode.z == 0u && unpack_material(nd.z).is) {
        sent = diffuse_colour(base, nd.z, m, v) * unshadowed_light(m, q);
    } else {
        sent = base * unshadowed_light(m, q);
    }
    // A later bounce: plus the bounce the face in front took (`sent_on`'s),
    // the nearest the depth holds to the side's own. Without it more
    // bounces brought nothing round an outline: a grey ball's more bounces
    // gave the floor 0.014 all told, under the 0.05 the metal test asks.
    let i = at.y * g.size.x + at.x;
    if (color[i].w > 0.5) {
        sent = sent + bounce_colour(a.xyz, nd.z, m, v) * bounce[i].xyz;
    }
    return sent;
}

// `diffuse_light` without the lamps' shadows.
fn unshadowed_light(n: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    var k = g.ground.xyz + (g.sky.xyz - g.ground.xyz) * (0.5 + 0.5 * n.y);
    if (u32(domes[0].x) > 0u) {
        k = k + dome_light(n);
    }
    let count = u32(g.sky.w);
    for (var i = 0u; i < count; i = i + 1u) {
        let t = toward(i, p, n);
        if (t.c <= 0.0) {
            continue;
        }
        k = k + t.e * (t.c * g.lamps[i].extra.x);
    }
    return k;
}

// The cascades' bounce (xyz) and occlusion (w) for a later sample at `p`
// facing `n`, `d` away: the first sample's, gathered once, over the pixel
// and its eight neighbours, from those whose first sample lay on this
// sample's surface (within 2% of the distance off its plane and facing as
// it does, the merge's test), weighted by how well. A pixel on an edge
// gathered its first sample's surface only: a sample of it on the other
// surface took that one's occlusion and bounce, and the edge came out
// stepped where the samples smooth it. Where none lies on it, the
// neighbour nearest to doing so; where nothing was drawn about it at the
// first sample, none.
fn cascades_on(xy: vec2<u32>, p: vec3<f32>, n: vec3<f32>, d: f32) -> vec4<f32> {
    let w = g.size.x;
    let gi = g.tier2.z != 0.0;
    let inv_gap = 1.0 / max(0.02 * d, 1e-6);
    var sum = vec4<f32>(0.0);
    var weight = 0.0;
    var best = -1.0;
    var nearest = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    for (var k = 0u; k < 9u; k = k + 1u) {
        let q = vec2<i32>(xy) + vec2<i32>(i32(k % 3u) - 1, i32(k / 3u) - 1);
        if (q.x < 0 || q.y < 0 || q.x >= i32(w) || q.y >= i32(g.size.y)) {
            continue;
        }
        let at = u32(q.y) * w + u32(q.x);
        let dq = distance[at];
        if (dq < 0.0) {
            continue;
        }
        let m = textureLoad(normal_tex, q, 0, 0);
        let there = unproject(f32(q.x) + 0.5 + layer.offset.z, f32(q.y) + 0.5 + layer.offset.w, dq);
        let gap = abs(dot(there - p, n)) * inv_gap;
        let score = pow8(max(dot(n, oct_decode(m.xy)), 0.0)) / (1.0 + gap * gap);
        var v = vec4<f32>(0.0, 0.0, 0.0, occlusion[at]);
        if (gi) {
            v = vec4<f32>(bounce[at].xyz, v.w);
        }
        if (score > best) {
            best = score;
            nearest = v;
        }
        if (gap < 1.0 && score > 0.0) {
            sum = sum + v * score;
            weight = weight + score;
        }
    }
    if (weight > 0.0) {
        return sum / weight;
    }
    return nearest;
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
        let v = towards_eye(p);
        let n = oct_decode(nd.xy);
        var ao = 1.0;
        var bounced = vec3<f32>(0.0);
        if (g.mode.y == 1u) {
            ao = occlusion[at];
            if (g.tier2.z != 0.0) {
                bounced = bounce[at].xyz;
            }
        }
        // The cascades were gathered from the first sample: the others take
        // theirs from the first sample's surface they lie on.
        if (g.tier2.w != 0.0 && layer.index.x > 0u) {
            let own = cascades_on(id.xy, p, n, nd.w);
            ao = own.w;
            bounced = own.xyz;
        }
        var rot = vec2<f32>(1.0, 0.0);
        if (sh.head.y != 0.0) {
            rot = shadow_rotation(id.xy);
        }
        if (g.tier2.w != 0.0 && g.mode.z < 2u) {
            // The cascades' occlusion is the sky's: the ambient, the domes
            // and the lamps that cast no shadow take it, a lamp casting one
            // takes its shadow alone. Taken by every light, it darkened a
            // Cornell box's lamp-lit walls by up to half on top of their
            // shadows (Karma: no darker than the shadows).
            c = light(g.mode.z, a.xyz, nd.z, n, v, p, rot, vec2<f32>(ao, 1.0));
        } else {
            c = light(g.mode.z, a.xyz, nd.z, n, v, p, rot, vec2<f32>(1.0)) * ao;
        }
        if (g.tier2.z != 0.0 && g.mode.z < 2u) {
            c = c + bounce_colour(a.xyz, nd.z, n, v) * bounced;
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
