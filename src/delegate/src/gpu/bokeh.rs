//! The bokeh kernel on the card (`bokeh.wgsl`, TP #135): the finished
//! picture's colour and depth buffers in, the blurred colour out, as
//! [`crate::bokeh::blur`] makes it on the CPU. Radii and tiles, the levels'
//! texels, the levels' gathers, then the full-resolution composite: four
//! passes, one submission.

use super::bytes;
use crate::bokeh::{self, Focus, Shape};
use crate::raster::Frame;
use std::time::Instant;

/// `bokeh.wgsl`'s coverage table's entries (its lut_size): per level, side,
/// radius step and offset in the window's reach.
const LUT_ENTRIES: usize = 2 * 65 * 21 * 21 + 2 * 97 * 29 * 29;

/// `bokeh.wgsl`'s `Params`, as vec4s (u32 fields as their bits).
type Params = [[f32; 4]; 17];

/// The pipelines, and the last frame's buffers while the size holds.
pub(super) struct Bokeh {
    layout: wgpu::BindGroupLayout,
    /// The coverage table (`bokeh.wgsl` lut_build), its pipeline, and the
    /// aperture it holds.
    covers: wgpu::Buffer,
    lut_build: wgpu::ComputePipeline,
    covers_for: Option<bokeh::Aperture>,
    /// Pass by pass: the radii; the levels' texels; their gathers, from the
    /// coverage table then the rest; the composite.
    passes: [Vec<wgpu::ComputePipeline>; 5],
    buffers: Option<Buffers>,
}

struct Buffers {
    size: (usize, usize),
    params: wgpu::Buffer,
    cocs: wgpu::Buffer,
    tiles: wgpu::Buffer,
    table: wgpu::Buffer,
    out: wgpu::Buffer,
    levels: wgpu::Buffer,
    gathered: wgpu::Buffer,
}

/// Level `l`'s texels across and down, tiles across and down.
fn level(w: usize, h: usize, l: u32) -> [usize; 4] {
    let (lw, lh) = bokeh::level_size(w, h, l);
    let (tx, ty) = bokeh::tiles(lw, lh);
    [lw, lh, tx, ty]
}

fn params(w: usize, h: usize, focus: &Focus, shape: &Shape) -> Params {
    let (tx, ty) = bokeh::tiles(w, h);
    let u = |v: usize| f32::from_bits(v as u32);
    let mut p: Params = [[0.0; 4]; 17];
    p[0] = [u(w), u(h), u(tx), u(ty)];
    p[1] = [u(shape.normals.len()), u(bokeh::TABLE_LEN), shape.stretch, 0.0];
    p[2] = [focus.p22, focus.p32, focus.p23, focus.p33];
    p[3] = [focus.p11, focus.p15, focus.rk, focus.focus];
    p[4] = [focus.far, bokeh::MAX_COC_PX, shape.far_area, bokeh::TABLE_STEP];
    p[5] = shape.m;
    p[6] = [shape.h, shape.aa, shape.cat_eye, shape.slope];
    for (k, n) in shape.normals.iter().enumerate() {
        p[7 + k / 2][(k % 2) * 2] = n[0];
        p[7 + k / 2][(k % 2) * 2 + 1] = n[1];
    }
    for l in 1..=2u32 {
        p[14 + l as usize] = level(w, h, l).map(u);
    }
    p
}

impl Bokeh {
    pub(super) fn new(device: &wgpu::Device) -> Bokeh {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let read = wgpu::BufferBindingType::Storage { read_only: true };
        let write = wgpu::BufferBindingType::Storage { read_only: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bokeh"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, read),
                entry(2, read),
                entry(3, write),
                entry(4, write),
                entry(5, read),
                entry(6, write),
                entry(7, write),
                entry(8, write),
                entry(9, write),
            ],
        });
        // Without the counter wgpu puts in every loop (against a loop that
        // never ends), which costs the windows' loops (the texels' pass took
        // 1.9 ms with it at 1080p, 0.8 without).
        let mut checks = wgpu::ShaderRuntimeChecks::checked();
        checks.force_loop_bounding = false;
        // SAFETY: force_loop_bounding off asks that no loop in the shader
        // runs forever. Every loop in bokeh.wgsl counts up to a bound fixed
        // before it starts: the window's reach (at most the largest radius
        // and 2, from the tiles), a texel's pixels, the polygon's sides, the
        // places of a texel, or a table's size.
        let shader = unsafe {
            device.create_shader_module_trusted(
                wgpu::ShaderModuleDescriptor {
                    label: Some("bokeh"),
                    source: wgpu::ShaderSource::Wgsl(include_str!("../bokeh.wgsl").into()),
                },
                checks,
            )
        };
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bokeh"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |name| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let passes = [
            vec![pipeline("coc")],
            vec![pipeline("down1"), pipeline("down2")],
            vec![pipeline("level1"), pipeline("level2")],
            vec![pipeline("rest1"), pipeline("rest2")],
            vec![pipeline("composite")],
        ];
        let covers = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bokeh coverage table"),
            size: (LUT_ENTRIES * 16) as u64,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        Bokeh { passes, layout, covers, lut_build: pipeline("lut_build"), covers_for: None, buffers: None }
    }

    fn buffers(&mut self, device: &wgpu::Device, w: usize, h: usize) -> &Buffers {
        if self.buffers.as_ref().is_none_or(|b| b.size != (w, h)) {
            let (tx, ty) = bokeh::tiles(w, h);
            let (l1, l2) = (level(w, h, 1), level(w, h, 2));
            let texels = l1[0] * l1[1] + l2[0] * l2[1];
            let buffer = |label, size: usize, usage| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: size.max(16) as u64,
                    usage,
                    mapped_at_creation: false,
                })
            };
            let storage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
            self.buffers = Some(Buffers {
                size: (w, h),
                params: buffer("bokeh params", std::mem::size_of::<Params>(), wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST),
                cocs: buffer("bokeh radii", w * h * 4, storage),
                // The tiles' largest radii, then each level's rest marks (a
                // bit a texel, rows of 32-bit words).
                tiles: buffer(
                    "bokeh tiles",
                    (2 * tx * ty + l1[2] * l1[3] + l2[2] * l2[3] + l1[0].div_ceil(32) * l1[1] + l2[0].div_ceil(32) * l2[1]) * 4,
                    storage,
                ),
                table: buffer("bokeh table", (bokeh::TABLE_LEN + bokeh::EYE_N * bokeh::EYE_N) * 4, storage),
                out: buffer("bokeh colour", w * h * 16, storage | wgpu::BufferUsages::COPY_SRC),
                levels: buffer("bokeh levels", texels * bokeh::TEXEL_V4 * 16, storage),
                // Each level's gather at its texels' places (bokeh::subs).
                gathered: buffer(
                    "bokeh level gathers",
                    (1..=2u32)
                        .map(|l| {
                            let v = level(w, h, l);
                            v[0] * v[1] * bokeh::subs(l).pow(2)
                        })
                        .sum::<usize>()
                        * bokeh::GATHERED_V4
                        * 16,
                    storage,
                ),
            });
        }
        self.buffers.as_ref().expect("made above")
    }

    /// The kernel over `color` and `depth` (a `frame`-sized picture on the
    /// card) when the frame asks for it, into [`Bokeh::out`]: whether it ran
    /// (else the picture stands).
    pub(super) fn run(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &Frame,
        color: &wgpu::Buffer,
        depth: &wgpu::Buffer,
    ) -> Result<bool, String> {
        let Some(b) = frame.blur.bokeh else { return Ok(false) };
        let timing = std::env::var_os("TH_PLAYBLAST_TIMING").is_some();
        let wait = || device.poll(wgpu::PollType::wait_indefinitely()).map(|_| ()).map_err(|e| e.to_string());
        if timing {
            // The picture's own drawing finished first: the kernel's time alone.
            wait()?;
        }
        let started = Instant::now();
        let (w, h) = (frame.width, frame.height);
        let shape = bokeh::shape_of(&b.aperture);
        let p = params(w, h, &Focus::new(frame, &b.lens), &shape);
        self.buffers(device, w, h);
        let (layout, passes) = (&self.layout, &self.passes);
        let buffers = self.buffers.as_ref().expect("made above");
        queue.write_buffer(&buffers.params, 0, bytes(&p[..]));
        queue.write_buffer(&buffers.table, 0, bytes(&shape.table[..]));
        queue.write_buffer(&buffers.table, (bokeh::TABLE_LEN * 4) as u64, bytes(&shape.eye[..]));
        fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry { binding, resource: buffer.as_entire_binding() }
        }
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bokeh"),
            layout,
            entries: &[
                entry(0, &buffers.params),
                entry(1, color),
                entry(2, depth),
                entry(3, &buffers.cocs),
                entry(4, &buffers.tiles),
                entry(5, &buffers.table),
                entry(6, &buffers.out),
                entry(7, &buffers.levels),
                entry(8, &buffers.gathered),
                entry(9, &self.covers),
            ],
        });
        let groups = |w: usize, h: usize| ((w as u32).div_ceil(8), (h as u32).div_ceil(8));
        let (l1, l2) = (level(w, h, 1), level(w, h, 2));
        let (tx, ty) = bokeh::tiles(w, h);
        let sizes = [
            vec![(tx as u32, ty as u32)],
            vec![groups(l1[0], l1[1]), groups(l2[0], l2[1])],
            vec![groups(l1[0], l1[1]), groups(l2[0], l2[1])],
            vec![groups(l1[0], l1[1]), groups(l2[0], l2[1])],
            vec![groups(w, h)],
        ];
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.clear_buffer(&buffers.tiles, 0, None);
        if self.covers_for != Some(b.aperture) {
            // The aperture's coverage table, before anything reads it.
            let mut pass =
                encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("bokeh coverage table"), timestamp_writes: None });
            pass.set_bind_group(0, &bind, &[]);
            pass.set_pipeline(&self.lut_build);
            pass.dispatch_workgroups((LUT_ENTRIES as u32).div_ceil(64), 1, 1);
            drop(pass);
            self.covers_for = Some(b.aperture);
        }
        // Timed, each pass is its own submission, waited for.
        let mut steps = Vec::new();
        for (k, pipelines) in passes.iter().enumerate() {
            // A pass each: every step reads what the one before wrote.
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("bokeh"), timestamp_writes: None });
            pass.set_bind_group(0, &bind, &[]);
            for (pipeline, g) in pipelines.iter().zip(&sizes[k]) {
                pass.set_pipeline(pipeline);
                pass.dispatch_workgroups(g.0, g.1, 1);
            }
            drop(pass);
            if timing {
                let step = Instant::now();
                queue.submit([std::mem::replace(&mut encoder, device.create_command_encoder(&Default::default())).finish()]);
                wait()?;
                steps.push(step.elapsed().as_secs_f64() * 1000.0);
            }
        }
        queue.submit([encoder.finish()]);
        if timing {
            wait()?;
            // The levels' gathers, the coverage table's and the rest's, as one.
            let [radii, texels, table, rest, composite] = steps[..] else { unreachable!("a time a pass") };
            eprintln!(
                "hdThPlayblast: bokeh depth of field (GPU) {:.1} ms (radii, levels, level gathers, composite: {radii:.1}, {texels:.1}, {:.1}, {composite:.1} ms; the gathers' rest {rest:.1} ms)",
                started.elapsed().as_secs_f64() * 1000.0,
                table + rest,
            );
        }
        Ok(true)
    }

    /// The blurred colour the last [`Bokeh::run`] made.
    pub(super) fn out(&self) -> Option<&wgpu::Buffer> {
        self.buffers.as_ref().map(|b| &b.out)
    }
}

#[cfg(test)]
mod tests {
    use crate::blur::Blur;
    use crate::bokeh::scenes::*;
    use crate::bokeh::{self, Aperture};
    use crate::gpu::Gpu;
    use crate::raster::Frame;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

        /// The card blurs as the CPU does: layered pictures (a far
        /// textured wall, a sharp subject, a blurred foreground, sky), any
        /// aperture, to within rounding.
        #[test]
        fn the_card_blurs_as_the_cpu(
            seed in any::<u64>(), w in 24usize..96, h in 24usize..80,
            blades in prop::sample::select(vec![0u32, 3, 5, 6, 9]), rotation in -180.0f32..180.0,
            anisotropy in -0.6f32..0.6, cat_eye in prop::sample::select(vec![0.0f32, 0.7]), c in 2.0f64..30.0,
        ) {
            let paint = noise(seed);
            let depth = |x: usize, y: usize| match (x * 5 / w, y * 4 / h) {
                (0, _) => window(2.5),
                (1, 0) => 1.0,
                (2, _) | (3, 1) => window(5.0),
                _ => window(30.0),
            };
            let image = picture(w, h, &paint, depth);
            let lens = lens_for(h, 5.0, 30.0, c);
            let bokeh = bokeh::Bokeh { lens, aperture: Aperture::new(blades, rotation, anisotropy, cat_eye) };
            let frame = Frame { blur: Blur { bokeh: Some(bokeh), ..Blur::OFF }, ..crate::fixtures::plain_frame(w, h) };
            let cpu = bokeh::apply(&frame, Image { color: image.color.clone(), depth: image.depth.clone(), ids: Vec::new() });
            let gpu = Gpu::bokeh_only(&frame, &image).unwrap_or_else(|e| panic!("GPU bokeh failed: {e}"));
            prop_assert_eq!(&gpu.depth, &image.depth);
            let mut worst = 0.0f32;
            for (a, b) in cpu.color.iter().zip(&gpu.color) {
                for i in 0..4 {
                    worst = worst.max((a[i] - b[i]).abs() / a[i].abs().max(1.0));
                }
            }
            prop_assert!(worst < 2e-3, "worst relative difference {}", worst);
        }
    }

    /// Without the kernel the card hands the picture back bit for bit.
    #[test]
    fn without_the_kernel_the_card_leaves_the_picture() {
        let (w, h) = (40, 30);
        let image = picture(w, h, noise(7), |x, _| window(if x < 20 { 2.0 } else { 30.0 }));
        let frame = crate::fixtures::plain_frame(w, h);
        let gpu = Gpu::bokeh_only(&frame, &image).unwrap_or_else(|e| panic!("GPU failed: {e}"));
        assert_eq!(gpu.color, image.color);
    }

    use crate::raster::Image;
}
