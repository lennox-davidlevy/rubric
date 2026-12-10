//! Chromium's shared frames, copied on the GPU into dmabufs the app owns before Rune sees them.
//!
//! Chromium writes its next frame into a buffer as soon as `on_accelerated_paint` returns, while
//! Rune may still be sampling it, and Rune has no mode that copies a dmabuf and lets it go. So
//! this keeps its own Vulkan device on the GPU Rune draws on, imports each Chromium buffer once
//! (cached by its inode), and per frame copies it into one of three exportable images Rune is
//! not holding, waiting on its own fence before returning to Chromium. That wait never depends
//! on Rune's thread. With no free image the frame is dropped, never waited for.

use std::collections::HashMap;
use std::os::fd::{FromRawFd, OwnedFd, RawFd};
use std::sync::Arc;

use ash::vk;
use rune::native_surface::linux::{DRM_FORMAT_ABGR8888, DRM_FORMAT_ARGB8888, DmabufBuffer, DmabufPlane};

use super::pool::{Pool, Release, SLOTS};


/// One plane of a Chromium frame, valid for the paint callback only.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub fd: RawFd,
    pub offset: u32,
    pub stride: u32,
}

/// A Chromium frame: its planes, DRM format and modifier, and size in pixels.
#[derive(Debug)]
pub struct Shared {
    pub planes: Vec<Plane>,
    pub fourcc: u32,
    pub modifier: u64,
    pub size: [u32; 2],
}

fn vk_format(fourcc: u32) -> Option<vk::Format> {
    match fourcc {
        DRM_FORMAT_ARGB8888 => Some(vk::Format::B8G8R8A8_UNORM),
        DRM_FORMAT_ABGR8888 => Some(vk::Format::R8G8B8A8_UNORM),
        _ => None,
    }
}

const PLANE_ASPECTS: [vk::ImageAspectFlags; 4] = [
    vk::ImageAspectFlags::MEMORY_PLANE_0_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_1_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_2_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_3_EXT,
];

/// How long a copy may take on the GPU before the frame is given up.
const COPY_TIMEOUT_NS: u64 = 250_000_000;

/// A Chromium buffer imported as a copy source.
struct Imported {
    image: vk::Image,
    memory: vk::DeviceMemory,
    size: [u32; 2],
    modifier: u64,
}

/// One of the app's own frame buffers: the image Chromium's frames are copied into, and the same
/// memory as a dmabuf for Rune, wrapped once so Rune's import cache hits every frame.
struct Slot {
    image: vk::Image,
    memory: vk::DeviceMemory,
    buffer: Arc<DmabufBuffer>,
}

/// What one surface (the page, or an open `<select>`) is copied through: Chromium's buffers
/// imported so far, and the app's own slots for the current format and size.
#[derive(Default)]
struct Target {
    imports: HashMap<(u64, u64), Imported>,
    slots: Vec<Slot>,
    slots_for: Option<(u32, [u32; 2])>,
    pool: Pool,
}

/// The surfaces frames are copied for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    View = 0,
    Popup = 1,
}

pub struct Frames {
    _entry: ash::Entry,
    instance: ash::Instance,
    physical: vk::PhysicalDevice,
    device: ash::Device,
    queue: vk::Queue,
    qfi: u32,
    ext_fd: ash::khr::external_memory_fd::Device,
    command_pool: vk::CommandPool,
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    targets: [Target; 2],
}

// SAFETY: every Vulkan handle here is used by one thread at a time (`Frames` sits behind a
// mutex, and the command pool, buffer and fence are this struct's own).
unsafe impl Send for Frames {}

fn err(what: &str) -> impl Fn(vk::Result) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// The render node's minor number: `/dev/dri/renderD128` → 128.
pub fn render_minor(node: &str) -> Option<i64> {
    node.rsplit('/').next()?.strip_prefix("renderD")?.parse().ok()
}

impl Frames {
    /// A Vulkan device on the GPU of `render_node` (Rune's `import_target`).
    pub fn new(render_node: &str) -> Result<Self, String> {
        let minor = render_minor(render_node).ok_or_else(|| format!("not a render node: {render_node}"))?;
        // SAFETY: loads the system's Vulkan loader; nothing else holds it.
        let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("no Vulkan loader: {e}"))?;
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_2);
        let instance_info = vk::InstanceCreateInfo::default().application_info(&app);
        // SAFETY: a plain instance with no layers or extensions.
        let instance = unsafe { entry.create_instance(&instance_info, None) }.map_err(err("vkCreateInstance"))?;
        match Self::on_instance(entry.clone(), instance.clone(), minor) {
            Ok(f) => Ok(f),
            Err(e) => {
                // SAFETY: nothing made on the instance is alive.
                unsafe { instance.destroy_instance(None) };
                Err(e)
            }
        }
    }

    fn on_instance(entry: ash::Entry, instance: ash::Instance, minor: i64) -> Result<Self, String> {
        let wanted = [
            ash::khr::external_memory_fd::NAME,
            ash::ext::external_memory_dma_buf::NAME,
            ash::ext::image_drm_format_modifier::NAME,
            ash::ext::queue_family_foreign::NAME,
            ash::ext::physical_device_drm::NAME,
        ];
        // SAFETY: read-only queries on a live instance.
        let physicals = unsafe { instance.enumerate_physical_devices() }.map_err(err("vkEnumeratePhysicalDevices"))?;
        let mut found = None;
        for physical in physicals {
            // SAFETY: read-only queries on a live physical device.
            let exts = unsafe { instance.enumerate_device_extension_properties(physical) }.unwrap_or_default();
            let has = |name: &std::ffi::CStr| exts.iter().any(|e| e.extension_name_as_c_str() == Ok(name));
            if !wanted.iter().all(|n| has(n)) {
                continue;
            }
            let mut drm = vk::PhysicalDeviceDrmPropertiesEXT::default();
            let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut drm);
            // SAFETY: the DRM properties are chained only when the extension is there (checked).
            unsafe { instance.get_physical_device_properties2(physical, &mut props) };
            if drm.has_render == vk::TRUE && drm.render_minor == minor {
                found = Some(physical);
                break;
            }
        }
        let physical = found.ok_or_else(|| format!("no Vulkan device for renderD{minor} that shares dmabufs"))?;
        // SAFETY: read-only query.
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        let qfi = families
            .iter()
            .position(|f| f.queue_flags.intersects(vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE | vk::QueueFlags::TRANSFER))
            .ok_or("no queue that copies")? as u32;
        let priorities = [1.0];
        let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(qfi).queue_priorities(&priorities)];
        let names: Vec<*const std::ffi::c_char> = wanted[..4].iter().map(|n| n.as_ptr()).collect();
        let info = vk::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_extension_names(&names);
        // SAFETY: the extensions were checked above; `queues` and `names` outlive the call.
        let device = unsafe { instance.create_device(physical, &info, None) }.map_err(err("vkCreateDevice"))?;
        // SAFETY: the queue family and index were created with the device.
        let queue = unsafe { device.get_device_queue(qfi, 0) };
        let ext_fd = ash::khr::external_memory_fd::Device::new(&instance, &device);
        let made = (|| {
            let pool_info = vk::CommandPoolCreateInfo::default()
                .queue_family_index(qfi)
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
            // SAFETY: plain object creation on a live device.
            let command_pool = unsafe { device.create_command_pool(&pool_info, None) }.map_err(err("vkCreateCommandPool"))?;
            let alloc = vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            // SAFETY: as above.
            let cmd = unsafe { device.allocate_command_buffers(&alloc) }.map_err(err("vkAllocateCommandBuffers"))?[0];
            // SAFETY: as above.
            let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }.map_err(err("vkCreateFence"))?;
            Ok::<_, String>((command_pool, cmd, fence))
        })();
        let (command_pool, cmd, fence) = match made {
            Ok(v) => v,
            Err(e) => {
                // SAFETY: the device is idle and owns nothing that outlives it here.
                unsafe { device.destroy_device(None) };
                return Err(e);
            }
        };
        Ok(Self {
            _entry: entry,
            instance,
            physical,
            device,
            queue,
            qfi,
            ext_fd,
            command_pool,
            cmd,
            fence,
            targets: Default::default(),
        })
    }

    /// Copies `frame` for `surface` into a slot Rune is not holding and answers its buffer, held
    /// until the `Release` drops; `None` when every slot is held (the frame is dropped).
    /// `importable` is what Rune imports, for the slots' format.
    pub fn copy(&mut self, surface: Surface, frame: &Shared, importable: &[(u32, u64)]) -> Result<Option<(Arc<DmabufBuffer>, Release)>, String> {
        let format = vk_format(frame.fourcc).ok_or_else(|| format!("format {:#x} not copied", frame.fourcc))?;
        let mut t = std::mem::take(&mut self.targets[surface as usize]);
        let out = self.copy_into(&mut t, format, frame, importable);
        self.targets[surface as usize] = t;
        out
    }

    fn copy_into(&self, t: &mut Target, format: vk::Format, frame: &Shared, importable: &[(u32, u64)]) -> Result<Option<(Arc<DmabufBuffer>, Release)>, String> {
        if t.slots_for != Some((frame.fourcc, frame.size)) {
            // A new size: the old slots and Chromium's old buffers go.
            self.forget(t);
            t.pool.resize(frame.size);
            for _ in 0..SLOTS {
                match self.make_slot(format, frame.fourcc, frame.size, frame.modifier, importable) {
                    Ok(slot) => t.slots.push(slot),
                    Err(e) => {
                        self.forget(t);
                        return Err(e);
                    }
                }
            }
            t.slots_for = Some((frame.fourcc, frame.size));
        }
        let key = inode(frame.planes.first().ok_or("a frame with no planes")?.fd)?;
        // Chromium keeps a few buffers per size; more than that means old ones were let go.
        if t.imports.get(&key).is_some_and(|i| i.size != frame.size || i.modifier != frame.modifier) || t.imports.len() >= 8 {
            self.forget_imports(t);
        }
        if let std::collections::hash_map::Entry::Vacant(e) = t.imports.entry(key) {
            e.insert(self.import(frame, format)?);
        }
        let Some((slot, release)) = t.pool.take() else { return Ok(None) };
        self.record_and_wait(t.imports[&key].image, t.slots[slot].image, frame.size)?;
        Ok(Some((t.slots[slot].buffer.clone(), release)))
    }

    /// Chromium buffers imported so far, and frames dropped for want of a free slot.
    pub fn counts(&self, surface: Surface) -> (usize, u64) {
        let t = &self.targets[surface as usize];
        (t.imports.len(), t.pool.dropped)
    }

    fn import(&self, frame: &Shared, format: vk::Format) -> Result<Imported, String> {
        let first = frame.planes[0].fd;
        if frame.planes.iter().any(|p| inode(p.fd).ok() != inode(first).ok()) {
            return Err("planes in more than one buffer".into());
        }
        let layouts: Vec<vk::SubresourceLayout> = frame
            .planes
            .iter()
            .map(|p| vk::SubresourceLayout { offset: p.offset as u64, row_pitch: p.stride as u64, ..Default::default() })
            .collect();
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let mut explicit = vk::ImageDrmFormatModifierExplicitCreateInfoEXT::default()
            .drm_format_modifier(frame.modifier)
            .plane_layouts(&layouts);
        let info = image_info(format, frame.size, vk::ImageUsageFlags::TRANSFER_SRC)
            .push_next(&mut external)
            .push_next(&mut explicit);
        // SAFETY: the chained structs live on the stack for the call.
        let image = unsafe { self.device.create_image(&info, None) }.map_err(err("import: vkCreateImage"))?;
        // SAFETY: CEF's descriptor is valid for the paint callback; the copy is this one's own.
        let dup = unsafe { libc::fcntl(first, libc::F_DUPFD_CLOEXEC, 0) };
        if dup < 0 {
            // SAFETY: the image is unbound and unused.
            unsafe { self.device.destroy_image(image, None) };
            return Err(format!("import: dup: {}", std::io::Error::last_os_error()));
        }
        // SAFETY: `dup` is a fresh descriptor this owns.
        let fd = unsafe { OwnedFd::from_raw_fd(dup) };
        match self.bind_imported(image, fd) {
            Ok(memory) => Ok(Imported { image, memory, size: frame.size, modifier: frame.modifier }),
            Err(e) => {
                // SAFETY: as above.
                unsafe { self.device.destroy_image(image, None) };
                Err(e)
            }
        }
    }

    fn bind_imported(&self, image: vk::Image, fd: OwnedFd) -> Result<vk::DeviceMemory, String> {
        use std::os::fd::IntoRawFd;
        // SAFETY: a live image on this device.
        let req = unsafe { self.device.get_image_memory_requirements(image) };
        let raw = fd.into_raw_fd();
        let mut props = vk::MemoryFdPropertiesKHR::default();
        // SAFETY: `raw` is a live dmabuf descriptor.
        if let Err(e) = unsafe { self.ext_fd.get_memory_fd_properties(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT, raw, &mut props) } {
            // SAFETY: Vulkan did not take `raw`.
            unsafe { libc::close(raw) };
            return Err(format!("import: memory properties: {e}"));
        }
        let Some(type_index) = self.memory_type(req.memory_type_bits & props.memory_type_bits, vk::MemoryPropertyFlags::empty()) else {
            // SAFETY: as above.
            unsafe { libc::close(raw) };
            return Err("import: no memory type".into());
        };
        let mut import = vk::ImportMemoryFdInfoKHR::default().handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT).fd(raw);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let alloc = vk::MemoryAllocateInfo::default()
            .allocation_size(req.size)
            .memory_type_index(type_index)
            .push_next(&mut import)
            .push_next(&mut dedicated);
        // SAFETY: `vkAllocateMemory` takes `raw` only when it succeeds.
        let memory = match unsafe { self.device.allocate_memory(&alloc, None) } {
            Ok(m) => m,
            Err(e) => {
                // SAFETY: it failed, so `raw` is still this one's.
                unsafe { libc::close(raw) };
                return Err(format!("import: vkAllocateMemory: {e}"));
            }
        };
        // SAFETY: the memory was made for this image.
        if let Err(e) = unsafe { self.device.bind_image_memory(image, memory, 0) } {
            // SAFETY: unbound memory, unused.
            unsafe { self.device.free_memory(memory, None) };
            return Err(format!("import: vkBindImageMemory: {e}"));
        }
        Ok(memory)
    }

    /// The modifier for the app's own buffers: Chromium's when Rune imports it and this device
    /// can export it, else the first that both can.
    fn pick_modifier(&self, format: vk::Format, fourcc: u32, preferred: u64, importable: &[(u32, u64)]) -> Option<u64> {
        let mut candidates: Vec<u64> = importable.iter().filter(|(f, _)| *f == fourcc).map(|(_, m)| *m).collect();
        if let Some(i) = candidates.iter().position(|m| *m == preferred) {
            candidates.swap(0, i);
        }
        candidates.into_iter().find(|m| self.exportable(format, *m))
    }

    fn exportable(&self, format: vk::Format, modifier: u64) -> bool {
        let mut ext_info = vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let mut mod_info = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
            .drm_format_modifier(modifier)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let info = vk::PhysicalDeviceImageFormatInfo2::default()
            .format(format)
            .ty(vk::ImageType::TYPE_2D)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(vk::ImageUsageFlags::TRANSFER_DST)
            .push_next(&mut ext_info)
            .push_next(&mut mod_info);
        let mut ext_props = vk::ExternalImageFormatProperties::default();
        let mut props = vk::ImageFormatProperties2::default().push_next(&mut ext_props);
        // SAFETY: a read-only query; the chained structs live on the stack.
        let ok = unsafe { self.instance.get_physical_device_image_format_properties2(self.physical, &info, &mut props) }.is_ok();
        ok && ext_props.external_memory_properties.external_memory_features.contains(vk::ExternalMemoryFeatureFlags::EXPORTABLE)
    }

    fn plane_count(&self, format: vk::Format, modifier: u64) -> u32 {
        let mut count = vk::DrmFormatModifierPropertiesListEXT::default();
        let mut props = vk::FormatProperties2::default().push_next(&mut count);
        // SAFETY: a read-only count query.
        unsafe { self.instance.get_physical_device_format_properties2(self.physical, format, &mut props) };
        let mut raw = vec![vk::DrmFormatModifierPropertiesEXT::default(); count.drm_format_modifier_count as usize];
        let mut list = vk::DrmFormatModifierPropertiesListEXT::default().drm_format_modifier_properties(&mut raw);
        let mut props = vk::FormatProperties2::default().push_next(&mut list);
        // SAFETY: `raw` holds room for every entry and outlives the call.
        unsafe { self.instance.get_physical_device_format_properties2(self.physical, format, &mut props) };
        raw.iter().find(|p| p.drm_format_modifier == modifier).map_or(1, |p| p.drm_format_modifier_plane_count)
    }

    fn make_slot(&self, format: vk::Format, fourcc: u32, size: [u32; 2], preferred: u64, importable: &[(u32, u64)]) -> Result<Slot, String> {
        let modifier = self
            .pick_modifier(format, fourcc, preferred, importable)
            .ok_or_else(|| format!("no modifier for {fourcc:#x} that Rune imports and this GPU exports"))?;
        let modifiers = [modifier];
        let mut list = vk::ImageDrmFormatModifierListCreateInfoEXT::default().drm_format_modifiers(&modifiers);
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let info = image_info(format, size, vk::ImageUsageFlags::TRANSFER_DST).push_next(&mut external).push_next(&mut list);
        // SAFETY: the chained structs live on the stack for the call.
        let image = unsafe { self.device.create_image(&info, None) }.map_err(err("slot: vkCreateImage"))?;
        let undo = |memory: Option<vk::DeviceMemory>| {
            // SAFETY: neither is in use by any submitted work.
            unsafe {
                if let Some(m) = memory {
                    self.device.free_memory(m, None);
                }
                self.device.destroy_image(image, None);
            }
        };
        // SAFETY: a live image on this device.
        let req = unsafe { self.device.get_image_memory_requirements(image) };
        let Some(type_index) = self.memory_type(req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL).or_else(|| self.memory_type(req.memory_type_bits, vk::MemoryPropertyFlags::empty())) else {
            undo(None);
            return Err("slot: no memory type".into());
        };
        let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let alloc = vk::MemoryAllocateInfo::default()
            .allocation_size(req.size)
            .memory_type_index(type_index)
            .push_next(&mut export)
            .push_next(&mut dedicated);
        // SAFETY: as above.
        let memory = match unsafe { self.device.allocate_memory(&alloc, None) } {
            Ok(m) => m,
            Err(e) => {
                undo(None);
                return Err(format!("slot: vkAllocateMemory: {e}"));
            }
        };
        // SAFETY: the memory was made for this image.
        if let Err(e) = unsafe { self.device.bind_image_memory(image, memory, 0) } {
            undo(Some(memory));
            return Err(format!("slot: vkBindImageMemory: {e}"));
        }
        let get = vk::MemoryGetFdInfoKHR::default().memory(memory).handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        // SAFETY: the memory was allocated exportable as a dmabuf.
        let fd = match unsafe { self.ext_fd.get_memory_fd(&get) } {
            // SAFETY: a fresh descriptor Vulkan hands over.
            Ok(fd) => unsafe { OwnedFd::from_raw_fd(fd) },
            Err(e) => {
                undo(Some(memory));
                return Err(format!("slot: vkGetMemoryFdKHR: {e}"));
            }
        };
        let planes = self.plane_count(format, modifier).clamp(1, 4) as usize;
        let mut out = Vec::with_capacity(planes);
        for aspect in &PLANE_ASPECTS[..planes] {
            let sub = vk::ImageSubresource { aspect_mask: *aspect, mip_level: 0, array_layer: 0 };
            // SAFETY: a plane the modifier has, of a live bound image.
            let layout = unsafe { self.device.get_image_subresource_layout(image, sub) };
            let fd = match fd.try_clone() {
                Ok(fd) => fd,
                Err(e) => {
                    undo(Some(memory));
                    return Err(format!("slot: dup: {e}"));
                }
            };
            out.push(DmabufPlane { fd, offset: layout.offset as u32, stride: layout.row_pitch as u32, modifier });
        }
        drop(fd);
        match DmabufBuffer::from_planes(out, size, fourcc) {
            Ok(buffer) => Ok(Slot { image, memory, buffer: Arc::new(buffer) }),
            Err(e) => {
                undo(Some(memory));
                Err(format!("slot: {e}"))
            }
        }
    }

    fn memory_type(&self, bits: u32, flags: vk::MemoryPropertyFlags) -> Option<u32> {
        // SAFETY: a read-only query.
        let props = unsafe { self.instance.get_physical_device_memory_properties(self.physical) };
        (0..props.memory_type_count).find(|&i| bits & (1 << i) != 0 && props.memory_types[i as usize].property_flags.contains(flags))
    }

    /// Copies `src` into `dst` and waits for the GPU: both are taken from and given back to the
    /// other processes' queues (`FOREIGN`), in `GENERAL` layout, as Rune takes its dmabufs.
    fn record_and_wait(&self, src: vk::Image, dst: vk::Image, size: [u32; 2]) -> Result<(), String> {
        let d = &self.device;
        let color = vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1);
        let barrier = |image, old, new, src_q, dst_q, src_access, dst_access| {
            vk::ImageMemoryBarrier::default()
                .image(image)
                .old_layout(old)
                .new_layout(new)
                .src_queue_family_index(src_q)
                .dst_queue_family_index(dst_q)
                .src_access_mask(src_access)
                .dst_access_mask(dst_access)
                .subresource_range(color)
        };
        let foreign = vk::QUEUE_FAMILY_FOREIGN_EXT;
        let take = [
            barrier(src, vk::ImageLayout::GENERAL, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, foreign, self.qfi, vk::AccessFlags::empty(), vk::AccessFlags::TRANSFER_READ),
            barrier(dst, vk::ImageLayout::UNDEFINED, vk::ImageLayout::TRANSFER_DST_OPTIMAL, foreign, self.qfi, vk::AccessFlags::empty(), vk::AccessFlags::TRANSFER_WRITE),
        ];
        let give = [
            barrier(src, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::ImageLayout::GENERAL, self.qfi, foreign, vk::AccessFlags::TRANSFER_READ, vk::AccessFlags::empty()),
            barrier(dst, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::GENERAL, self.qfi, foreign, vk::AccessFlags::TRANSFER_WRITE, vk::AccessFlags::empty()),
        ];
        let layers = vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
        let region = vk::ImageCopy::default()
            .src_subresource(layers)
            .dst_subresource(layers)
            .extent(vk::Extent3D { width: size[0], height: size[1], depth: 1 });
        // SAFETY: the command buffer, fence and images are this device's; nothing else records
        // into the buffer, and the last submit was waited for before this one.
        unsafe {
            d.reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty()).map_err(err("vkResetCommandBuffer"))?;
            d.begin_command_buffer(self.cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))
                .map_err(err("vkBeginCommandBuffer"))?;
            d.cmd_pipeline_barrier(self.cmd, vk::PipelineStageFlags::TOP_OF_PIPE, vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &[], &take);
            d.cmd_copy_image(self.cmd, src, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, dst, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &[region]);
            d.cmd_pipeline_barrier(self.cmd, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::BOTTOM_OF_PIPE, vk::DependencyFlags::empty(), &[], &[], &give);
            d.end_command_buffer(self.cmd).map_err(err("vkEndCommandBuffer"))?;
            let cmds = [self.cmd];
            let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
            d.reset_fences(&[self.fence]).map_err(err("vkResetFences"))?;
            d.queue_submit(self.queue, &submit, self.fence).map_err(err("vkQueueSubmit"))?;
            match d.wait_for_fences(&[self.fence], true, COPY_TIMEOUT_NS) {
                Ok(()) => Ok(()),
                Err(e) => {
                    // The copy is still running: nothing may be recorded or freed until it ends.
                    let _ = d.queue_wait_idle(self.queue);
                    Err(format!("copy: {e}"))
                }
            }
        }
    }

    fn forget_imports(&self, t: &mut Target) {
        for (_, i) in t.imports.drain() {
            // SAFETY: every copy was waited for, so no work uses the image.
            unsafe {
                self.device.destroy_image(i.image, None);
                self.device.free_memory(i.memory, None);
            }
        }
    }

    /// Forgets a target's slots and imports. Rune may still hold the slots' dmabufs; those keep
    /// the memory alive.
    fn forget(&self, t: &mut Target) {
        self.forget_imports(t);
        for s in t.slots.drain(..) {
            // SAFETY: every copy was waited for, so no work of this device uses the image.
            unsafe {
                self.device.destroy_image(s.image, None);
                self.device.free_memory(s.memory, None);
            }
        }
        t.slots_for = None;
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        // SAFETY: waits for this device's work, then frees what it made, in order.
        unsafe {
            let _ = self.device.device_wait_idle();
            let mut targets = std::mem::take(&mut self.targets);
            for t in &mut targets {
                self.forget(t);
            }
            self.device.destroy_fence(self.fence, None);
            self.device.destroy_command_pool(self.command_pool, None);
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

fn image_info<'a>(format: vk::Format, size: [u32; 2], usage: vk::ImageUsageFlags) -> vk::ImageCreateInfo<'a> {
    vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(format)
        .extent(vk::Extent3D { width: size[0], height: size[1], depth: 1 })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
}

/// A dmabuf's identity: `(st_dev, st_ino)`.
fn inode(fd: RawFd) -> Result<(u64, u64), String> {
    // SAFETY: fstat on a descriptor valid for the paint callback.
    unsafe {
        let mut st: libc::stat = std::mem::zeroed();
        if libc::fstat(fd, &mut st) != 0 {
            return Err(format!("fstat: {}", std::io::Error::last_os_error()));
        }
        Ok((st.st_dev, st.st_ino))
    }
}
