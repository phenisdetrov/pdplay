//! A device that decodes video next to drawing, and textures made of what is decoded.

use ash::{khr, vk, vk::Handle};
use gpui::{VideoDevice, VideoImages};
use parking_lot::{Mutex, MutexGuard};
use std::{any::Any, ffi::CStr, mem::ManuallyDrop, sync::Arc};
use wgpu::hal::{self, vulkan};

/// Not in ash yet.
const DECODE_VP9: &CStr = c"VK_KHR_video_decode_vp9";
/// Nothing is decoded without these.
const NEEDED: [&CStr; 3] = [
    khr::video_queue::NAME,
    khr::video_decode_queue::NAME,
    khr::video_maintenance1::NAME,
];
const CODECS: [&CStr; 4] = [
    khr::video_decode_h264::NAME,
    khr::video_decode_h265::NAME,
    khr::video_decode_av1::NAME,
    DECODE_VP9,
];

/// Also not in ash yet.
#[repr(C)]
struct DecodeVp9Features {
    s_type: vk::StructureType,
    p_next: *mut std::ffi::c_void,
    video_decode_vp9: vk::Bool32,
}

unsafe impl vk::ExtendsPhysicalDeviceFeatures2 for DecodeVp9Features {}
unsafe impl vk::ExtendsDeviceCreateInfo for DecodeVp9Features {}

/// Held during each use of a queue of the device, and while a surface waits for all of them. Vulkan lets several
/// queues be used at once, but the driver of NVIDIA then mixes up their work now and then.
static QUEUES: Mutex<()> = Mutex::new(());

extern "C" fn lock_queues() {
    std::mem::forget(QUEUES.lock());
}

extern "C" fn unlock_queues() {
    // SAFETY: called only after `lock_queues`, by the same thread.
    unsafe { QUEUES.force_unlock() }
}

/// Keeps everybody else from the queues of the device.
pub(crate) fn hold_queues() -> MutexGuard<'static, ()> {
    QUEUES.lock()
}

/// The surface of a window. Before it changes it waits for the whole device, during which nobody may use a queue.
pub(crate) struct WindowSurface(ManuallyDrop<wgpu::Surface<'static>>);

impl From<wgpu::Surface<'static>> for WindowSurface {
    fn from(surface: wgpu::Surface<'static>) -> Self {
        Self(ManuallyDrop::new(surface))
    }
}

impl WindowSurface {
    pub fn configure(&self, device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) {
        let _held = hold_queues();
        self.0.configure(device, config);
    }

    pub fn get_current_texture(&self) -> wgpu::CurrentSurfaceTexture {
        self.0.get_current_texture()
    }
}

impl Drop for WindowSurface {
    fn drop(&mut self) {
        let _held = hold_queues();
        // SAFETY: it is not used after this.
        unsafe { ManuallyDrop::drop(&mut self.0) }
    }
}

/// The families for decoding and for copying what is decoded, each with one queue, as `VideoDevice` lists them.
/// wgpu has the first queue of the first family.
fn queue_families(instance: &ash::Instance, device: vk::PhysicalDevice) -> Option<Vec<[u32; 3]>> {
    let families = unsafe { instance.get_physical_device_queue_family_properties(device) };
    let find = |flag: vk::QueueFlags| {
        let is_right = |family: &vk::QueueFamilyProperties| family.queue_flags.contains(flag);
        let index = families.iter().skip(1).position(is_right)? + 1;
        Some([index as u32, 1, families[index].queue_flags.as_raw()])
    };
    let (decode, compute) = (
        find(vk::QueueFlags::VIDEO_DECODE_KHR)?,
        find(vk::QueueFlags::COMPUTE)?,
    );
    Some(if decode[0] == compute[0] {
        vec![decode]
    } else {
        vec![decode, compute]
    })
}

/// Makes a device that can decode video too. `None` when the GPU cannot, or not with the queues it has.
pub(crate) fn request_device(
    adapter: &wgpu::Adapter,
    descriptor: &wgpu::DeviceDescriptor<'_>,
) -> Option<(wgpu::Device, wgpu::Queue)> {
    let mut descriptor = descriptor.clone();
    // Turns on what images with several planes need.
    descriptor.required_features |= wgpu::Features::TEXTURE_FORMAT_NV12;
    if !adapter.features().contains(descriptor.required_features) {
        return None;
    }
    let opened = {
        let adapter = unsafe { adapter.as_hal::<vulkan::Api>() }?;
        let (instance, device) = (
            adapter.shared_instance().raw_instance(),
            adapter.raw_physical_device(),
        );
        let families = queue_families(instance, device)?;
        let properties = unsafe { instance.get_physical_device_properties(device) };
        let known = unsafe { instance.enumerate_device_extension_properties(device) }.ok()?;
        let has = |name: &CStr| {
            known
                .iter()
                .any(|known| known.extension_name_as_c_str() == Ok(name))
        };
        let codecs: Vec<&'static CStr> = CODECS.into_iter().filter(|name| has(name)).collect();
        if properties.api_version < vk::API_VERSION_1_3
            || !NEEDED.into_iter().all(has)
            || codecs.is_empty()
        {
            return None;
        }

        let mut synchronization = vk::PhysicalDeviceSynchronization2Features::default();
        let mut maintenance = vk::PhysicalDeviceVideoMaintenance1FeaturesKHR::default();
        let mut vp9 = DecodeVp9Features {
            s_type: vk::StructureType::from_raw(1_000_514_000),
            p_next: std::ptr::null_mut(),
            video_decode_vp9: vk::FALSE,
        };
        let has_vp9 = codecs.contains(&DECODE_VP9);
        let mut features = vk::PhysicalDeviceFeatures2::default()
            .push_next(&mut synchronization)
            .push_next(&mut maintenance);
        if has_vp9 {
            features = features.push_next(&mut vp9);
        }
        unsafe { instance.get_physical_device_features2(device, &mut features) };
        if synchronization.synchronization2 == vk::FALSE
            || maintenance.video_maintenance1 == vk::FALSE
        {
            return None;
        }
        // They pointed at each other.
        synchronization.p_next = std::ptr::null_mut();
        maintenance.p_next = std::ptr::null_mut();
        vp9.p_next = std::ptr::null_mut();

        let (synchronization, maintenance, vp9) = (&mut synchronization, &mut maintenance, &mut vp9);
        let callback: Box<vulkan::CreateDeviceCallback<'_>> = Box::new(move |arguments| {
            arguments.extensions.extend(NEEDED.into_iter().chain(codecs));
            arguments
                .queue_create_infos
                .extend(families.iter().map(|[index, ..]| {
                    vk::DeviceQueueCreateInfo::default()
                        .queue_family_index(*index)
                        .queue_priorities(&[1.0])
                }));
            let mut info = std::mem::take(arguments.create_info)
                .push_next(synchronization)
                .push_next(maintenance);
            if has_vp9 {
                info = info.push_next(vp9);
            }
            *arguments.create_info = info;
        });
        // SAFETY: everything that is added is supported.
        let opened = unsafe {
            adapter.open_with_callback(
                descriptor.required_features,
                &descriptor.required_limits,
                &descriptor.memory_hints,
                Some(callback),
            )
        };
        opened
            .inspect_err(|error| log::warn!("No device for drawing and video: {error}"))
            .ok()?
    };
    // SAFETY: the device was opened with the same features and limits.
    unsafe { adapter.create_device_from_hal(opened, &descriptor) }
        .inspect_err(|error| log::warn!("No device for drawing and video: {error}"))
        .ok()
}

/// The raw side of a device from `request_device`, `None` for any other.
pub(crate) fn describe(device: &wgpu::Device) -> Option<VideoDevice> {
    let raw = unsafe { device.as_hal::<vulkan::Api>() }?;
    let extensions = raw.enabled_device_extensions();
    if !NEEDED.iter().all(|name| extensions.contains(name)) {
        return None;
    }
    let shared = raw.shared_instance();
    let instance = shared.raw_instance();
    Some(VideoDevice {
        get_instance_proc_addr: shared.entry().static_fn().get_instance_proc_addr as *const _,
        instance: instance.handle().as_raw(),
        physical_device: raw.raw_physical_device().as_raw(),
        device: raw.raw_device().handle().as_raw(),
        queue_families: queue_families(instance, raw.raw_physical_device())?,
        extensions: extensions.to_vec(),
        lock_queues,
        unlock_queues,
        owner: Arc::new(device.clone()),
    })
}

/// The images of a frame as textures of these sizes and formats. `None` when they are on another device.
pub(crate) fn textures<'a>(
    device: &wgpu::Device,
    images: &'a dyn VideoImages,
    sizes: [(u32, u32, wgpu::TextureFormat); 2],
) -> Option<&'a [wgpu::Texture; 2]> {
    let raw = unsafe { device.as_hal::<vulkan::Api>() }?;
    if raw.raw_device().handle().as_raw() != images.device() {
        return None;
    }
    let handles = images.images();
    let prepared = images.prepared().get_or_init(|| {
        let textures: [wgpu::Texture; 2] = std::array::from_fn(|index| {
            let (width, height, format) = sizes[index];
            let size = wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            };
            // wgpu lets go of a texture when the GPU has finished with it.
            let memory = images.memory();
            let done: hal::DropCallback = Box::new(move || drop::<Arc<dyn Any + Send + Sync>>(memory));
            let texture = unsafe {
                raw.texture_from_raw(
                    vk::Image::from_raw(handles[index]),
                    &hal::TextureDescriptor {
                        label: None,
                        size,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUses::RESOURCE | wgpu::TextureUses::COPY_DST,
                        memory_flags: hal::MemoryFlags::empty(),
                        view_formats: Vec::new(),
                        texture_binding_view_dimension: None,
                    },
                    Some(done),
                    vulkan::TextureMemory::External,
                )
            };
            let descriptor = wgpu::TextureDescriptor {
                label: Some("video_image"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            };
            // SAFETY: a copy has filled the image, it is in the layout for that.
            unsafe {
                device.create_texture_from_hal::<vulkan::Api>(
                    texture,
                    &descriptor,
                    wgpu::TextureUses::COPY_DST,
                    true,
                )
            }
        });
        Box::new(textures)
    });
    prepared.downcast_ref()
}
