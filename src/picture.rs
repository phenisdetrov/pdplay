//! The video, image or cover in the window: how large it is, which part of it is seen, and what is under its
//! transparent parts.
//!
//! All lengths are in pixels of the screen.

use crate::theme::{Color, parse_color};
use gpui::*;
use pdplay_engine::{
    error::Error,
    ffmpeg::CardPicture,
    picture::{Content, Drawing, Picture, Pixels as Samples, Plane},
};
use std::{
    any::Any,
    sync::{Arc, OnceLock},
};

/// How many times larger a step of the wheel makes the picture.
const STEP: f64 = 1.1;
const SMALLEST: f64 = 0.01;
const LARGEST: f64 = 100.0;
/// The side of the squares of a checkerboard, in logical pixels.
const SQUARE: Pixels = px(12.0);

/// What lies under the transparent parts of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Background {
    Color(Color),
    ChessDark,
    ChessLight,
}

impl Background {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "chessDark" => Some(Self::ChessDark),
            "chessLight" => Some(Self::ChessLight),
            _ => parse_color(text).map(Self::Color),
        }
    }

    /// As the config calls it.
    pub fn name(self) -> String {
        match self {
            Self::Color(color) => format!("{color:06X}"),
            Self::ChessDark => "chessDark".to_owned(),
            Self::ChessLight => "chessLight".to_owned(),
        }
    }

    fn colors(self) -> [Rgba; 2] {
        match self {
            Self::Color(color) => [color, color],
            Self::ChessDark => [0x5c5c5c, 0x4a4a4a],
            Self::ChessLight => [0xd0d0d0, 0xffffff],
        }
        .map(rgb)
    }
}

/// Where a picture lies when it was zoomed or moved.
#[derive(Clone, Copy)]
struct Zoom {
    /// The top left corner of the picture.
    origin: Point<f64>,
    /// How many pixels of the screen a pixel of the picture takes.
    scale: f64,
}

struct Drag {
    /// Where the cursor was when the picture was last moved, at first where the button was pressed.
    cursor: Point<f64>,
    has_moved: bool,
}

/// A picture that is ready to be shown.
struct Frame {
    /// As the engine gave it.
    picture: Arc<Picture>,
    /// As GPUI takes it. Of a drawing this is a part, drawn for some size.
    frame: Arc<VideoFrame>,
    drawn: Option<Drawn>,
}

struct Drawn {
    whole: Size<f64>,
    part: Bounds<f64>,
}

pub struct PictureView {
    pub background: Background,
    /// The size of the picture in its own pixels, and the place that it fills until it is zoomed or moved.
    given: Option<(Size<f64>, Bounds<f64>)>,
    zoom: Option<Zoom>,
    drag: Option<Drag>,
    frame: Option<Frame>,
    /// The drawing that is being drawn.
    drawing: Option<(Arc<Picture>, Task<()>)>,
    /// How many frames GPUI was given.
    count: u64,
}

impl PictureView {
    pub fn new(background: Background) -> Self {
        Self { background, given: None, zoom: None, drag: None, frame: None, drawing: None, count: 0 }
    }

    /// Another file is shown from now on.
    pub fn start_anew(&mut self) {
        *self = Self { count: self.count, ..Self::new(self.background) };
    }

    // ---- where it is

    fn zoom(&self) -> Option<Zoom> {
        let (size, place) = self.given?;
        Some(self.zoom.unwrap_or_else(|| {
            let scale = (place.size.width / size.width).min(place.size.height / size.height);
            let margin = point(place.size.width - size.width * scale, place.size.height - size.height * scale);
            Zoom { origin: place.origin + margin / 2.0, scale }
        }))
    }

    /// Where the whole picture lies, also outside of its place.
    fn area(&self) -> Option<Bounds<f64>> {
        let Zoom { origin, scale } = self.zoom()?;
        let (own, _) = self.given?;
        Some(Bounds::new(origin.map(f64::round), own.map(|length| (length * scale).round().max(1.0))))
    }

    /// Zooms around the cursor by so many steps.
    pub fn turn_wheel(&mut self, up: f32, cursor: Point<f64>) {
        let Some(Zoom { origin, scale }) = self.zoom() else { return };
        // What fills its place may be beyond the limits; it does not jump to them.
        let new = (scale * STEP.powf(up.into())).clamp(SMALLEST.min(scale), LARGEST.max(scale));
        if new != scale {
            self.zoom = Some(Zoom { origin: cursor - (cursor - origin) * (new / scale), scale: new });
        }
    }

    pub fn press(&mut self, cursor: Point<f64>) {
        self.drag = Some(Drag { cursor, has_moved: false });
    }

    pub fn drag(&mut self, cursor: Point<f64>) {
        let (Some(zoom), Some(drag)) = (self.zoom(), &mut self.drag) else { return };
        let way = cursor - drag.cursor;
        // A compositor also tells of movements by parts of a pixel.
        drag.has_moved |= way.x.abs().max(way.y.abs()).round() >= 1.0;
        if drag.has_moved {
            drag.cursor = cursor;
            self.zoom = Some(Zoom { origin: zoom.origin + way, ..zoom });
        }
    }

    /// The button was released where nobody saw it.
    pub fn let_go(&mut self) {
        self.drag = None;
    }

    /// If the mouse has not moved, the picture fills its place again.
    pub fn release(&mut self, cursor: Point<f64>) {
        self.drag(cursor);
        if self.drag.take().is_some_and(|drag| !drag.has_moved) {
            self.zoom = None;
        }
    }

    // ---- what is shown

    /// Gets a picture ready to be shown in this place.
    pub fn show(&mut self, picture: &Arc<Picture>, place: Bounds<f64>, window: &Window, cx: &mut Context<Self>) {
        let (width, height) = picture.own_size();
        if let (Some(zoom), Some((_, before))) = (&mut self.zoom, self.given) {
            // What was in the middle of its place stays there.
            let middle = |place: Bounds<f64>| (place.origin + place.bottom_right()) / 2.0;
            zoom.origin = zoom.origin + middle(place) - middle(before);
        }
        self.given = Some((size(width, height), place));
        match &picture.content {
            Content::Pixels(pixels) if !self.has(picture) => self.set_frame(picture.clone(), picture, pixels, None),
            Content::Pixels(_) => {}
            Content::Drawing(drawing) => self.draw(picture, drawing, window, cx),
        }
    }

    fn has(&self, picture: &Arc<Picture>) -> bool {
        self.frame.as_ref().is_some_and(|frame| Arc::ptr_eq(&frame.picture, picture))
    }

    /// `shown` is the picture itself or how it was drawn.
    fn set_frame(&mut self, picture: Arc<Picture>, shown: &Picture, pixels: &Samples, drawn: Option<Drawn>) {
        self.count += 1;
        self.frame = Some(Frame { picture, frame: Arc::new(convert(shown, pixels, self.count)), drawn });
    }

    /// Draws what is seen of a drawing, unless that is drawn already. Until it is ready, what was drawn before stays.
    fn draw(&mut self, picture: &Arc<Picture>, drawing: &Arc<dyn Drawing>, window: &Window, cx: &mut Context<Self>) {
        let (Some(area), Some((_, place))) = (self.area(), self.given) else { return };
        let part = |place: Bounds<f64>| {
            let seen = place.intersect(&area);
            Bounds::new(seen.origin - area.origin, seen.size)
        };
        let seen = part(place);
        let has_seen = |drawn: &Drawn| drawn.whole == area.size && drawn.part.intersect(&seen) == seen;
        let is_drawn = self.frame.as_ref().filter(|_| self.has(picture)).and_then(|frame| frame.drawn.as_ref());
        let is_drawing = self.drawing.as_ref().is_some_and(|(drawn, _)| Arc::ptr_eq(drawn, picture));
        if is_drawn.is_some_and(has_seen) || seen.is_empty() || is_drawing {
            return;
        }
        // With what is around it, so that there is something to show when it is moved.
        let largest = largest_side(window).map_or(f64::MAX, f64::from);
        let margin = place.size.map(|length| (length / 4.0).min((largest - length) / 2.0).max(0.0).floor());
        let part = part(Bounds::new(place.origin - point(margin.width, margin.height), place.size + margin * 2.0));
        let drawing = drawing.clone();
        let drawn = cx.background_spawn(async move {
            let Bounds { origin, size } = part;
            let whole = (area.size.width, area.size.height);
            drawing.draw(whole, (origin.x, origin.y), (size.width as u32, size.height as u32))
        });
        let shown = picture.clone();
        let task = cx.spawn(async move |view, cx| {
            let picture = drawn.await;
            let _ = view.update(cx, |view, cx| {
                view.drawing = None;
                if let Some(pixels) = picture.pixels() {
                    view.set_frame(shown, &picture, pixels, Some(Drawn { whole: area.size, part }));
                }
                cx.notify();
            });
        });
        self.drawing = Some((picture.clone(), task));
    }

    /// The frame and where it is on the screen.
    fn shown(&self) -> Option<(&Frame, Bounds<f64>)> {
        let (frame, area) = (self.frame.as_ref()?, self.area()?);
        // It may have been drawn for another size.
        let bounds = frame.drawn.as_ref().map_or(area, |Drawn { whole, part }| {
            let scale = size(area.size.width / whole.width, area.size.height / whole.height);
            let origin = area.origin + point(part.origin.x * scale.width, part.origin.y * scale.height);
            Bounds::new(origin, size(part.size.width * scale.width, part.size.height * scale.height))
        });
        Some((frame, bounds))
    }

    pub fn paint(&self, window: &mut Window) {
        let (Some((frame, bounds)), Some(area)) = (self.shown(), self.area()) else { return };
        let to_window = |length: f64| px((length / f64::from(window.scale_factor())) as f32);
        let [first, second] = self.background.colors();
        let background = VideoBackground { origin: area.origin.map(to_window), first, second, square: SQUARE };
        window.paint_surface(bounds.map(to_window), frame.frame.clone(), background);
    }

    /// Where a point of the screen is in the whole picture, from 0 to 1 in both directions.
    pub fn locate(&self, at: Point<f64>) -> Option<Point<f64>> {
        let Bounds { origin, size } = self.area()?;
        Some(point((at.x - origin.x) / size.width, (at.y - origin.y) / size.height))
    }

    /// The point of the screen where this place of the picture is.
    pub fn on_screen(&self, place: Point<f64>) -> Option<Point<f64>> {
        let Bounds { origin, size } = self.area()?;
        Some(origin + point(place.x * size.width, place.y * size.height))
    }

    /// The middle of the pixel that is so many further, `None` where the picture ends. In the direction without a way
    /// the place stays.
    pub fn step(&self, place: Point<f64>, (right, down): (i32, i32)) -> Option<Point<f64>> {
        // A drawing has as many pixels as it takes on the screen.
        let frame = self.frame.as_ref()?;
        let own = if frame.drawn.is_some() { self.area()?.size } else { frame.frame.size().map(f64::from) };
        let step = |place: f64, way: i32, own: f64| {
            if way == 0 { place } else { ((place * own).floor() + f64::from(way) + 0.5) / own }
        };
        let next = point(step(place.x, right, own.width), step(place.y, down, own.height));
        [next.x, next.y].iter().all(|at| (0.0..1.0).contains(at)).then_some(next)
    }

    /// The colors of `side` x `side` pixels of the frame around the one that is seen at this point of the screen, row
    /// by row. When the file has an alpha channel, also the color and alpha of that one as the file has it.
    pub fn look_at(&self, at: Point<f64>, side: i32, window: &Window) -> Option<(Vec<[u8; 4]>, Option<[u8; 4]>)> {
        let ((Frame { picture, frame, .. }, bounds), area) = (self.shown()?, self.area()?);
        // As GPUI rounds it.
        let bounds = Bounds::from_corners(bounds.origin.map(f64::round), bounds.bottom_right().map(f64::round));
        if !bounds.contains(&at) {
            return None;
        }
        // How many pixels of the frame there are in one of the screen.
        let own = frame.size().map(f64::from);
        let scale = point(own.width / bounds.size.width, own.height / bounds.size.height);
        let way = at - bounds.origin;
        let pixel = point((way.x * scale.x).floor() as i32, (way.y * scale.y).floor() as i32);
        // The square of the checkerboard at this point is that of the pixel in the middle.
        let from_corner = at - area.origin;
        let middle = f64::from(side) / 2.0;
        let origin = point(middle - from_corner.x * scale.x, middle - from_corner.y * scale.y);
        let square = f64::from(SQUARE) * f64::from(window.scale_factor()) * scale.x;
        let [first, second] = self.background.colors();
        let to_scaled = |length: f64| ScaledPixels(length as f32);
        let background = VideoBackground { origin: origin.map(to_scaled), first, second, square: to_scaled(square) };
        let read = |from: i32, side: i32, background| {
            let side = DevicePixels(side);
            window.read_video_frame(frame.clone(), pixel + point(from, from), size(side, side), background).ok()
        };
        let colors = read(-side / 2, side, Some(background))?;
        let in_file = if picture.has_alpha { Some(*read(0, 1, None)?.first()?) } else { None };
        Some((colors, in_file))
    }
}

/// The largest side of a picture that the graphics card takes.
fn largest_side(window: &Window) -> Option<u32> {
    window.gpu_specs().map(|specs| specs.max_texture_size)
}

/// What is wrong with a picture that the graphics card does not take.
pub fn too_large(picture: &Picture, window: &Window) -> Option<Error> {
    let (largest, Picture { width, height, .. }) = (largest_side(window)?, picture);
    // Of a drawing no more is drawn than the window shows.
    (picture.pixels().is_some() && *width.max(height) > largest).then(|| {
        let returned = format!("The picture is {width}x{height}, but this GPU takes at most {largest}x{largest}");
        Error::new("wgpu::Device::create_texture", returned)
    })
}

struct OnCard(Arc<CardPicture>);

impl VideoImages for OnCard {
    fn device(&self) -> u64 {
        self.0.device()
    }

    fn images(&self) -> [u64; 2] {
        self.0.images()
    }

    fn memory(&self) -> Arc<dyn Any + Send + Sync> {
        self.0.memory()
    }

    fn prepared(&self) -> &OnceLock<Box<dyn Any + Send + Sync>> {
        self.0.prepared()
    }
}

/// The samples are shared, not copied.
fn convert(picture: &Picture, pixels: &Samples, frame_id: u64) -> VideoFrame {
    let plane = |plane: &Plane| VideoPlane {
        data: plane.data.clone(),
        width: plane.width,
        height: plane.height,
        bytes_per_row: plane.bytes_per_row,
    };
    VideoFrame {
        stream_id: 0,
        frame_id,
        planes: pixels.planes.each_ref().map(plane),
        images: pixels.card.clone().map(|images| Arc::new(OnCard(images)) as Arc<dyn VideoImages>),
        two_byte_samples: pixels.samples.are_two_bytes,
        sample_scale: pixels.samples.scale,
        to_rgb: pixels.to_rgb,
        to_stored: picture.turn.to_stored(),
        alpha: pixels.alpha.as_ref().map(|alpha| VideoAlpha {
            plane: plane(&alpha.plane),
            two_byte_samples: alpha.samples.are_two_bytes,
            sample_scale: alpha.samples.scale,
            is_premultiplied: alpha.is_premultiplied,
        }),
    }
}
