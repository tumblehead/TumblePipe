// The GPU path's shader: fills the same render buffer as src/raster.rs,
// which is the reference (colour, camera-space normal and distance, depth);
// post.wgsl makes the picture from it as src/composite.rs does. Keep the
// two in step.

struct Globals {
    // world_to_clip, one row per vec4 (USD row-vector layout).
    clip0: vec4<f32>,
    clip1: vec4<f32>,
    clip2: vec4<f32>,
    clip3: vec4<f32>,
    // The camera's position; w 1, or 0 when it sees orthographically
    // (composite::View::ortho: every point seen from along its axis).
    eye: vec4<f32>,
    // The camera's unit right, up and back axes, world space.
    right: vec4<f32>,
    up: vec4<f32>,
    back: vec4<f32>,
    // xy: this pass's shift of the picture, in clip units per unit w, so
    // that its sample of every pixel lands on the pixel centre. z: a blurred
    // layer's moment of the shutter (0 opening, 1 closing), which moving
    // points (vs_moving, vs_keyed) are drawn at.
    jitter: vec4<f32>,
    // What fs_glass lights a see-through surface with, as post.wgsl's light
    // does an opaque one (lights::Lighting, gpu.rs Lights): the sky ambient
    // and in w the lamp count; the ground ambient; the Blinn highlight's
    // SPECULAR and SHININESS (composite::light); CLAY_ALBEDO; x: the shading (0 lit, 1 clay, 2
    // albedo, 3 occlusion); the lamps.
    sky: vec4<f32>,
    ground: vec4<f32>,
    spec: vec4<f32>,
    // The sky and ground material surfaces reflect (lights::Lighting::sky_shine).
    sky_shine: vec4<f32>,
    ground_shine: vec4<f32>,
    clay: vec4<f32>,
    shade: vec4<u32>,
    lamps: array<Lamp, 16>,
};

// lights::Lamp: xyz the unit direction towards it (w 0, directional) or its
// position (w 1 a point, 2 a point lighting the side it faces, 3 a line's
// centre), camera space; rgb its light (a point's at unit distance), w the
// least squared distance; xyz the unit direction a facing lamp emits
// towards, a line's axis; its diffuse, specular and a line's half length.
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
@group(0) @binding(0) var<uniform> g: Globals;
// The lamps' IES tables (gpu.rs Lights::ies).
@group(0) @binding(1) var<storage, read> ies: array<f32>;
// The textured domes (gpu.rs Lights::domes).
@group(0) @binding(2) var<storage, read> domes: array<vec4<f32>>;
// The directional albedo table (energy::table): A, B.
@group(0) @binding(3) var<storage, read> energy: array<vec2<f32>>;

struct MeshParams {
    // rgb: the base colour; a: the opacity (raster::Mesh::opacity).
    base: vec4<f32>,
    // x: 1 = textured (has uvs and tiles); y: 1 = a plain texture in layer 0;
    // z: the mesh's index in the frame's meshes (fs_ids); w: its highlight
    // (composite::Highlight::pack).
    mode: vec4<i32>,
    // Layer of UDIM tile 1001 + i at [i / 4][i % 4], -1 for none.
    layers: array<vec4<i32>, 25>,
    // x: its point keys over the shutter (blur::PointKeys::count), when
    // more than two (vs_keyed).
    keys: vec4<u32>,
};
@group(1) @binding(0) var<uniform> m: MeshParams;
@group(1) @binding(1) var tex: texture_2d_array<f32>;
@group(1) @binding(2) var samp: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    // Object to world, one row per vec4, then the normal matrix's rows.
    @location(4) m0: vec4<f32>,
    @location(5) m1: vec4<f32>,
    @location(6) m2: vec4<f32>,
    @location(7) m3: vec4<f32>,
    @location(8) n0: vec4<f32>,
    @location(9) n1: vec4<f32>,
    @location(10) n2: vec4<f32>,
    // Object to clip, composed in f64 on the CPU (see gpu.rs Instance).
    @location(11) c0: vec4<f32>,
    @location(12) c1: vec4<f32>,
    @location(13) c2: vec4<f32>,
    @location(14) c3: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    // The draw's instance: in the first layer, where fs_ids reads it, the
    // instance's index among the mesh's transforms.
    @location(4) @interpolate(flat) instance: u32,
    // The clip w: a perspective camera's distance in front of it, from the
    // object-to-clip rows composed camera-relative in f64 (fs).
    @location(5) w: f32,
    // Its clip x, y and z before the pass's shift and wgpu's depth range:
    // affine in the world, so its screen derivatives give the triangle's
    // plane (`facing_normal`), from the camera-relative rows as `w` is.
    @location(6) hclip: vec3<f32>,
};

@vertex
fn vs(v: VsIn, @builtin(instance_index) instance: u32) -> VsOut {
    return vertex(v, v.pos, instance);
}

// A moving mesh's corner at the layer's moment, between its position at the
// shutter's opening (pos) and closing, as blur::point_at moves it.
@vertex
fn vs_moving(v: VsIn, @location(15) closing: vec3<f32>, @builtin(instance_index) instance: u32) -> VsOut {
    let s = g.jitter.z;
    return vertex(v, v.pos + (closing - v.pos) * s, instance);
}

// A moving mesh's corner whose points have keys between the shutter's
// opening (pos) and closing, m.keys.x in all, evenly spread (k1, k2, k3 the
// later ones, the last repeated): straight along the key segment the
// layer's moment falls in, and on a key (to a millionth of a segment) that
// key, as blur::PointKeys::at moves it.
@vertex
fn vs_keyed(v: VsIn, @location(15) k1: vec3<f32>, @location(16) k2: vec3<f32>, @location(17) k3: vec3<f32>,
            @builtin(instance_index) instance: u32) -> VsOut {
    let n = clamp(m.keys.x, 2u, 4u);
    let along = clamp(g.jitter.z, 0.0, 1.0) * f32(n - 1u);
    let nearest = round(along);
    var keys = array<vec3<f32>, 4>(v.pos, k1, k2, k3);
    var pos: vec3<f32>;
    if (abs(along - nearest) <= 1e-6) {
        pos = keys[u32(nearest)];
    } else {
        let k = min(u32(floor(along)), n - 2u);
        let t = along - f32(k);
        pos = keys[k] + (keys[k + 1u] - keys[k]) * t;
    }
    return vertex(v, pos, instance);
}

fn vertex(v: VsIn, pos: vec3<f32>, instance: u32) -> VsOut {
    let w = pos.x * v.m0 + pos.y * v.m1 + pos.z * v.m2 + v.m3;
    var c = pos.x * v.c0 + pos.y * v.c1 + pos.z * v.c2 + v.c3;
    let hclip = c.xyz;
    c = vec4<f32>(c.x + g.jitter.x * c.w, c.y + g.jitter.y * c.w, c.z, c.w);
    // GL clip z in [-w, w] to wgpu's [0, w]: the same depth the CPU path
    // stores (z / w * 0.5 + 0.5), and the same near plane.
    c.z = (c.z + c.w) * 0.5;
    var out: VsOut;
    out.clip = c;
    out.world = w.xyz;
    out.normal = v.normal.x * v.n0.xyz + v.normal.y * v.n1.xyz + v.normal.z * v.n2.xyz;
    out.color = v.color;
    out.uv = v.uv;
    out.instance = instance;
    out.w = c.w;
    out.hclip = hclip;
    return out;
}

fn safe_normalize(a: vec3<f32>) -> vec3<f32> {
    let len = length(a);
    if (len > 1e-20) {
        return a / len;
    }
    return vec3<f32>(0.0, 0.0, 1.0);
}

// The render buffer's normal in two numbers (octahedral; gpu.rs
// oct_encode is the same), so its target keeps room for the highlight.
fn oct_encode(n: vec3<f32>) -> vec2<f32> {
    let p = n.xy * (1.0 / max(abs(n.x) + abs(n.y) + abs(n.z), 1e-20));
    if (n.z >= 0.0) {
        return p;
    }
    return (vec2<f32>(1.0) - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
}


fn albedo(in: VsOut) -> vec3<f32> {
    if (m.mode.x == 1) {
        var layer = -1;
        if (m.mode.y == 1) {
            layer = 0;
        } else {
            let t = i32(floor(in.uv.x)) + 10 * i32(floor(in.uv.y));
            if (t >= 0 && t < 100) {
                layer = m.layers[t / 4][t % 4];
            }
        }
        if (layer >= 0) {
            // v = 0 is the bottom of the image; row 0 of the texture is its top.
            let st = vec2<f32>(in.uv.x, 1.0 - in.uv.y);
            return textureSampleLevel(tex, samp, st, layer, 0.0).rgb;
        }
    }
    return in.color;
}

struct Buffer {
    // rgb: the surface colour; a: the depth the depth test keeps, again,
    // for the post pass to read (it cannot read the depth attachment).
    @location(0) albedo: vec4<f32>,
    @location(1) normal: vec4<f32>,
};

// composite::View::eye_way: from world position `world` the way towards the
// camera, to its position or, orthographic, along its axis (not unit).
fn to_eye_of(world: vec3<f32>) -> vec3<f32> {
    if (g.eye.w == 0.0) {
        return g.back.xyz;
    }
    return g.eye.xyz - world;
}

// composite::View::facing: the world normal turned to the side of its
// triangle the camera sees, not towards the camera itself. A smoothed
// normal on a face seen at a grazing angle leans away from the camera, and
// turned round it pointed into the solid: a box's top seen a degree above
// it, its normal leaning to the back corners, sent the probes marching into
// the box, where they took a lamp behind it, unshadowed, as the light of
// its hidden sides. The triangle's normal from the screen derivatives of
// its clip position (into the world through world_to_clip's rows, as a
// normal goes), which a quad takes on the triangle's plane however little
// of it shows; where that fails, the camera's side as before.
fn facing_normal(in: VsOut) -> vec3<f32> {
    let to_eye = to_eye_of(in.world);
    let k = cross(dpdx(in.hclip), dpdy(in.hclip));
    var face = vec3<f32>(dot(g.clip0.xyz, k), dot(g.clip1.xyz, k), dot(g.clip2.xyz, k));
    if (!(dot(face, face) > 0.0)) {
        face = to_eye;
    } else if (dot(face, to_eye) < 0.0) {
        face = -face;
    }
    var n = safe_normalize(in.normal);
    if (dot(n, face) < 0.0) {
        n = -n;
    }
    return n;
}

// composite::View::buffer_normal: the normal in camera space turned to the
// side the camera sees, and the distance in front of it.
@fragment
fn fs(in: VsOut) -> Buffer {
    let n = facing_normal(in);
    let v =safe_normalize(vec3<f32>(dot(n, g.right.xyz), dot(n, g.up.xyz), dot(n, g.back.xyz)));
    var out: Buffer;
    out.albedo = vec4<f32>(albedo(in), in.clip.z);
    // The distance from the clip w, as raster.rs takes it (1 / sum), not
    // from the f32 world position, which far from the origin is millimetres
    // off (1 cm at 6.8 m, 45 km out); the post pass unprojects it. An
    // orthographic camera's clip w is 1: its distance stays the old way.
    var d = in.w;
    if (g.eye.w == 0.0) {
        d = dot(g.eye.xyz - in.world, g.back.xyz);
    }
    out.normal = vec4<f32>(oct_encode(v), f32(m.mode.w), d);
    return out;
}

// The picking ids (raster.rs Samples::ids): the mesh and instance a pixel's
// first sample sees, drawn into their own target with their own depth test
// (gpu.rs Targets::id_pass), as the CPU path records them.
@fragment
fn fs_ids(in: VsOut) -> @location(0) vec2<i32> {
    return vec2<i32>(m.mode.z, i32(in.instance));
}

// lights::Lamp::toward: the unit direction towards lamp `i` from camera-space
// point `p`, and the light it gives there before the surface's cosine.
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

// composite::light_shining (post.wgsl's light), with the lighting in `g`
// and the packed highlight `packed`: a material's, else the rig's.
fn light(shading: u32, surface: vec3<f32>, packed: f32, n: vec3<f32>, v: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    let mat = unpack_material(packed);
    if (shading == 0u && mat.is) {
        return light_material(surface, mat, n, v, p);
    }
    return light_rig(shading, surface, g.spec.xy, n, v, p);
}

// composite::light_material, unshadowed (post.wgsl's).
fn light_material(base: vec3<f32>, mat: Material, n: vec3<f32>, v: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    let nv = dot(n, v);
    let layers = layers_of(base, mat, max(nv, 0.0));
    var k = g.ground.xyz + (g.sky.xyz - g.ground.xyz) * (0.5 + 0.5 * n.y);
    if (u32(domes[0].x) > 0u) {
        k = k + dome_light(n);
    }
    let env = shine_along(n * (2.0 * nv) - v);
    let count = u32(g.sky.w);
    var spec = vec3<f32>(0.0);
    for (var i = 0u; i < count; i = i + 1u) {
        let t = toward(i, p, n);
        if (t.c <= 0.0) {
            continue;
        }
        let extra = g.lamps[i].extra;
        let nl = dot(n, t.l);
        k = k + t.e * (t.c * extra.x);
        // No highlight from a lamp whose light comes from below the horizon.
        if (nl > 0.0 && extra.y != 0.0) {
            let h = safe_normalize(t.l + v);
            let lobe = ggx(nl, nv, dot(n, h), layers.roughness) * extra.y;
            spec = spec + t.e * lobe * schlick(layers.f0, layers.f90, dot(v, h));
        }
    }
    return layers.diffuse * k + layers.reflect * env + spec;
}

// The rig's light, with the Blinn highlight `hl_in` (strength, exponent).
fn light_rig(shading: u32, surface: vec3<f32>, hl_in: vec2<f32>, n: vec3<f32>, v: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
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
    let count = u32(g.sky.w);
    var spec = vec3<f32>(0.0);
    for (var i = 0u; i < count; i = i + 1u) {
        let t = toward(i, p, n);
        let cos = t.c;
        let extra = g.lamps[i].extra;
        k = k + t.e * (cos * extra.x);
        // No highlight from a lamp whose light comes from below the horizon.
        if (cos > 0.0 && dot(n, t.l) > 0.0) {
            let nh = max(dot(n, safe_normalize(t.l + v)), 0.0);
            if (nh > 0.0 && hl.x > 0.0) {
                spec = spec + t.e * (hl.x * pow(nh, hl.y) * extra.y);
            }
        }
    }
    return base * k + spec;
}

struct Glass {
    // The weighted sums (raster.rs Band::accum): lit colour times opacity,
    // and opacity, added up by the target's blend.
    @location(0) accum: vec4<f32>,
    // The opacity, one minus which the target's blend multiplies into the
    // revealage.
    @location(1) reveal: vec4<f32>,
};

// A see-through surface (raster::Surface::Glass) in front of the opaque
// depth, lit where it is drawn, as raster.rs Raster::draw does with `glass`:
// weighted blended order-independent transparency, every weight 1.
@fragment
fn fs_glass(in: VsOut) -> Glass {
    let to_eye = to_eye_of(in.world);
    let n = facing_normal(in);
    let nc =safe_normalize(vec3<f32>(dot(n, g.right.xyz), dot(n, g.up.xyz), dot(n, g.back.xyz)));
    let v = safe_normalize(vec3<f32>(dot(to_eye, g.right.xyz), dot(to_eye, g.up.xyz), dot(to_eye, g.back.xyz)));
    // composite::View::camera_point: where the lamps light it from.
    let rel = in.world - g.eye.xyz;
    let p = vec3<f32>(dot(rel, g.right.xyz), dot(rel, g.up.xyz), dot(rel, g.back.xyz));
    let lit = light(g.shade.x, albedo(in), f32(m.mode.w), nc, v, p);
    let a = m.base.w;
    var out: Glass;
    out.accum = vec4<f32>(lit * a, a);
    out.reveal = vec4<f32>(a, a, a, a);
    return out;
}
