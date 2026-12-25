//! What is shown: a frame of a video or an image.

use crate::{copies::Copy, ffmpeg::CardPicture, turn::Turn};
use std::sync::{Arc, OnceLock};

#[derive(Clone)]
pub struct Picture {
    /// When it starts and how long it lasts, in seconds.
    pub time: f64,
    pub duration: f64,
    /// As it is stored.
    pub width: u32,
    pub height: u32,
    /// The width of a stored pixel relative to its height.
    pub pixel_aspect: f64,
    /// What has to be done with it to show it.
    pub turn: Turn,
    /// Whether the file says how opaque its pixels are, even if all of these are opaque.
    pub has_alpha: bool,
    pub content: Content,
}

#[derive(Clone)]
pub enum Content {
    Pixels(Pixels),
    Drawing(Arc<dyn Drawing>),
}

/// Something without pixels of its own, drawn at the size it is shown at.
pub trait Drawing: Send + Sync {
    /// Draws a part of it: `size` pixels from `origin`, when the whole of it takes `whole`.
    fn draw(&self, whole: (f64, f64), origin: (f64, f64), size: (u32, u32)) -> Picture;
}

/// Three planes of samples; `to_rgb` turns normalized samples into RGB.
#[derive(Clone)]
pub struct Pixels {
    pub planes: [Plane; 3],
    /// Where the samples are when they are on the graphics card. The planes have no data then.
    pub card: Option<Arc<CardPicture>>,
    pub samples: Samples,
    pub to_rgb: [[f32; 4]; 3],
    /// `None` when nothing is transparent.
    pub alpha: Option<Alpha>,
    /// See `Picture::copies`.
    pub copies: Arc<OnceLock<Vec<Copy>>>,
}

#[derive(Clone)]
pub struct Plane {
    pub data: Arc<dyn AsRef<[u8]> + Send + Sync>,
    pub width: u32,
    pub height: u32,
    pub bytes_per_row: u32,
}

/// How the samples of a plane are written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Samples {
    /// Little-endian, instead of one byte.
    pub are_two_bytes: bool,
    /// Multiplies a normalized sample so that the largest value becomes 1.
    pub scale: f32,
}

impl Samples {
    pub const BYTES: Self = Self { are_two_bytes: false, scale: 1.0 };
}

impl Plane {
    /// How much memory it takes.
    pub fn bytes(&self) -> usize {
        self.bytes_per_row as usize * self.height as usize
    }
}

/// How opaque each pixel is.
#[derive(Clone)]
pub struct Alpha {
    pub plane: Plane,
    pub samples: Samples,
    /// Whether the colors are already multiplied by it.
    pub is_premultiplied: bool,
}

pub const RGB: [[f32; 4]; 3] = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];

impl Picture {
    pub fn new((width, height): (u32, u32), has_alpha: bool, content: Content) -> Self {
        let (time, duration, pixel_aspect, turn) = (0.0, 0.0, 1.0, Turn::default());
        Self { time, duration, width, height, pixel_aspect, turn, has_alpha, content }
    }

    /// Of bytes that follow each other pixel by pixel: one of gray or three of color, and one more for alpha.
    pub fn of_bytes(bytes: &[u8], channels: usize, (width, height): (u32, u32), is_premultiplied: bool) -> Self {
        let plane = |channel: usize| {
            let data: Vec<u8> = bytes.chunks_exact(channels).map(|pixel| pixel[channel]).collect();
            Plane { data: Arc::new(data), width, height, bytes_per_row: width }
        };
        let has_alpha = channels.is_multiple_of(2);
        let is_opaque = !has_alpha || bytes.chunks_exact(channels).all(|pixel| pixel[channels - 1] == 255);
        let first = plane(0);
        let planes = if channels < 3 { [first.clone(), first.clone(), first] } else { [first, plane(1), plane(2)] };
        let alpha =
            (!is_opaque).then(|| Alpha { plane: plane(channels - 1), samples: Samples::BYTES, is_premultiplied });
        let pixels = Pixels { planes, card: None, samples: Samples::BYTES, to_rgb: RGB, alpha, copies: Arc::default() };
        Self::new((width, height), has_alpha, Content::Pixels(pixels)).prepared()
    }

    /// The size that it is shown at by itself, in square pixels.
    pub fn own_size(&self) -> (f64, f64) {
        self.turn.size((f64::from(self.width) * self.pixel_aspect, f64::from(self.height)))
    }

    pub fn pixels(&self) -> Option<&Pixels> {
        match &self.content {
            Content::Pixels(pixels) => Some(pixels),
            Content::Drawing(_) => None,
        }
    }

    /// How much memory it takes.
    pub fn bytes(&self) -> usize {
        self.pixels().map_or(0, |pixels| {
            let planes = pixels.planes.iter().chain(pixels.alpha.as_ref().map(|alpha| &alpha.plane));
            planes.map(Plane::bytes).sum()
        })
    }
}
