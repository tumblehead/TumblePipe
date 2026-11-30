//! Energy conservation for a surface whose material we read
//! ([`crate::composite::Material`]), as Karma shades UsdPreviewSurface,
//! MaterialX standard_surface and OpenPBR: what the specular layer reflects
//! the diffuse under it does not get.
//!
//! - **The lobe** ([`ggx`]): GGX of alpha = roughness^2 with the
//!   height-correlated Smith masking and Schlick's Fresnel ([`schlick`]),
//!   roughness held at [`MIN_ROUGHNESS`] or more (a smaller highlight would
//!   sparkle a pixel wide on a playblast).
//! - **Its directional albedo** E(mu, roughness) = F0 A + F90 B: how much of
//!   the light from every direction the lobe sends towards a viewer at
//!   mu = n.v, split by Schlick's two terms. [`table`] holds A and B on a
//!   [`MU_N`] x [`R_N`] grid, integrated once ([`build`]) by the same lobe;
//!   [`albedo`] reads it bilinearly, as `post.wgsl`'s `energy_at` does the
//!   copy the GPU gets.
//! - **The layering** (`composite::light_material`): the diffuse is the base
//!   colour x (1 - metallic) x (1 - E of the dielectric layer toward the
//!   viewer), the albedo scaling of standard_surface and OpenPBR; a metal
//!   has none and reflects its base colour. The white furnace (a uniform
//!   dome of 1) is then never above 1 for any colour, F0, roughness,
//!   metallic or angle: E + (1 - E) x a base of 1 or less.
//! - **Metals' lost light** (multiple scattering): a single GGX bounce of a
//!   white metal reflects only E_ss = A + B (0.3 to 0.6 at roughness 1);
//!   standard_surface and OpenPBR in Karma give the rest back, as if the
//!   lobe were divided by E_ss, uncoloured ([`compensation`]), and
//!   UsdPreviewSurface does not (`Material::compensate`).
//! - **Domes and the ambient reflect**: E toward the viewer times their
//!   light from the mirror direction (the irradiance map, so a rough
//!   reflection; a glossy one is blurrier than Karma's).

use std::sync::OnceLock;

/// The least roughness the lobe and [`table`] take: alpha 0.09, the old
/// Blinn highlight's tightest (exponent 255).
pub const MIN_ROUGHNESS: f32 = 0.3;
/// The table's nodes along mu = n.v (0 to 1) and roughness
/// ([`MIN_ROUGHNESS`] to 1), both evenly spaced.
pub const MU_N: usize = 32;
pub const R_N: usize = 32;
pub const TABLE_LEN: usize = MU_N * R_N;
/// Below this n.v the table's first column is integrated at it: the
/// integrand's 1 / n.v has no limit at 0.
const MU_FLOOR: f64 = 0.01;
/// Quadrature points per node (a Hammersley set).
const SAMPLES: u32 = 2048;

/// A[r][mu], B[r][mu] (roughness-major), as `post.wgsl` and `gpu.wgsl` take
/// it: the directional albedo of the lobe is F0 x A + F90 x B.
pub fn table() -> &'static [[f32; 2]] {
    static TABLE: OnceLock<Vec<[f32; 2]>> = OnceLock::new();
    TABLE.get_or_init(build)
}

/// The roughness of row `j`.
pub fn row_roughness(j: usize) -> f32 {
    MIN_ROUGHNESS + (1.0 - MIN_ROUGHNESS) * j as f32 / (R_N - 1) as f32
}

/// Integrates every node: E(mu) = the mean over half-vectors drawn from
/// D(h) (n.h) of G2 (v.h) / (n.v n.h), each split by Schlick's weights
/// (1 - (1 - v.h)^5 to A, (1 - v.h)^5 to B), in f64.
fn build() -> Vec<[f32; 2]> {
    let mut out = vec![[0.0f32; 2]; TABLE_LEN];
    for j in 0..R_N {
        let r = row_roughness(j) as f64;
        let a = r * r;
        let a2 = a * a;
        for i in 0..MU_N {
            let mu = (i as f64 / (MU_N - 1) as f64).max(MU_FLOOR);
            let v = [(1.0 - mu * mu).sqrt(), 0.0, mu];
            let (mut sa, mut sb) = (0.0f64, 0.0f64);
            for k in 0..SAMPLES {
                let u1 = (k as f64 + 0.5) / SAMPLES as f64;
                let u2 = (k.reverse_bits() as f64) / 4_294_967_296.0;
                let ct = ((1.0 - u1) / (1.0 + (a2 - 1.0) * u1)).sqrt();
                let st = (1.0 - ct * ct).max(0.0).sqrt();
                let phi = 2.0 * std::f64::consts::PI * u2;
                let h = [st * phi.cos(), st * phi.sin(), ct];
                let vh = h[0] * v[0] + h[2] * v[2];
                let nl = 2.0 * vh * h[2] - v[2];
                if nl <= 0.0 || vh <= 0.0 {
                    continue;
                }
                let g = 1.0 / (1.0 + lambda64(nl, a2) + lambda64(mu, a2));
                let w = g * vh / (mu * ct);
                let fc = (1.0 - vh).powi(5);
                sa += w * (1.0 - fc);
                sb += w * fc;
            }
            out[j * MU_N + i] = [(sa / SAMPLES as f64) as f32, (sb / SAMPLES as f64) as f32];
        }
    }
    out
}

fn lambda64(mu: f64, a2: f64) -> f64 {
    0.5 * ((1.0 + a2 * (1.0 / (mu * mu) - 1.0)).sqrt() - 1.0)
}

/// A and B at `mu` (n.v) and roughness `r`, bilinear between the nodes;
/// both clamped into the table.
pub fn albedo(mu: f32, r: f32) -> (f32, f32) {
    let t = table();
    let x = mu.clamp(0.0, 1.0) * (MU_N - 1) as f32;
    let y = ((r - MIN_ROUGHNESS) / (1.0 - MIN_ROUGHNESS)).clamp(0.0, 1.0) * (R_N - 1) as f32;
    let (i0, j0) = ((x as usize).min(MU_N - 2), (y as usize).min(R_N - 2));
    let (tx, ty) = (x - i0 as f32, y - j0 as f32);
    let at = |i: usize, j: usize| t[j * MU_N + i];
    let mix = |a: [f32; 2], b: [f32; 2], s: f32| [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s];
    let lo = mix(at(i0, j0), at(i0 + 1, j0), tx);
    let hi = mix(at(i0, j0 + 1), at(i0 + 1, j0 + 1), tx);
    let e = mix(lo, hi, ty);
    (e[0], e[1])
}

/// The lobe's roughness: `r` held to [`MIN_ROUGHNESS`] and 1.
pub fn lobe_roughness(r: f32) -> f32 {
    if r.is_finite() {
        r.clamp(MIN_ROUGHNESS, 1.0)
    } else {
        MIN_ROUGHNESS
    }
}

/// Smith's Lambda for GGX of alpha^2 `a2` at cosine `mu` (held off 0).
fn lambda(mu: f32, a2: f32) -> f32 {
    let mu = mu.max(1e-4);
    0.5 * ((1.0 + a2 * (1.0 / (mu * mu) - 1.0)).sqrt() - 1.0)
}

/// The GGX lobe without its Fresnel, as a lamp's highlight takes it: per
/// unit of the light the lamp gives at normal incidence, pi x D(h) x G2(l, v)
/// / (4 n.v) (the BRDF's 1 / n.l and the lamp's n.l cancel). `nl`, `nv`,
/// `nh` the cosines, `r` the lobe's roughness ([`lobe_roughness`]).
pub fn ggx(nl: f32, nv: f32, nh: f32, r: f32) -> f32 {
    let a = r * r;
    let a2 = a * a;
    let nh = nh.clamp(0.0, 1.0);
    let d = nh * nh * (a2 - 1.0) + 1.0;
    let g = 1.0 / (1.0 + lambda(nl, a2) + lambda(nv, a2));
    a2 / (d * d) * g / (4.0 * nv.max(1e-4))
}

/// Schlick's Fresnel at cosine `c` between F0 and F90.
pub fn schlick(f0: f32, f90: f32, c: f32) -> f32 {
    let m = 1.0 - c.clamp(0.0, 1.0);
    let m2 = m * m;
    f0 + (f90 - f0) * (m2 * m2 * m)
}

/// The reflectance at grazing a surface of reflectance `f0` at normal
/// incidence reaches: 1 from an F0 of 0.02 up, less below, so a surface
/// that reflects nothing head-on reflects nothing at all.
pub fn f90(f0: f32) -> f32 {
    (50.0 * f0).clamp(0.0, 1.0)
}

/// What a metal's lobe is scaled by to give back what a single bounce
/// loses: 1 / E_ss (E_ss = A + B, a white metal's albedo); 1 without
/// `compensate`.
pub fn compensation(a: f32, b: f32, compensate: bool) -> f32 {
    if !compensate {
        return 1.0;
    }
    1.0 / (a + b).max(1e-3)
}
