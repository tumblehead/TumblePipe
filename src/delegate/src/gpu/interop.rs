//! Frames handed to another Vulkan device on the same GPU without a CPU
//! readback (TP #133): Houdini's viewer (the thTumbleViewHook scene hook)
//! allocates an exportable buffer on its own device, the core imports its
//! memory here (VK_KHR_external_memory_win32, an opaque Win32 handle) and
//! each frame copies its finished colour and depth into it on the GPU. The
//! viewer's composite shader reads it as a storage buffer.
//!
//! The buffer holds a frame as [`Layout`] says: `width * height` linear
//! RGBA floats (premultiplied, row 0 at the top), then as many window depths
//! (0 near, 1 far or nothing drawn, through the frame's own projection).
//!
//! Synchronisation is the CPU's: [`render`] returns once the copy has
//! finished on the core's queue, so whatever the viewer records after it
//! reads the finished frame. The viewer keeps the buffer unchanged until
//! its own commands that read it have run (it alternates between two).

use super::{gpu, Cache, Gpu, Stats};
use crate::raster::{Frame, Mesh};
use ash::vk;
use std::time::Instant;
use wgpu::hal::api::Vulkan;

/// Where a `width x height` frame lies in a shared buffer, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub color_offset: u64,
    pub color_bytes: u64,
    pub depth_offset: u64,
    pub depth_bytes: u64,
    /// The picking ids (when asked for): per texel the view and instance
    /// its first sample sees (two i32, -1 -1 for none), rows `ids_row`
    /// bytes apart (a texture copy's row alignment).
    pub ids_offset: u64,
    pub ids_row: u64,
    pub ids_bytes: u64,
    /// One u32 per view the viewer writes itself (its selection flags):
    /// [`MAX_FLAGS`] of them.
    pub flags_offset: u64,
    pub flags_bytes: u64,
    /// One u32 per drawn mesh (the first of an id): the view it came from,
    /// so a flag is `flags[map[id.x]]` (`u32::MAX` for none). Written with
    /// the ids.
    pub map_offset: u64,
    pub map_bytes: u64,
}

/// The views a shared buffer has flags for.
pub const MAX_FLAGS: u64 = 65536;

/// `v` rounded up to a multiple of `a`.
fn align(v: u64, a: u64) -> u64 {
    v.div_ceil(a) * a
}

impl Layout {
    /// Colour first, the depths right after it (16 bytes a texel, so the
    /// depths start aligned for any storage buffer offset), then the ids
    /// and the flags, each at a texture copy's alignment (256).
    pub fn of(width: u32, height: u32) -> Layout {
        let texels = width as u64 * height as u64;
        let copy = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as u64;
        let ids_offset = align(texels * 20, copy);
        let ids_row = align(width as u64 * 8, copy);
        let ids_bytes = ids_row * height as u64;
        Layout {
            color_offset: 0,
            color_bytes: texels * 16,
            depth_offset: texels * 16,
            depth_bytes: texels * 4,
            ids_offset,
            ids_row,
            ids_bytes,
            flags_offset: ids_offset + ids_bytes,
            flags_bytes: MAX_FLAGS * 4,
            map_offset: ids_offset + ids_bytes + MAX_FLAGS * 4,
            map_bytes: MAX_FLAGS * 4,
        }
    }

    /// The bytes the frame needs.
    pub fn bytes(&self) -> u64 {
        self.map_offset + self.map_bytes
    }
}

/// An imported buffer, freed with the core's device when dropped.
pub struct Shared {
    buffer: wgpu::Buffer,
    size: u64,
}

/// Whether two devices are the same GPU: Vulkan's device UUIDs (16 bytes,
/// VkPhysicalDeviceIDProperties::deviceUUID) agree and are not all zero
/// (a driver that does not say).
pub fn same_device(a: &[u8; 16], b: &[u8; 16]) -> bool {
    a == b && a.iter().any(|&x| x != 0)
}

/// The core's GPU's device UUID, when it draws through Vulkan.
pub fn device_uuid() -> Result<[u8; 16], String> {
    let gpu = gpu()?;
    // SAFETY: the raw handles are only read; the device outlives the call.
    unsafe {
        let hal = gpu.device.as_hal::<Vulkan>().ok_or("the core's GPU does not draw through Vulkan")?;
        let instance = hal.shared_instance().raw_instance();
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        instance.get_physical_device_properties2(hal.raw_physical_device(), &mut props);
        Ok(id.device_uuid)
    }
}

/// Import `allocation_size` bytes of device memory another device exported
/// as the opaque Win32 `handle`, a buffer of `size` bytes bound at `offset`
/// in it. The handle stays the exporter's (Vulkan does not take an opaque
/// Win32 handle's ownership on import). `uuid` is the exporter's device:
/// another GPU is refused.
///
/// # Safety
/// `handle` must be a live opaque Win32 memory handle of `allocation_size`
/// bytes, `offset + size` within it, valid until the returned [`Shared`] is
/// dropped; `dedicated` must say whether the exporter allocated it for one
/// resource.
pub unsafe fn import(
    handle: *mut std::ffi::c_void,
    allocation_size: u64,
    offset: u64,
    size: u64,
    dedicated: bool,
    uuid: &[u8; 16],
) -> Result<Shared, String> {
    if handle.is_null() || size == 0 || offset + size > allocation_size {
        return Err("an empty handle, or a buffer outside its memory".into());
    }
    if !same_device(&device_uuid()?, uuid) {
        return Err("the viewer draws on another GPU".into());
    }
    let gpu = gpu()?;
    let handle_type = vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32;
    // SAFETY: the caller's contract; every object made here is either
    // handed to wgpu (which frees the buffer and the memory with it) or
    // freed on the way out.
    let raw = unsafe {
        let hal = gpu.device.as_hal::<Vulkan>().ok_or("the core's GPU does not draw through Vulkan")?;
        let device = hal.raw_device();
        let mut external = vk::ExternalMemoryBufferCreateInfo::default().handle_types(handle_type);
        let info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(vk::BufferUsageFlags::TRANSFER_DST | vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::STORAGE_BUFFER)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .push_next(&mut external);
        let buffer = device.create_buffer(&info, None).map_err(|e| format!("vkCreateBuffer: {e}"))?;
        let needs = device.get_buffer_memory_requirements(buffer);
        let instance = hal.shared_instance().raw_instance();
        let memory_props = instance.get_physical_device_memory_properties(hal.raw_physical_device());
        let Some(type_index) = memory_type(&memory_props, needs.memory_type_bits) else {
            device.destroy_buffer(buffer, None);
            return Err("no device-local memory type for the shared buffer".into());
        };
        let mut import = vk::ImportMemoryWin32HandleInfoKHR::default().handle_type(handle_type).handle(handle as isize);
        let mut dedicated_info = vk::MemoryDedicatedAllocateInfo::default().buffer(buffer);
        if dedicated {
            import.p_next = (&mut dedicated_info as *mut vk::MemoryDedicatedAllocateInfo).cast();
        }
        let allocate =
            vk::MemoryAllocateInfo::default().allocation_size(allocation_size).memory_type_index(type_index).push_next(&mut import);
        let memory = match device.allocate_memory(&allocate, None) {
            Ok(m) => m,
            Err(e) => {
                device.destroy_buffer(buffer, None);
                return Err(format!("importing the viewer's memory: {e}"));
            }
        };
        if let Err(e) = device.bind_buffer_memory(buffer, memory, offset) {
            device.destroy_buffer(buffer, None);
            device.free_memory(memory, None);
            return Err(format!("vkBindBufferMemory: {e}"));
        }
        wgpu::hal::vulkan::Buffer::from_raw_managed(buffer, memory, offset, size)
    };
    let desc = wgpu::BufferDescriptor {
        label: Some("shared with the viewer"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    };
    // SAFETY: `raw` was made on this device with the usages `desc` says.
    let buffer = unsafe { gpu.device.create_buffer_from_hal::<Vulkan>(raw, &desc) };
    Ok(Shared { buffer, size })
}

/// The first device-local memory type among `bits`.
fn memory_type(props: &vk::PhysicalDeviceMemoryProperties, bits: u32) -> Option<u32> {
    (0..props.memory_type_count)
        .find(|&i| bits & (1 << i) != 0 && props.memory_types[i as usize].property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL))
}

/// What a shared frame cost, for TH_PLAYBLAST_TIMING.
#[derive(Default, Debug)]
pub struct Timing {
    pub stats: Stats,
    /// The copy into the shared buffer, submitted and finished.
    pub copy: std::time::Duration,
}

/// Render `meshes` as [`super::render`] does, the finished colour and depth
/// copied into `shared` ([`Layout`]) on the GPU instead of read back.
/// `map` (the view each mesh came from): the picking ids and that map are
/// copied too. Blurred frames are not drawn this way (an error: the caller
/// reads back).
pub fn render(frame: &Frame, meshes: &[Mesh], cache: Option<&Cache>, shared: &Shared, map: Option<&[u32]>) -> Result<Timing, String> {
    if crate::blur::active(frame, meshes) {
        return Err("a blurred frame".into());
    }
    let layout = Layout::of(frame.width as u32, frame.height as u32);
    if layout.bytes() > shared.size {
        return Err(format!("the shared buffer holds {} bytes, the frame needs {}", shared.size, layout.bytes()));
    }
    gpu()?.scoped(frame, |gpu: &mut Gpu| {
        let plan = crate::shadow::Plan::new(frame, meshes);
        gpu.prepare_shadows(plan.as_ref());
        let stats = gpu.draw(frame, meshes, cache, None, map.is_some(), true)?;
        let started = Instant::now();
        let targets = gpu.targets.as_ref().ok_or("no targets")?;
        let ran = gpu.bokeh.run(&gpu.device, &gpu.queue, frame, &targets.color, &targets.depth)?;
        let targets = gpu.targets.as_ref().ok_or("no targets")?;
        let color = if ran { gpu.bokeh.out().ok_or("no bokeh buffers")? } else { &targets.color };
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(color, 0, &shared.buffer, layout.color_offset, layout.color_bytes);
        encoder.copy_buffer_to_buffer(&targets.depth, 0, &shared.buffer, layout.depth_offset, layout.depth_bytes);
        if let Some(map) = map {
            let (w, h) = (frame.width as u32, frame.height as u32);
            encoder.copy_texture_to_buffer(
                targets.ids.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &shared.buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: layout.ids_offset,
                        bytes_per_row: Some(layout.ids_row as u32),
                        rows_per_image: Some(h),
                    },
                },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
            let entries = map.len().min(MAX_FLAGS as usize);
            if entries > 0 {
                gpu.queue.write_buffer(&shared.buffer, layout.map_offset, super::bytes(&map[..entries]));
            }
        }
        gpu.queue.submit([encoder.finish()]);
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        Ok(Timing { stats, copy: started.elapsed() })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// The colour and the depths sit one after the other, each the
        /// frame's texels at 16 and 4 bytes, the depths 16-byte aligned.
        #[test]
        fn a_frame_lies_colour_then_depth(w in 1u32..8192, h in 1u32..8192) {
            let l = Layout::of(w, h);
            let texels = w as u64 * h as u64;
            prop_assert_eq!(l.color_offset, 0);
            prop_assert_eq!(l.color_bytes, texels * 16);
            prop_assert_eq!(l.depth_offset, l.color_offset + l.color_bytes);
            prop_assert_eq!(l.depth_offset % 16, 0);
            prop_assert_eq!(l.depth_bytes, texels * 4);
            // The ids after the depths, each row a texture copy's stride.
            let copy = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as u64;
            prop_assert!(l.ids_offset >= l.depth_offset + l.depth_bytes);
            prop_assert_eq!(l.ids_offset % copy, 0);
            prop_assert!(l.ids_offset < l.depth_offset + l.depth_bytes + copy);
            prop_assert_eq!(l.ids_row % copy, 0);
            prop_assert!(l.ids_row >= w as u64 * 8 && l.ids_row < w as u64 * 8 + copy);
            prop_assert_eq!(l.ids_bytes, l.ids_row * h as u64);
            // Then the flags and the map, one u32 each a view, none overlapping.
            prop_assert_eq!(l.flags_offset, l.ids_offset + l.ids_bytes);
            prop_assert_eq!(l.flags_bytes, MAX_FLAGS * 4);
            prop_assert_eq!(l.map_offset, l.flags_offset + l.flags_bytes);
            prop_assert_eq!(l.map_bytes, MAX_FLAGS * 4);
            prop_assert_eq!(l.map_offset % 4, 0);
            prop_assert_eq!(l.bytes(), l.map_offset + l.map_bytes);
        }

        /// Two devices are one GPU only when their UUIDs agree, and a UUID
        /// of zeros (a driver that does not say) matches nothing.
        #[test]
        fn devices_match_by_a_real_uuid(a: [u8; 16], b: [u8; 16]) {
            prop_assert_eq!(same_device(&a, &b), a == b && a != [0; 16]);
            prop_assert!(same_device(&a, &a) || a == [0; 16]);
            prop_assert!(!same_device(&[0; 16], &[0; 16]));
        }
    }

    /// The core's GPU names itself when it draws through Vulkan (what the
    /// viewer's UUID is held against); skipped without a Vulkan GPU.
    #[test]
    fn a_device_uuid_is_read_when_the_core_draws_through_vulkan() {
        match device_uuid() {
            Ok(uuid) => assert!(uuid.iter().any(|&x| x != 0), "a Vulkan driver names its device"),
            Err(e) => eprintln!("skipped: {e}"),
        }
    }
}
