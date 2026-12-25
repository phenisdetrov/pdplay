//! What is seen in the window.
//!
//! All places are in logical pixels from its top left corner.

use image::RgbaImage;
use std::ops::Range;

/// Colors of the theme `dark`.
pub const BACKGROUND: [u8; 3] = [0x11, 0x12, 0x13];
pub const SURFACE: [u8; 3] = [0x1c, 0x1e, 0x20];
pub const RAISED: [u8; 3] = [0x2b, 0x2f, 0x32];
pub const LINE: [u8; 3] = [0x3b, 0x3f, 0x42];
pub const FILL: [u8; 3] = [0x4a, 0x50, 0x55];
pub const DIM: [u8; 3] = [0x7f, 0x87, 0x8c];
pub const TEXT: [u8; 3] = [0xdf, 0xe3, 0xe5];
pub const ACCENT: [u8; 3] = [0xe2, 0x50, 0x3c];

pub type Rect = (Range<f32>, Range<f32>);

pub struct Shot {
    pub image: RgbaImage,
    pub size: (f32, f32),
    /// How many pixels of the screen there are in a logical one.
    pub scale: f32,
}

impl Shot {
    pub fn new(image: RgbaImage, size: (f32, f32)) -> Self {
        Self { scale: image.width() as f32 / size.0, image, size }
    }

    /// The color of a pixel of the screen.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let [red, green, blue, _] = self.image.get_pixel(x, y).0;
        [red, green, blue]
    }

    pub fn at(&self, (x, y): (f32, f32)) -> [u8; 3] {
        self.pixel((x * self.scale) as u32, (y * self.scale) as u32)
    }

    fn pixels(&self, (x, y): &Rect) -> impl Iterator<Item = (u32, u32)> {
        let on_screen = |range: &Range<f32>, end: u32| {
            (range.start * self.scale).round() as u32..((range.end * self.scale).round() as u32).min(end)
        };
        let (columns, rows) = (on_screen(x, self.image.width()), on_screen(y, self.image.height()));
        rows.flat_map(move |y| columns.clone().map(move |x| (x, y)))
    }

    pub fn whole(&self) -> Rect {
        (0.0..self.size.0, 0.0..self.size.1)
    }

    /// The smallest rectangle with everything in this part of the window that has not this color: left, top, right and
    /// bottom.
    pub fn extent(&self, part: Rect, background: [u8; 3]) -> Option<[f32; 4]> {
        let drawn = self.pixels(&part).filter(|(x, y)| self.pixel(*x, *y) != background);
        let extent = drawn.fold(None, |extent: Option<[u32; 4]>, (x, y)| {
            let [left, top, right, bottom] = extent.unwrap_or([x, y, x, y]);
            Some([left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)])
        });
        extent.map(|extent| extent.map(|edge| edge as f32 / self.scale))
    }

    /// What is drawn on this color in this part of the window has these edges: left, top, right and bottom.
    #[track_caller]
    pub fn assert_drawn(&self, part: Rect, background: [u8; 3], edges: [f32; 4], error: f32) {
        let drawn = self.extent(part, background).expect("nothing is drawn");
        let is_near = drawn.iter().zip(edges).all(|(drawn, edge)| (drawn - edge).abs() <= error);
        assert!(is_near, "{drawn:?} is not {edges:?}");
    }

    /// Whether anything is drawn there on this color.
    pub fn has_drawing(&self, part: Rect, background: [u8; 3]) -> bool {
        self.extent(part, background).is_some()
    }

    /// The brightest point there, by its green.
    pub fn brightest(&self, part: Rect) -> u8 {
        self.pixels(&part).map(|(x, y)| self.pixel(x, y)[1]).max().unwrap()
    }

    pub fn count(&self, part: Rect, is_counted: impl Fn([u8; 3]) -> bool) -> usize {
        self.pixels(&part).filter(|(x, y)| is_counted(self.pixel(*x, *y))).count()
    }

    pub fn is_same(&self, other: &Self, part: Rect) -> bool {
        self.pixels(&part).all(|(x, y)| self.pixel(x, y) == other.pixel(x, y))
    }

    /// How far a color may be from the one at its place in the other.
    pub fn furthest(&self, other: &Self) -> u8 {
        assert_eq!(self.image.dimensions(), other.image.dimensions());
        let colors = self.image.as_raw().iter().zip(other.image.as_raw());
        colors.map(|(one, other)| one.abs_diff(*other)).max().unwrap()
    }

    /// The number that a frame of the files `numbered_frames` carries: a column for each of its ten digits, white for
    /// 1. It fills the window above `bottom`.
    pub fn number(&self, bottom: f32) -> usize {
        let shown = self.size.0.min(bottom * 160.0 / 96.0);
        let digit = |place: usize| {
            let x = self.size.0 / 2.0 + shown * ((place as f32 + 0.5) / 10.0 - 0.5);
            usize::from(self.at((x, bottom / 2.0))[1] > 128) << place
        };
        (0..10).map(digit).sum()
    }
}
