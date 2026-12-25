use crate::{Point, Rgba, Size, size};
use std::{
    any::Any,
    ffi::{CStr, c_void},
    fmt,
    sync::{Arc, OnceLock},
};

/// The Vulkan device that draws a window, as raw handles, when it was made for decoding video too.
pub struct VideoDevice {
    /// A `PFN_vkGetInstanceProcAddr`.
    pub get_instance_proc_addr: *const c_void,
    /// A `VkInstance`.
    pub instance: u64,
    /// A `VkPhysicalDevice`.
    pub physical_device: u64,
    /// A `VkDevice`.
    pub device: u64,
    /// Queues that GPUI does not use: the index of the family, how many there are and `VkQueueFlags`.
    pub queue_families: Vec<[u32; 3]>,
    /// The enabled extensions of the device.
    pub extensions: Vec<&'static CStr>,
    /// Has to be called before each use of these queues.
    pub lock_queues: extern "C" fn(),
    /// Has to be called after each use of these queues.
    pub unlock_queues: extern "C" fn(),
    /// Keeps the device alive.
    pub owner: Arc<dyn Any + Send + Sync>,
}

/// The planes of a video frame in images on the GPU: the first plane, then the second and the third in one image
/// of two samples. A sample of two bytes takes two channels, the low byte first.
pub trait VideoImages: Send + Sync {
    /// The `VkDevice` of the images.
    fn device(&self) -> u64;
    /// The `VkImage`s, as a copy into them has left them.
    fn images(&self) -> [u64; 2];
    /// Keeps the images and what is in them.
    fn memory(&self) -> Arc<dyn Any + Send + Sync>;
    /// A place for what the renderer makes of the images.
    fn prepared(&self) -> &OnceLock<Box<dyn Any + Send + Sync>>;
}

/// One plane of a decoded video frame in CPU memory.
#[derive(Clone)]
pub struct VideoPlane {
    /// The bytes of the plane, `bytes_per_row * height` long.
    pub data: Arc<dyn AsRef<[u8]> + Send + Sync>,
    /// The width in samples.
    pub width: u32,
    /// The height in samples.
    pub height: u32,
    /// The distance between the starts of two rows.
    pub bytes_per_row: u32,
}

/// How opaque each pixel of a video frame is.
#[derive(Clone)]
pub struct VideoAlpha {
    /// The plane, of any size.
    pub plane: VideoPlane,
    /// Whether a sample takes two bytes (little-endian) instead of one.
    pub two_byte_samples: bool,
    /// Multiplies a normalized sample so that the largest code value becomes 1.
    pub sample_scale: f32,
    /// Whether the colors of the frame are already multiplied by it.
    pub is_premultiplied: bool,
}

/// What is seen through the transparent parts of a video frame: a checkerboard, or one color twice.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VideoBackground<P: Clone + std::fmt::Debug + Default + PartialEq> {
    /// Where the first square begins.
    pub origin: Point<P>,
    /// The first square and every second one from it.
    pub first: Rgba,
    /// The other squares.
    pub second: Rgba,
    /// The side of a square.
    pub square: P,
}

/// A decoded video frame. Its planes are uploaded as they are and turned into RGB by the shader.
pub struct VideoFrame {
    /// Frames of one stream share GPU textures.
    pub stream_id: u64,
    /// Identifies the frame within its stream; an unchanged frame is not uploaded again.
    pub frame_id: u64,
    /// The three planes in the order the rows of `to_rgb` expect.
    pub planes: [VideoPlane; 3],
    /// Where the samples of the planes are if not in their `data`.
    pub images: Option<Arc<dyn VideoImages>>,
    /// Whether a sample takes two bytes (little-endian) instead of one.
    pub two_byte_samples: bool,
    /// Multiplies a normalized sample so that the largest code value becomes 1.
    pub sample_scale: f32,
    /// Rows for red, green and blue: three plane factors and an offset.
    pub to_rgb: [[f32; 4]; 3],
    /// `None` when the frame has no transparent parts.
    pub alpha: Option<VideoAlpha>,
    /// Where in the planes lies what is shown at a place, both measured from the middle in parts of the size:
    /// `[[a, b], [c, d]]` takes (x, y) to (ax + by, cx + dy). Turns by quarters and mirrors.
    pub to_stored: [[f32; 2]; 2],
    /// Whether a pixel of the screen gets the mean of four places in it, for a frame that is drawn smaller than it is.
    pub is_smoothed: bool,
}

impl VideoFrame {
    /// The width and the height in samples, as it is shown.
    pub fn size(&self) -> Size<u32> {
        let VideoPlane { width, height, .. } = self.planes[0];
        if self.to_stored[0][0] == 0.0 { size(height, width) } else { size(width, height) }
    }
}

impl fmt::Debug for VideoFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VideoFrame")
            .field("stream_id", &self.stream_id)
            .field("frame_id", &self.frame_id)
            .finish_non_exhaustive()
    }
}
