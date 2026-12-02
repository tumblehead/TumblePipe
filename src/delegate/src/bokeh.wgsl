// Depth of field by the bokeh kernel (TP #135) on the card: src/bokeh.rs is
// the reference and documents the method; this runs its steps in its order.
// `coc` gives every pixel its signed radius of confusion and each 16-pixel
// tile its largest (of all, and of those up to LEVEL); `down1`/`down2` sum
// the half and quarter resolution levels' texels; `level1`/`level2` gather
// the large radii there; `composite` gathers the rest at full resolution and
// lays the levels in.

struct Params {
    // Width, height, tiles across, tiles down.
    size: vec4<u32>,
    // Polygon sides (0 round), table entries, M's largest stretch
    // (bokeh.rs Shape::stretch, f32 bits), 0.
    counts: vec4<u32>,
    // Distance from window depth: p22, p32, p23, p33.
    depth: vec4<f32>,
    // Clip w from distance (p11, p15); aperture radius times pixels per unit
    // at clip w 1; the focus distance.
    lens: vec4<f32>,
    // Radius of what nothing covers, the largest radius, the area beyond the
    // table per r^2, the table's step.
    far: vec4<f32>,
    // Lens space to the base shape, row-major 2x2.
    m: vec4<f32>,
    // Inradius, its pixels per unit of radius, the cat eye, the steepest
    // edge slope (bokeh.rs Shape::slope).
    shape: vec4<f32>,
    // The polygon's side normals, two to a vec4.
    normals: array<vec4<f32>, 8>,
    // The half and quarter levels: texels across and down, tiles across and
    // down.
    level1: vec4<u32>,
    level2: vec4<u32>,
}

const TILE: u32 = 16u;
const SHARP: f32 = 0.5;
// bokeh.rs LEVEL_PX, TEXEL_V4, GATHERED_V4.
const LEVEL: f32 = 8.0;
const TEXEL: u32 = 10u;
// bokeh.rs SQUARE_REACH.
const SQUARE_REACH: f32 = 0.7072;
// bokeh.rs LIGHT_FLOOR.
const LIGHT_FLOOR: f32 = 1e-3;
const GATHERED: u32 = 4u;

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> color: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> depth: array<f32>;
@group(0) @binding(3) var<storage, read_write> cocs: array<f32>;
// Tiles' largest radii: all, those up to LEVEL, level 1's, level 2's; then
// each level's rest marks (rest_base).
@group(0) @binding(4) var<storage, read_write> tiles: array<atomic<u32>>;
@group(0) @binding(5) var<storage, read> table: array<f32>;
@group(0) @binding(6) var<storage, read_write> out: array<vec4<f32>>;
// Level 1's texels, then level 2's.
@group(0) @binding(7) var<storage, read_write> levels: array<vec4<f32>>;
// Level 1's gather, then level 2's.
@group(0) @binding(8) var<storage, read_write> gathered: array<vec4<f32>>;
// The coverage table (`lut`).
@group(0) @binding(9) var<storage, read_write> covers: array<vec4<f32>>;

fn level_of(l: u32) -> vec4<u32> {
    return select(p.level2, p.level1, l == 1u);
}

fn small_tiles() -> u32 {
    return p.size.z * p.size.w;
}

fn level_tiles(l: u32) -> u32 {
    let base = 2u * p.size.z * p.size.w;
    return select(base + p.level1.z * p.level1.w, base, l == 1u);
}

// A bit a texel, 32 to a word, rows of level `l`: whether a side of it is
// one gather_rest works out (its places not at its middle).
fn rest_words(l: u32) -> u32 {
    return (level_of(l).x + 31u) / 32u;
}

fn rest_base(l: u32) -> u32 {
    let base = level_tiles(2u) + p.level2.z * p.level2.w;
    return select(base + rest_words(1u) * p.level1.y, base, l == 1u);
}

fn texel_base(l: u32) -> u32 {
    return select(TEXEL * p.level1.x * p.level1.y, 0u, l == 1u);
}

fn gathered_base(l: u32) -> u32 {
    return select(GATHERED * p.level1.x * p.level1.y, 0u, l == 1u);
}

// bokeh.rs Focus::coc.
fn coc_of(z: f32) -> f32 {
    if (z >= 1.0 || z != z) {
        return p.far.x;
    }
    let ndc = 2.0 * z - 1.0;
    let d = -(p.depth.y - ndc * p.depth.w) / (ndc * p.depth.z - p.depth.x);
    let w = max(abs(p.lens.y - d * p.lens.x), 1e-12);
    let c = p.lens.z * (d / p.lens.w - 1.0) / w;
    // Not finite: 0.
    if (!(abs(c) <= 3.0e38)) {
        return 0.0;
    }
    return clamp(c, -p.far.y, p.far.y);
}

var<workgroup> tile_all: atomic<u32>;
var<workgroup> tile_small: atomic<u32>;

// A workgroup a tile: its largest radii found among its own threads, then
// written once.
@compute @workgroup_size(16, 16)
fn coc(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_index) li: u32, @builtin(workgroup_id) wg: vec3<u32>) {
    if (li == 0u) {
        atomicStore(&tile_all, 0u);
        atomicStore(&tile_small, 0u);
    }
    workgroupBarrier();
    if (id.x < p.size.x && id.y < p.size.y) {
        let i = id.y * p.size.x + id.x;
        let c = coc_of(depth[i]);
        cocs[i] = c;
        // Non-negative f32 bits order as the values do.
        atomicMax(&tile_all, bitcast<u32>(abs(c)));
        if (abs(c) <= LEVEL) {
            atomicMax(&tile_small, bitcast<u32>(abs(c)));
        }
    }
    workgroupBarrier();
    if (li == 0u) {
        let t = wg.y * p.size.z + wg.x;
        atomicStore(&tiles[t], atomicLoad(&tile_all));
        atomicStore(&tiles[small_tiles() + t], atomicLoad(&tile_small));
    }
}

// bokeh.rs reach_in, over the tiles from `base`, `tx` x `ty` of them.
fn reach_in(base: u32, tx: u32, ty: u32, x: u32, y: u32, most_radius: f32) -> f32 {
    let span = (u32(most_radius + 1.0) + TILE - 1u) / TILE;
    let cx = x / TILE;
    let cy = y / TILE;
    var most = 0.0;
    let j0 = select(0u, cy - span, cy >= span);
    let i0 = select(0u, cx - span, cx >= span);
    let j1 = min(cy + span + 1u, ty);
    let i1 = min(cx + span + 1u, tx);
    for (var j = j0; j < j1; j++) {
        for (var i = i0; i < i1; i++) {
            let m = bitcast<f32>(atomicLoad(&tiles[base + j * tx + i]));
            if (m <= most) {
                continue;
            }
            var gx = 0.0;
            if (x < i * TILE) {
                gx = f32(i * TILE - x);
            } else if (x > i * TILE + TILE - 1u) {
                gx = f32(x - (i * TILE + TILE - 1u));
            }
            var gy = 0.0;
            if (y < j * TILE) {
                gy = f32(j * TILE - y);
            } else if (y > j * TILE + TILE - 1u) {
                gy = f32(y - (j * TILE + TILE - 1u));
            }
            if (gx * gx + gy * gy <= (m + 1.0) * (m + 1.0)) {
                most = m;
            }
        }
    }
    return most;
}

// bokeh.rs Shape::coverage.
fn coverage(o: vec2<f32>, c: f32, e: vec2<f32>) -> f32 {
    let r = abs(c);
    if (r < SHARP) {
        return select(0.0, 1.0, o.x == 0.0 && o.y == 0.0);
    }
    let v = vec2<f32>(o.x / c, -o.y / c);
    let a = vec2<f32>(v.x + 0.5 * e.x, v.y + 0.5 * e.y);
    let w = vec2<f32>(p.m.x * a.x + p.m.y * a.y, p.m.z * a.x + p.m.w * a.y);
    let round = sqrt(w.x * w.x + w.y * w.y);
    // The two nearest sides.
    var first = -3.4028235e38;
    var second = -3.4028235e38;
    var n1 = vec2<f32>(0.0);
    var n2 = vec2<f32>(0.0);
    for (var k = 0u; k < p.counts.x; k++) {
        let pair = p.normals[k / 2u];
        let n = select(pair.xy, pair.zw, (k & 1u) == 1u);
        let d = w.x * n.x + w.y * n.y;
        if (d > first) {
            second = first;
            n2 = n1;
            first = d;
            n1 = n;
        } else if (d > second) {
            second = d;
            n2 = n;
        }
    }
    let h = p.shape.x;
    // bokeh.rs Shape::coverage's shortcut: no edge within half the pixel's
    // diagonal.
    let inside = 1.0 - select(first / h, round, p.counts.x == 0u);
    let band = SQUARE_REACH * p.shape.w / r;
    if (inside <= -band) {
        return 0.0;
    }
    if (inside >= band) {
        if (p.shape.z > 0.0) {
            return barrel(v, e, r);
        }
        return 1.0;
    }
    var cover: f32;
    if (p.counts.x == 0u) {
        let t = round;
        let e1 = edge_of(t, w / t, r);
        cover = select(pixel_inside(e1.x, e1.yz), 1.0, t < 1e-6);
    } else {
        // What of the pixel's square the two nearest sides both leave.
        let e1 = edge_of(first / h, n1 / h, r);
        let e2 = edge_of(second / h, n2 / h, r);
        cover = square_inside(e1.x, e1.yz, e2.x, e2.yz);
    }
    if (p.shape.z > 0.0) {
        cover = min(cover, barrel(v, e, r));
    }
    return cover;
}

// bokeh.rs Shape::barrel.
fn barrel(v: vec2<f32>, e: vec2<f32>, r: f32) -> f32 {
    let b = vec2<f32>(v.x - 0.5 * e.x, v.y - 0.5 * e.y);
    let t2 = sqrt(b.x * b.x + b.y * b.y);
    if (t2 < 1e-6) {
        return 1.0;
    }
    return pixel_inside((1.0 - t2) * r, b);
}

// bokeh.rs Shape::wholly: what every pixel within `spread` of `o` covers
// when that is one answer for them all (1 or 0), else -1.
fn wholly(o: vec2<f32>, spread: f32, c: f32, e: vec2<f32>) -> f32 {
    let r = abs(c);
    if (r < SHARP) {
        return -1.0;
    }
    let v = vec2<f32>(o.x / c, -o.y / c);
    let a = vec2<f32>(v.x + 0.5 * e.x, v.y + 0.5 * e.y);
    let w = vec2<f32>(p.m.x * a.x + p.m.y * a.y, p.m.z * a.x + p.m.w * a.y);
    let round = sqrt(w.x * w.x + w.y * w.y);
    let h = select(p.shape.x, 1.0, p.counts.x == 0u);
    let margin = (SQUARE_REACH * p.shape.w + bitcast<f32>(p.counts.z) * spread / h) / r;
    var inside = 1.0 - round;
    // A polygon lies between its inner circle and its outer: only between
    // them does the nearest side need finding.
    if (p.counts.x > 0u && 1.0 - round / h < margin && inside > -margin) {
        var most = -3.4028235e38;
        for (var k = 0u; k < p.counts.x; k++) {
            let pair = p.normals[k / 2u];
            let n = select(pair.xy, pair.zw, (k & 1u) == 1u);
            most = max(most, w.x * n.x + w.y * n.y);
        }
        inside = 1.0 - most / h;
    }
    if (inside <= -margin) {
        return 0.0;
    }
    if (inside < margin) {
        return -1.0;
    }
    if (p.shape.z > 0.0) {
        let b = vec2<f32>(v.x - 0.5 * e.x, v.y - 0.5 * e.y);
        let edge = (1.0 - sqrt(b.x * b.x + b.y * b.y)) * r;
        let reach = SQUARE_REACH + spread;
        if (edge <= -reach) {
            return 0.0;
        }
        if (edge < reach) {
            return -1.0;
        }
    }
    return 1.0;
}

// bokeh.rs places_spread.
fn places_spread(corner: f32, lit: vec2<f32>, at: vec2<f32>, nf: f32) -> f32 {
    let d = lit - at;
    return (corner + 0.5 * sqrt(d.x * d.x + d.y * d.y)) * nf * 1.0001 + 1e-5;
}

// bokeh.rs Shape::coverage's edge: from an edge's measure t and base slope,
// how far inside it the pixel's centre is in pixels (x) and its outward
// normal across the pixels (yz).
fn edge_of(t: f32, slope: vec2<f32>, r: f32) -> vec3<f32> {
    let g = vec2<f32>(p.m.x * slope.x + p.m.z * slope.y, p.m.y * slope.x + p.m.w * slope.y) / r;
    let l = sqrt(g.x * g.x + g.y * g.y);
    return vec3<f32>((1.0 - t) / l, g / l);
}

// bokeh.rs square_inside, the area summed along the region's boundary
// (half the cross product of each piece's ends, counter-clockwise): the
// square's sides within both edges, and each edge's chord within the square
// and the other edge. The same area as clipping the square, without the
// polygon arrays, which the card keeps in memory.
fn square_inside(s1: f32, n1: vec2<f32>, s2: f32, n2: vec2<f32>) -> f32 {
    let r1 = 0.5 * (abs(n1.x) + abs(n1.y));
    let r2 = 0.5 * (abs(n2.x) + abs(n2.y));
    if (s1 <= -r1 || s2 <= -r2) {
        return 0.0;
    }
    if (s2 >= r2) {
        return pixel_inside(s1, n1);
    }
    if (s1 >= r1) {
        return pixel_inside(s2, n2);
    }
    let c0 = vec2<f32>(-0.5, -0.5);
    let c1 = vec2<f32>(0.5, -0.5);
    let c2 = vec2<f32>(0.5, 0.5);
    let c3 = vec2<f32>(-0.5, 0.5);
    var sum = square_side(c0, c1, s1, n1, s2, n2);
    sum += square_side(c1, c2, s1, n1, s2, n2);
    sum += square_side(c2, c3, s1, n1, s2, n2);
    sum += square_side(c3, c0, s1, n1, s2, n2);
    sum += edge_chord(s1, n1, s2, n2);
    sum += edge_chord(s2, n2, s1, n1);
    return clamp(sum, 0.0, 1.0);
}

// The part of the segment from `p0` along `d`, t within `t`, where
// a + b t <= 0.
fn keep(t: vec2<f32>, a: f32, b: f32) -> vec2<f32> {
    if (b == 0.0) {
        return select(t, vec2<f32>(1.0, 0.0), a > 0.0);
    }
    let c = -a / b;
    return select(vec2<f32>(t.x, min(t.y, c)), vec2<f32>(max(t.x, c), t.y), b < 0.0);
}

// Half the cross product of a piece's ends (none when it is empty).
fn piece(p0: vec2<f32>, d: vec2<f32>, t: vec2<f32>) -> f32 {
    if (t.x >= t.y) {
        return 0.0;
    }
    let a = p0 + d * t.x;
    let b = p0 + d * t.y;
    return 0.5 * (a.x * b.y - b.x * a.y);
}

// The square's side from `a` to `b` within both edges.
fn square_side(a: vec2<f32>, b: vec2<f32>, s1: f32, n1: vec2<f32>, s2: f32, n2: vec2<f32>) -> f32 {
    let d = b - a;
    var t = vec2<f32>(0.0, 1.0);
    t = keep(t, dot(n1, a) - s1, dot(n1, d));
    t = keep(t, dot(n2, a) - s2, dot(n2, d));
    return piece(a, d, t);
}

// Edge (s, n)'s chord within the square and the other edge (so, no), run
// with the inside on its left.
fn edge_chord(s: f32, n: vec2<f32>, so: f32, no: vec2<f32>) -> f32 {
    let p0 = n * s;
    let d = vec2<f32>(-n.y, n.x);
    var t = vec2<f32>(-2.0, 2.0);
    t = keep(t, p0.x - 0.5, d.x);
    t = keep(t, -p0.x - 0.5, -d.x);
    t = keep(t, p0.y - 0.5, d.y);
    t = keep(t, -p0.y - 0.5, -d.y);
    t = keep(t, dot(no, p0) - so, dot(no, d));
    return piece(p0, d, t);
}

// bokeh.rs pixel_inside.
fn pixel_inside(s: f32, n: vec2<f32>) -> f32 {
    let u = abs(n / length(n));
    let a = max(u.x, u.y);
    let b = min(u.x, u.y);
    let corner = 0.5 * (a + b);
    if (s >= corner) {
        return 1.0;
    }
    if (s <= -corner) {
        return 0.0;
    }
    let q = abs(s);
    var f: f32;
    if (q <= 0.5 * (a - b)) {
        f = 0.5 + q / a;
    } else {
        let t = corner - q;
        f = 1.0 - t * t / (2.0 * a * b);
    }
    return select(1.0 - f, f, s >= 0.0);
}

// bokeh.rs Shape::area.
fn area(r: f32) -> f32 {
    if (r < SHARP) {
        return 1.0;
    }
    let at = r / p.far.w;
    let last = p.counts.y - 1u;
    if (at >= f32(last)) {
        return p.far.z * r * r;
    }
    let i = u32(at);
    let t = at - f32(i);
    return table[i] + (table[i + 1u] - table[i]) * t;
}

// bokeh.rs cat_eye_at.
fn cat_eye_at(px: f32, py: f32) -> vec2<f32> {
    let cat = p.shape.z;
    if (cat <= 0.0) {
        return vec2<f32>(0.0, 0.0);
    }
    let w = p.size.x;
    let h = p.size.y;
    let half = 0.5 * sqrt(f32(w * w + h * h));
    let q = vec2<f32>((px - 0.5 * f32(w)) / half, (0.5 * f32(h) - py) / half);
    let e = vec2<f32>(cat * q.x, cat * q.y);
    let len = sqrt(e.x * e.x + e.y * e.y);
    if (len > p.shape.x) {
        return vec2<f32>(e.x * p.shape.x / len, e.y * p.shape.x / len);
    }
    return e;
}

// bokeh.rs cat_eye_offset.
fn cat_eye_offset(x: u32, y: u32) -> vec2<f32> {
    return cat_eye_at(f32(x) + 0.5, f32(y) + 0.5);
}

const EYE_N: u32 = 17u;

// bokeh.rs Shape::eye_share: the barrel's table follows the area table.
fn eye_share(e: vec2<f32>) -> f32 {
    let last = f32(EYE_N - 1u);
    let gx = clamp((e.x + 1.0) * 0.5 * last, 0.0, last - 1e-3);
    let gy = clamp((e.y + 1.0) * 0.5 * last, 0.0, last - 1e-3);
    let ix = u32(gx);
    let iy = u32(gy);
    let tx = gx - f32(ix);
    let ty = gy - f32(iy);
    let base = p.counts.y;
    let v00 = table[base + iy * EYE_N + ix];
    let v10 = table[base + iy * EYE_N + ix + 1u];
    let v01 = table[base + (iy + 1u) * EYE_N + ix];
    let v11 = table[base + (iy + 1u) * EYE_N + ix + 1u];
    let top = v00 + (v10 - v00) * tx;
    let bottom = v01 + (v11 - v01) * tx;
    return top + (bottom - top) * ty;
}

// bokeh.rs is_near.
fn near_of(c: f32) -> bool {
    return c < 0.0 && -c >= SHARP;
}

// bokeh.rs spread: the radius (x) and whether into the near layer (y > 0).
fn spread(cs: f32, behind: bool, cp: f32) -> vec2<f32> {
    let near = near_of(cs);
    let rp = abs(cp);
    if (near_of(cp) && (!near || cs > cp + SHARP)) {
        return vec2<f32>(rp, 0.0);
    }
    var r = abs(cs);
    if (behind) {
        r = min(r, rp);
    }
    return vec2<f32>(r, select(0.0, 1.0, near));
}

// bokeh.rs at_level.
fn at_level(c: f32, l: u32) -> bool {
    let r = abs(c);
    if (l == 1u) {
        return r > LEVEL && r <= 2.0 * LEVEL;
    }
    return r > 2.0 * LEVEL;
}

// bokeh.rs down.
fn down(l: u32, id: vec3<u32>) {
    let lv = level_of(l);
    if (id.x >= lv.x || id.y >= lv.y) {
        return;
    }
    let w = p.size.x;
    let h = p.size.y;
    let s = 1u << l;
    let sf = f32(s);
    let cx = (f32(id.x) + 0.5) * sf;
    let cy = (f32(id.y) + 0.5) * sf;
    var t: array<vec4<f32>, 10>;
    for (var k = 0u; k < TEXEL; k++) {
        t[k] = vec4<f32>(0.0);
    }
    // Per side: weight, weighted radius; place by brightness (x, y, sum),
    // place by weight (x, y); and every pixel's weight.
    var near_side = vec2<f32>(0.0);
    var far_side = vec2<f32>(0.0);
    var near_lit = vec3<f32>(0.0);
    var far_lit = vec3<f32>(0.0);
    var near_at = vec2<f32>(0.0);
    var far_at = vec2<f32>(0.0);
    var weight = 0.0;
    var m = 0.0;
    var every = 0.0;
    var big = 0.0;
    var big_n = 0.0;
    // Past the frame, its edge goes on: every texel's window is whole.
    let x0 = i32(id.x * s) - i32(s / 2u);
    let y0 = i32(id.y * s) - i32(s / 2u);
    for (var y = y0; y < y0 + 2 * i32(s); y++) {
        let wy = 1.0 - abs(f32(y) + 0.5 - cy) / sf;
        let inside_y = y >= 0 && y < i32(h);
        let yc = u32(clamp(y, 0, i32(h) - 1));
        for (var x = x0; x < x0 + 2 * i32(s); x++) {
            let i = yc * w + u32(clamp(x, 0, i32(w) - 1));
            let c = cocs[i];
            let col = color[i];
            let wt = (1.0 - abs(f32(x) + 0.5 - cx) / sf) * wy;
            weight += wt;
            if (c >= -LEVEL) {
                t[6] += col * wt;
                t[7].x += wt;
            }
            if (at_level(c, l)) {
                let place = vec2<f32>(f32(x) + 0.5 - cx, f32(y) + 0.5 - cy) / sf;
                let lit = wt * (max(col.x, 0.0) + max(col.y, 0.0) + max(col.z, 0.0) + LIGHT_FLOOR);
                if (c < 0.0) {
                    t[0] += col * wt;
                    near_side += vec2<f32>(wt, c * wt);
                    near_lit += vec3<f32>(place * lit, lit);
                    near_at += place * wt;
                } else {
                    t[1] += col * wt;
                    far_side += vec2<f32>(wt, c * wt);
                    far_lit += vec3<f32>(place * lit, lit);
                    far_at += place * wt;
                }
            }
            // The block itself: its own pixels in the frame.
            if (!inside_y || x < 0 || x >= i32(w) || u32(x) / s != id.x || u32(y) / s != id.y) {
                continue;
            }
            m += 1.0;
            every += c;
            if (abs(c) > LEVEL) {
                big += c;
                big_n += 1.0;
            }
            if (c < 0.0 && -c >= SHARP) {
                t[4] += col;
                t[5].y += 1.0;
                t[5].z += c;
            } else {
                t[3] += col;
                t[5].x += 1.0;
            }
        }
    }
    if (near_side.x > 0.0) {
        t[0] = t[0] / near_side.x;
        t[2].x = near_side.x / weight;
        t[2].y = near_side.y / near_side.x;
        t[8] = vec4<f32>(snap(near_lit.xy / near_lit.z), t[8].zw);
        t[9] = vec4<f32>(snap(near_at / near_side.x), t[9].zw);
    }
    if (far_side.x > 0.0) {
        t[1] = t[1] / far_side.x;
        t[2].z = far_side.x / weight;
        t[2].w = far_side.y / far_side.x;
        t[8] = vec4<f32>(t[8].xy, snap(far_lit.xy / far_lit.z));
        t[9] = vec4<f32>(t[9].xy, snap(far_at / far_side.x));
    }
    let behind = t[7].x;
    if (behind > 0.0) {
        t[6] = t[6] / behind;
        t[7].x = behind / weight;
    }
    if (t[5].y > 0.0) {
        t[5].z = t[5].z / t[5].y;
    }
    t[5].w = select(every / m, big / big_n, big_n > 0.0);
    // A side whose light and weight sit at the texel's middle reads its
    // coverage from the table (`lut`): its radius keeps the flag in its
    // sign (side_radius).
    if (t[2].x > 0.0 && centred(t[8].xy, t[9].xy)) {
        t[2].y = -t[2].y;
    }
    if (t[2].z > 0.0 && centred(t[8].zw, t[9].zw)) {
        t[2].w = -t[2].w;
    }
    if ((t[2].x > 0.0 && t[2].y < 0.0) || (t[2].z > 0.0 && t[2].w > 0.0)) {
        atomicOr(&tiles[rest_base(l) + id.y * rest_words(l) + id.x / 32u], 1u << (id.x % 32u));
    }
    let o = texel_base(l) + (id.y * lv.x + id.x) * TEXEL;
    for (var k = 0u; k < TEXEL; k++) {
        levels[o + k] = t[k];
    }
    // bokeh.rs level_radius.
    var r = 0.0;
    if (t[2].x > 0.0) {
        r = max(r, abs(t[2].y) / sf);
    }
    if (t[2].z > 0.0) {
        r = max(r, abs(t[2].w) / sf);
    }
    atomicMax(&tiles[level_tiles(l) + (id.y / TILE) * lv.z + id.x / TILE], bitcast<u32>(r));
}

@compute @workgroup_size(8, 8)
fn down1(@builtin(global_invocation_id) id: vec3<u32>) {
    down(1u, id);
}

@compute @workgroup_size(8, 8)
fn down2(@builtin(global_invocation_id) id: vec3<u32>) {
    down(2u, id);
}

// bokeh.rs PLACE_SNAP, snap.
const PLACE_SNAP: f32 = 1.0 / 64.0;

fn snap(v: vec2<f32>) -> vec2<f32> {
    return select(v, vec2<f32>(0.0), abs(v.x) <= PLACE_SNAP && abs(v.y) <= PLACE_SNAP);
}

// A side whose places are at its texel's middle: its coverage is the table's.
fn centred(lit: vec2<f32>, at: vec2<f32>) -> bool {
    return all(lit == vec2<f32>(0.0)) && all(at == vec2<f32>(0.0));
}

// A level texel's side `k` radius (a near side's below 0, a far one's
// above), and whether its places are at its middle: kept in the radius's
// sign, turned (down).
fn side_radius(sides: vec4<f32>, k: u32) -> f32 {
    return select(-abs(sides.y), abs(sides.w), k == 1u);
}

fn side_centred(sides: vec4<f32>, k: u32) -> bool {
    return select(sides.y > 0.0, sides.w < 0.0, k == 1u);
}

// The coverage table: for each level, side (near, far), radius on the
// table's steps (a texel's at most: 8 at level 1, 12 at level 2) and texel
// offset within the window's reach (10, 14), the coverage of a texel whose
// places are at its middle at each of its places (bokeh.rs gather_level
// with lit and at 0), over its area: what most texels' gathers read
// instead of working it out (the card's own coverage, so the same values).
// Built when the aperture changes (lut_build).
const LUT_STEPS1: u32 = 65u;
const LUT_REACH1: i32 = 10;
const LUT_STEPS2: u32 = 97u;
const LUT_REACH2: i32 = 14;

fn lut_steps(l: u32) -> u32 {
    return select(LUT_STEPS2, LUT_STEPS1, l == 1u);
}

fn lut_reach(l: u32) -> i32 {
    return select(LUT_REACH2, LUT_REACH1, l == 1u);
}

fn lut_base(l: u32) -> u32 {
    let w1 = u32(2 * LUT_REACH1 + 1);
    return select(2u * LUT_STEPS1 * w1 * w1, 0u, l == 1u);
}

fn lut_size() -> u32 {
    let w2 = u32(2 * LUT_REACH2 + 1);
    return lut_base(2u) + 2u * LUT_STEPS2 * w2 * w2;
}

fn lut_at(l: u32, far: u32, step: u32, dx: i32, dy: i32) -> u32 {
    let reach = lut_reach(l);
    let w = u32(2 * reach + 1);
    return lut_base(l) + ((far * lut_steps(l) + step) * w + u32(dy + reach)) * w + u32(dx + reach);
}

@compute @workgroup_size(64)
fn lut_build(@builtin(global_invocation_id) id: vec3<u32>) {
    var i = id.x;
    if (i >= lut_size()) {
        return;
    }
    let l = select(2u, 1u, i < lut_base(2u));
    i -= lut_base(l);
    let reach = lut_reach(l);
    let w = u32(2 * reach + 1);
    let dx = i32(i % w) - reach;
    let dy = i32((i / w) % w) - reach;
    let step = (i / (w * w)) % lut_steps(l);
    let far = i / (w * w * lut_steps(l));
    let n = subs(l);
    let nf = f32(n);
    let rt = f32(step) * p.far.w;
    let signed = select(-rt, rt, far == 1u);
    let a = area(rt * nf) / (nf * nf);
    let fx = f32(dx);
    let fy = f32(dy);
    var v = vec4<f32>(0.0);
    for (var j = 0u; j < n * n; j++) {
        let u = vec2<f32>(fx, fy) + (vec2<f32>(f32(j % n), f32(j / n)) + 0.5) / nf - 0.5;
        v[j] = coverage(u * nf, signed * nf, vec2<f32>(0.0, 0.0)) / a;
    }
    if (n == 1u) {
        v = vec4<f32>(v.x);
    }
    covers[lut_at(l, far, step, dx, dy)] = v;
}

// bokeh.rs subs: places a level's texel is gathered at, per side.
fn subs(l: u32) -> u32 {
    return select(1u, 2u, l == 2u);
}

// A level's gather grid: its texels times its subs, at half resolution.
fn grid_of(l: u32) -> vec2<u32> {
    return level_of(l).xy * subs(l);
}

// What a level texel receives with (bokeh.rs gather_level): its reach,
// its radius, whether it is a large near texel taking what is behind it
// (and at this level), that radius on the table's steps, and the window's
// bound (0: it gathers nothing).
struct Receiver {
    cp: f32,
    rp: f32,
    hides: bool,
    behind: bool,
    rt_behind: f32,
    bound: f32,
}

fn receiver(l: u32, id: vec3<u32>) -> Receiver {
    let lv = level_of(l);
    let s = f32(1u << l);
    var v: Receiver;
    v.cp = 0.0;
    v.bound = 0.0;
    let rch = reach_in(level_tiles(l), lv.z, lv.w, id.x, id.y, p.far.y / s);
    if (rch < SHARP) {
        v.rp = 0.0;
        v.hides = false;
        v.behind = false;
        v.rt_behind = 0.0;
        return v;
    }
    v.cp = levels[texel_base(l) + (id.y * lv.x + id.x) * TEXEL + 5u].w;
    v.rp = abs(v.cp);
    v.hides = near_of(v.cp) && v.rp > LEVEL;
    v.behind = v.hides && at_level(v.cp, l);
    v.rt_behind = floor(v.rp / s / p.far.w + 0.5) * p.far.w;
    v.bound = rch + 2.0;
    if (v.behind) {
        v.bound = max(rch, v.rt_behind) + 2.0;
    }
    return v;
}

// A source texel's side `k` as the receiver `v` takes it: its share (none
// at or below 0), its radius on the table's steps, and whether its places
// are at its middle.
struct Side {
    f: f32,
    rt: f32,
    centre: bool,
}

fn side_of(l: u32, k: u32, at: u32, sides: vec4<f32>, v: Receiver) -> Side {
    var o: Side;
    if (k == 1u && v.hides) {
        o.f = select(0.0, levels[at + 7u].x, v.behind);
        o.rt = v.rt_behind;
        o.centre = true;
        return o;
    }
    let c = side_radius(sides, k);
    var r = abs(c);
    if (c > v.cp) {
        r = min(r, v.rp);
    }
    o.f = select(sides.x, sides.z, k == 1u);
    // On the table's steps, where the area is the lattice's sum.
    o.rt = floor(r / f32(1u << l) / p.far.w + 0.5) * p.far.w;
    o.centre = side_centred(sides, k);
    return o;
}

// Whether a side `dx`, `dy` texels away reads its coverage from the table
// (gather_level) or is worked out (gather_rest).
fn by_table(l: u32, side: Side, dx: i32, dy: i32) -> bool {
    let step = u32(side.rt / p.far.w + 0.5);
    return side.centre && p.shape.z <= 0.0 && step < lut_steps(l) && abs(dx) <= lut_reach(l) && abs(dy) <= lut_reach(l);
}

// Where level `l`'s gather at texel `id`'s place `j` is.
fn gathered_at(l: u32, id: vec3<u32>, j: u32) -> u32 {
    let n = subs(l);
    let gx = id.x * n + j % n;
    let gy = id.y * n + j / n;
    return gathered_base(l) + (gy * level_of(l).x * n + gx) * GATHERED;
}

// bokeh.rs gather_level, at all its texel's places at once (they share the
// texels they read), in two passes: this one the fill and every side whose
// coverage the table holds (most), counting the rest; gather_rest the rest,
// where there are any. Apart, each keeps the card's registers few for the
// work it does most.
fn gather_level(l: u32, id: vec3<u32>) {
    let lv = level_of(l);
    if (id.x >= lv.x || id.y >= lv.y) {
        return;
    }
    // Per place (a component each) where they differ, and what every place
    // takes alike: near and far colour and weights.
    var near0 = vec4<f32>(0.0);
    var near1 = vec4<f32>(0.0);
    var near2 = vec4<f32>(0.0);
    var near3 = vec4<f32>(0.0);
    var far0 = vec4<f32>(0.0);
    var far1 = vec4<f32>(0.0);
    var far2 = vec4<f32>(0.0);
    var far3 = vec4<f32>(0.0);
    var near_w = vec4<f32>(0.0);
    var far_w = vec4<f32>(0.0);
    var near_all = vec4<f32>(0.0);
    var far_all = vec4<f32>(0.0);
    var wts_all = vec2<f32>(0.0);
    var fill = vec4<f32>(0.0);
    var fill_n = 0.0;
    var rest = 0.0;
    let v = receiver(l, id);
    let base = texel_base(l);
    // None (not even its own texel) when it gathers nothing.
    let b = select(-1, i32(floor(v.bound)), v.bound > 0.0);
    for (var dy = -b; dy <= b; dy++) {
        for (var dx = -b; dx <= b; dx++) {
            let fx = f32(dx);
            let fy = f32(dy);
            if (fx * fx + fy * fy > v.bound * v.bound) {
                continue;
            }
            let sx = u32(clamp(i32(id.x) - dx, 0, i32(lv.x) - 1));
            let sy = u32(clamp(i32(id.y) - dy, 0, i32(lv.y) - 1));
            let at = base + (sy * lv.x + sx) * TEXEL;
            let counts = levels[at + 5u];
            fill += levels[at + 3u];
            fill_n += counts.x;
            if (counts.y > 0.0 && counts.z > v.cp + SHARP) {
                fill += levels[at + 4u];
                fill_n += counts.y;
            }
            let sides = levels[at + 2u];
            for (var k = 0u; k < 2u; k++) {
                let side = side_of(l, k, at, sides, v);
                if (side.f <= 0.0) {
                    continue;
                }
                if (!by_table(l, side, dx, dy)) {
                    rest += 1.0;
                    continue;
                }
                let step = u32(side.rt / p.far.w + 0.5);
                let w = covers[lut_at(l, k, step, dx, dy)] * side.f;
                if (all(w == vec4<f32>(0.0))) {
                    continue;
                }
                let colour = levels[at + select(k, 6u, k == 1u && v.hides)];
                if (all(w == vec4<f32>(w.x))) {
                    if (k == 0u) {
                        near_all += colour * w.x;
                        wts_all.x += w.x;
                    } else {
                        far_all += colour * w.x;
                        wts_all.y += w.x;
                    }
                } else if (k == 0u) {
                    near0 += colour * w.x;
                    near1 += colour * w.y;
                    near2 += colour * w.z;
                    near3 += colour * w.w;
                    near_w += w;
                } else {
                    far0 += colour * w.x;
                    far1 += colour * w.y;
                    far2 += colour * w.z;
                    far3 += colour * w.w;
                    far_w += w;
                }
            }
        }
    }
    let n = subs(l);
    for (var j = 0u; j < n * n; j++) {
        let o = gathered_at(l, id, j);
        var near_j = near0;
        var far_j = far0;
        if (j == 1u) {
            near_j = near1;
            far_j = far1;
        } else if (j == 2u) {
            near_j = near2;
            far_j = far2;
        } else if (j == 3u) {
            near_j = near3;
            far_j = far3;
        }
        gathered[o] = near_j + near_all;
        gathered[o + 1u] = far_j + far_all;
        gathered[o + 2u] = fill;
        // The sides left for gather_rest, in the fourth.
        gathered[o + 3u] = vec4<f32>(vec2<f32>(near_w[j], far_w[j]) + wts_all, fill_n, rest);
    }
}

// The rest of gather_level: the sides the table does not hold, added to
// what it gathered.
fn gather_rest(l: u32, id: vec3<u32>) {
    let lv = level_of(l);
    if (id.x >= lv.x || id.y >= lv.y) {
        return;
    }
    if (gathered[gathered_at(l, id, 0u) + 3u].w <= 0.0) {
        return;
    }
    let s = f32(1u << l);
    let n = subs(l);
    let nf = f32(n);
    var near0 = vec4<f32>(0.0);
    var near1 = vec4<f32>(0.0);
    var near2 = vec4<f32>(0.0);
    var near3 = vec4<f32>(0.0);
    var far0 = vec4<f32>(0.0);
    var far1 = vec4<f32>(0.0);
    var far2 = vec4<f32>(0.0);
    var far3 = vec4<f32>(0.0);
    var near_w = vec4<f32>(0.0);
    var far_w = vec4<f32>(0.0);
    var near_all = vec4<f32>(0.0);
    var far_all = vec4<f32>(0.0);
    var wts_all = vec2<f32>(0.0);
    // bokeh.rs place_corner.
    let corner = select(0.0, 0.25 * sqrt(2.0), n == 2u);
    let v = receiver(l, id);
    let base = texel_base(l);
    // None (not even its own texel) when it gathers nothing.
    let b = select(-1, i32(floor(v.bound)), v.bound > 0.0);
    let words = rest_words(l);
    for (var dy = -b; dy <= b; dy++) {
        let sy = u32(clamp(i32(id.y) - dy, 0, i32(lv.y) - 1));
        // The row's texels within the window, a bit each from x0: those
        // marked (down) when the row is within the frame and the table
        // holds the rest (no cat eye), else all.
        let x0 = i32(id.x) - b;
        let span = u32(2 * b + 1);
        var bits = select((1u << span) - 1u, 0xffffffffu, span >= 32u);
        if (p.shape.z <= 0.0 && x0 >= 0 && i32(id.x) + b < i32(lv.x)) {
            let row = rest_base(l) + sy * words;
            let w0 = u32(x0) / 32u;
            let shift = u32(x0) % 32u;
            var marks = atomicLoad(&tiles[row + w0]) >> shift;
            if (shift > 0u && w0 + 1u < words) {
                marks |= atomicLoad(&tiles[row + w0 + 1u]) << (32u - shift);
            }
            bits &= marks;
        }
        while (bits != 0u) {
            let i = countTrailingZeros(bits);
            bits &= bits - 1u;
            let dx = b - i32(i);
            let fx = f32(dx);
            let fy = f32(dy);
            if (fx * fx + fy * fy > v.bound * v.bound) {
                continue;
            }
            let sx = u32(clamp(i32(id.x) - dx, 0, i32(lv.x) - 1));
            let at = base + (sy * lv.x + sx) * TEXEL;
            let sides = levels[at + 2u];
            for (var k = 0u; k < 2u; k++) {
                let side = side_of(l, k, at, sides, v);
                if (side.f <= 0.0 || by_table(l, side, dx, dy)) {
                    continue;
                }
                let behind_k = k == 1u && v.hides;
                let rt = side.rt;
                let colour = levels[at + select(k, 6u, behind_k)];
                var lit = vec2<f32>(0.0);
                var place = vec2<f32>(0.0);
                if (!behind_k) {
                    // A bokeh few places across stays on the grid.
                    let q = clamp(0.5 * rt * nf * p.shape.y - 1.5, 0.0, 1.0);
                    let lits = levels[at + 8u];
                    let places = levels[at + 9u];
                    lit = select(lits.xy, lits.zw, k == 1u) * q;
                    place = select(places.xy, places.zw, k == 1u) * q;
                }
                var e = vec2<f32>(0.0, 0.0);
                if (rt >= SHARP) {
                    e = cat_eye_at((f32(sx) + 0.5) * s, (f32(sy) + 0.5) * s);
                }
                let signed = select(rt, -rt, k == 0u);
                var a = area(rt * nf) / (nf * nf);
                if (p.shape.z > 0.0 && rt >= SHARP) {
                    a *= eye_share(e);
                }
                let weight = side.f / a;
                // The texel's places about their middle: away from the
                // bokeh's edge one test answers for them all.
                let all_of = wholly((vec2<f32>(fx, fy) - 0.5 * (lit + place)) * nf, places_spread(corner, lit, place, nf), signed * nf, e);
                if (all_of == 0.0) {
                    continue;
                }
                if (all_of == 1.0) {
                    if (k == 0u) {
                        near_all += colour * weight;
                        wts_all.x += weight;
                    } else {
                        far_all += colour * weight;
                        wts_all.y += weight;
                    }
                    continue;
                }
                let same = all(lit == place);
                var cover = vec4<f32>(0.0);
                var shine = vec4<f32>(0.0);
                // Each place by weight, then by light (unless the same): one
                // coverage in a loop the card keeps rolled (p.counts.w is 0).
                let evals = select(2u, 1u, same) * n * n + p.counts.w;
                for (var i = 0u; i < evals; i++) {
                    let by_light = !same && (i & 1u) == 1u;
                    let j = select(i, i >> 1u, !same);
                    let u = vec2<f32>(fx, fy) + (vec2<f32>(f32(j % n), f32(j / n)) + 0.5) / nf - 0.5;
                    let c = coverage((u - select(place, lit, by_light)) * nf, signed * nf, e);
                    if (!by_light) {
                        cover[j] = c;
                    }
                    if (same || by_light) {
                        shine[j] = c;
                    }
                }
                let lit_w = shine * weight;
                if (k == 0u) {
                    near0 += colour * lit_w.x;
                    near1 += colour * lit_w.y;
                    near2 += colour * lit_w.z;
                    near3 += colour * lit_w.w;
                    near_w += cover * weight;
                } else {
                    far0 += colour * lit_w.x;
                    far1 += colour * lit_w.y;
                    far2 += colour * lit_w.z;
                    far3 += colour * lit_w.w;
                    far_w += cover * weight;
                }
            }
        }
    }
    for (var j = 0u; j < n * n; j++) {
        let o = gathered_at(l, id, j);
        var near_j = near0;
        var far_j = far0;
        if (j == 1u) {
            near_j = near1;
            far_j = far1;
        } else if (j == 2u) {
            near_j = near2;
            far_j = far2;
        } else if (j == 3u) {
            near_j = near3;
            far_j = far3;
        }
        gathered[o] += near_j + near_all;
        gathered[o + 1u] += far_j + far_all;
        gathered[o + 3u] += vec4<f32>(vec2<f32>(near_w[j], far_w[j]) + wts_all, 0.0, 0.0);
    }
}

@compute @workgroup_size(8, 8)
fn level1(@builtin(global_invocation_id) id: vec3<u32>) {
    gather_level(1u, id);
}

@compute @workgroup_size(8, 8)
fn level2(@builtin(global_invocation_id) id: vec3<u32>) {
    gather_level(2u, id);
}

@compute @workgroup_size(8, 8)
fn rest1(@builtin(global_invocation_id) id: vec3<u32>) {
    gather_rest(1u, id);
}

@compute @workgroup_size(8, 8)
fn rest2(@builtin(global_invocation_id) id: vec3<u32>) {
    gather_rest(2u, id);
}

// bokeh.rs upsample: level `l`'s gather at pixel (x, y), its grid at half
// resolution read bilinearly.
fn upsample(l: u32, x: u32, y: u32) -> array<vec4<f32>, 4> {
    let g = grid_of(l);
    let fx = (f32(x) + 0.5) / 2.0 - 0.5;
    let fy = (f32(y) + 0.5) / 2.0 - 0.5;
    let ix = floor(fx);
    let iy = floor(fy);
    let x0 = u32(clamp(i32(ix), 0, i32(g.x) - 1));
    let x1 = u32(clamp(i32(ix) + 1, 0, i32(g.x) - 1));
    let y0 = u32(clamp(i32(iy), 0, i32(g.y) - 1));
    let y1 = u32(clamp(i32(iy) + 1, 0, i32(g.y) - 1));
    let ax = fx - ix;
    let ay = fy - iy;
    let base = gathered_base(l);
    var out: array<vec4<f32>, 4>;
    for (var v = 0u; v < 4u; v++) {
        let g00 = gathered[base + (y0 * g.x + x0) * GATHERED + v];
        let g10 = gathered[base + (y0 * g.x + x1) * GATHERED + v];
        let g01 = gathered[base + (y1 * g.x + x0) * GATHERED + v];
        let g11 = gathered[base + (y1 * g.x + x1) * GATHERED + v];
        let top = g00 * (1.0 - ax) + g10 * ax;
        let bottom = g01 * (1.0 - ax) + g11 * ax;
        out[v] = top * (1.0 - ay) + bottom * ay;
    }
    return out;
}

// bokeh.rs composite.
@compute @workgroup_size(8, 8)
fn composite(@builtin(global_invocation_id) id: vec3<u32>) {
    let w = p.size.x;
    let h = p.size.y;
    if (id.x >= w || id.y >= h) {
        return;
    }
    let x = id.x;
    let y = id.y;
    let i = y * w + x;
    if (reach_in(0u, p.size.z, p.size.w, x, y, p.far.y) < SHARP) {
        out[i] = color[i];
        return;
    }
    let cp = cocs[i];
    let zp = depth[i];
    let rp = abs(cp);
    let large = rp > LEVEL;
    let hides = near_of(cp);
    let bound = reach_in(small_tiles(), p.size.z, p.size.w, x, y, LEVEL) + 1.0;
    let b = i32(floor(bound));
    var near = vec4<f32>(0.0);
    var near_w = 0.0;
    var far = vec4<f32>(0.0);
    var far_w = 0.0;
    var fill = vec4<f32>(0.0);
    var fill_n = 0.0;
    for (var dy = -b; dy <= b; dy++) {
        for (var dx = -b; dx <= b; dx++) {
            let fx = f32(dx);
            let fy = f32(dy);
            if (fx * fx + fy * fy > bound * bound) {
                continue;
            }
            let sx = u32(clamp(i32(x) - dx, 0, i32(w) - 1));
            let sy = u32(clamp(i32(y) - dy, 0, i32(h) - 1));
            let s = sy * w + sx;
            let cs = cocs[s];
            let is_near = near_of(cs);
            let spreads = spread(cs, depth[s] > zp, cp);
            let r = spreads.x;
            let layer_near = spreads.y > 0.0;
            let col = color[s];
            // What a blurred foreground hides: the rest, and what is near but
            // well behind this pixel.
            if (!is_near || cs > cp + SHARP) {
                fill += col;
                fill_n += 1.0;
            }
            // The levels gather it: a large near source; a large far one when
            // this pixel is large; anything not near when this pixel is a
            // large near one.
            var skip: bool;
            if (layer_near) {
                skip = abs(cs) > LEVEL;
            } else {
                skip = large && (hides || abs(cs) > LEVEL);
            }
            if (skip) {
                continue;
            }
            var e = vec2<f32>(0.0, 0.0);
            if (r >= SHARP) {
                e = cat_eye_offset(sx, sy);
            }
            let signed = select(r, -r, layer_near);
            let cover = coverage(vec2<f32>(fx, fy), signed, e);
            if (cover <= 0.0) {
                continue;
            }
            var a = area(r);
            if (p.shape.z > 0.0 && r >= SHARP) {
                a *= eye_share(e);
            }
            let weight = cover / a;
            if (layer_near) {
                near += col * weight;
                near_w += weight;
            } else {
                far += col * weight;
                far_w += weight;
            }
        }
    }
    for (var l = 1u; l <= 2u; l++) {
        let u = upsample(l, x, y);
        near += u[0];
        fill += u[2];
        near_w += u[3].x;
        fill_n += u[3].z;
        if (large) {
            far += u[1];
            far_w += u[3].y;
        }
    }
    // bokeh.rs resolve.
    var rest: vec4<f32>;
    if (far_w > 0.0) {
        rest = far / far_w;
    } else if (fill_n > 0.0) {
        rest = fill / fill_n;
    } else if (near_w > 0.0) {
        rest = near / near_w;
    } else {
        out[i] = color[i];
        return;
    }
    if (near_w > 0.0) {
        let a = min(near_w, 1.0);
        out[i] = near / near_w * a + rest * (1.0 - a);
    } else {
        out[i] = rest;
    }
}
