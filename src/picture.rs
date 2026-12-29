//! The video, image or cover in the window: how large it is, which part of it is seen, and what is under its
//! transparent parts.
//!
//! All lengths are in pixels of the screen.

use crate::theme::{Color, parse_color};
use gpui::*;
use pdplay_engine::{
    ffmpeg::CardPicture,
    picture::{Content, Drawing, Picture, Pixels as Samples, Plane},
    turn::Matrix,
};
use std::{
    any::Any,
    cell::Cell,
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

/// GPUI keeps the pixels of each stream on the graphics card while it is drawn: a picture that is drawn as a whole, what
/// the pipette looks at, and each part of a giant one, by its copy, row and column.
const WHOLE: u64 = 0;
const LOOK: u64 = 1;
const PARTS: u64 = 1 << 63;

/// All of a frame.
const WHOLE_PART: Bounds<f32> = Bounds { origin: Point { x: 0.0, y: 0.0 }, size: Size { width: 1.0, height: 1.0 } };

/// How many pixels a part of a giant picture has in each direction.
const PART: u32 = 1024;
/// How many pixels around a part the graphics card gets too, to blend those at its edge as in the whole. As many as a
/// color may belong to.
const AROUND: u32 = 4;

/// A picture that is ready to be shown.
struct Frame {
    /// As the engine gave it.
    picture: Arc<Picture>,
    /// As GPUI takes it. Of a drawing this is a part, drawn for some size.
    frame: Arc<VideoFrame>,
    drawn: Option<Drawn>,
    /// Whether it is given to the graphics card in parts, and never as a whole.
    is_giant: bool,
}

struct Drawn {
    whole: Size<f64>,
    part: Bounds<f64>,
}

pub struct PictureView {
    pub background: Background,
    /// Whether the pixels of what is made larger are seen as squares.
    pub is_pixelated: bool,
    /// The size of the picture in its own pixels, and the place that it fills until it is zoomed or moved.
    given: Option<(Size<f64>, Bounds<f64>)>,
    zoom: Option<Zoom>,
    drag: Option<Drag>,
    frame: Option<Frame>,
    /// The drawing that is being drawn.
    drawing: Option<(Arc<Picture>, Task<()>)>,
    /// How many frames GPUI was given.
    count: u64,
    /// How many parts of giant pictures the pipette has looked at.
    looks: Cell<u64>,
}

impl PictureView {
    pub fn new(background: Background) -> Self {
        Self {
            background,
            is_pixelated: false,
            given: None,
            zoom: None,
            drag: None,
            frame: None,
            drawing: None,
            count: 0,
            looks: Cell::new(0),
        }
    }

    /// Another file is shown from now on.
    pub fn start_anew(&mut self) {
        *self = Self {
            is_pixelated: self.is_pixelated,
            count: self.count,
            looks: self.looks.clone(),
            ..Self::new(self.background)
        };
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
            Content::Pixels(pixels) if !self.has(picture) => {
                let is_too_large =
                    largest_side(window).is_some_and(|largest| picture.width.max(picture.height) > largest);
                self.set_frame(picture.clone(), picture, pixels, None, is_too_large || picture.is_giant());
            }
            Content::Pixels(_) => {}
            Content::Drawing(drawing) => self.draw(picture, drawing, window, cx),
        }
    }

    fn has(&self, picture: &Arc<Picture>) -> bool {
        self.frame.as_ref().is_some_and(|frame| Arc::ptr_eq(&frame.picture, picture))
    }

    /// `shown` is the picture itself or how it was drawn.
    fn set_frame(
        &mut self,
        picture: Arc<Picture>,
        shown: &Picture,
        pixels: &Samples,
        drawn: Option<Drawn>,
        is_giant: bool,
    ) {
        self.count += 1;
        let frame = Arc::new(convert(shown, pixels, (WHOLE, self.count), false));
        self.frame = Some(Frame { picture, frame, drawn, is_giant });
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
                    view.set_frame(shown, &picture, pixels, Some(Drawn { whole: area.size, part }), false);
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
        let scale = f64::from(window.scale_factor());
        let to_window = |length: f64| px((length / scale) as f32);
        let [first, second] = self.background.colors();
        let background = VideoBackground { origin: area.origin.map(to_window), first, second, square: SQUARE };
        if frame.is_giant {
            for (bounds, frame, part) in self.parts(&frame.picture, area, window) {
                let part = part.map(|at| at as f32);
                window.paint_surface(bounds.map(to_window), Arc::new(frame), part, self.is_pixelated, background);
            }
            return;
        }
        // A drawing has no pixels of its own.
        let is_pixelated = self.is_pixelated && frame.drawn.is_none();
        window.paint_surface(bounds.map(to_window), frame.frame.clone(), WHOLE_PART, is_pixelated, background);
    }

    /// The parts of a giant picture that are seen when it fills this area: where each is on the screen, a frame with it
    /// and what of that frame is shown there.
    fn parts(
        &self,
        picture: &Picture,
        area: Bounds<f64>,
        window: &Window,
    ) -> Vec<(Bounds<f64>, VideoFrame, Bounds<f64>)> {
        let to_stored = picture.turn.to_stored();
        let stored = size(f64::from(picture.width), f64::from(picture.height));
        let seen = window.viewport_size().map(|length| (f64::from(length) * f64::from(window.scale_factor())).ceil());
        let seen = Bounds::new(Point::default(), seen).intersect(&area);
        if seen.is_empty() {
            return Vec::new();
        }
        // How many pixels of the screen one of the picture takes.
        let shown = turned(to_stored, Bounds::new(Point::default(), area.size)).size;
        let scale = (shown.width / stored.width).max(shown.height / stored.height);
        // The smallest copy that is not made larger.
        let copies = picture.copies();
        let Some(copy) = copies.iter().rev().find(|copy| f64::from(copy.step) * scale <= 1.0).or(copies.first()) else {
            return Vec::new();
        };
        let is_smoothed = f64::from(copy.step) * scale < 1.0;
        // From 0 to 1 in the whole picture to pixels of the copy.
        let whole = stored.map(|length| length / f64::from(copy.step));
        // Between a place on the screen and the one in the copy.
        let in_copy = |bounds: Bounds<f64>| {
            let place = Bounds::new(bounds.origin - area.origin, bounds.size);
            let place = turned(to_stored, scaled(place, size(1.0 / area.size.width, 1.0 / area.size.height)));
            scaled(place, whole)
        };
        let on_screen = |bounds: Bounds<f64>| {
            let place = scaled(bounds, size(1.0 / whole.width, 1.0 / whole.height));
            let place = scaled(turned(back(to_stored), place), area.size);
            Bounds::new(place.origin + area.origin, place.size)
        };
        let wanted = in_copy(seen);
        let numbers = |from: f64, to: f64, length: u32| {
            let last = (length - 1) / PART;
            ((from.max(0.0) as u32) / PART).min(last)..=((to.max(0.0) as u32) / PART).min(last)
        };
        let end = wanted.bottom_right();
        let mut parts = Vec::new();
        for row in numbers(wanted.origin.y, end.y, copy.height) {
            for column in numbers(wanted.origin.x, end.x, copy.width) {
                let edges = |number: u32, length: f64| {
                    let start = f64::from(number * PART);
                    (start, (start + f64::from(PART)).min(length))
                };
                let ((left, right), (top, bottom)) = (edges(column, whole.width), edges(row, whole.height));
                let own = on_screen(Bounds::from_corners(point(left, top), point(right, bottom)));
                // Neighbours share these edges, and what lies there is found again from them, so nothing is moved.
                let own = Bounds::from_corners(own.origin.map(f64::round), own.bottom_right().map(f64::round));
                let own = own.intersect(&seen);
                if own.is_empty() {
                    continue;
                }
                let around = |number: u32, length: u32| {
                    (number * PART).saturating_sub(AROUND)..((number + 1) * PART + AROUND).min(length)
                };
                let (x, y) = (around(column, copy.width), around(row, copy.height));
                let Some(part) = picture.part(copy, x.clone(), y.clone()) else { continue };
                let Some(pixels) = part.pixels() else { continue };
                let place = in_copy(own);
                let from = point(f64::from(x.start), f64::from(y.start));
                let place = Bounds::new(place.origin - from, place.size);
                let place = scaled(place, size(1.0 / f64::from(part.width), 1.0 / f64::from(part.height)));
                let stream = PARTS | u64::from(copy.step.ilog2()) << 48 | u64::from(row) << 24 | u64::from(column);
                let frame = convert(&part, pixels, (stream, self.count), is_smoothed);
                parts.push((own, frame, turned(back(to_stored), place)));
            }
        }
        parts
    }

    /// The part of a giant picture around these pixels of it, as it is shown, and where that part begins.
    fn part_around(&self, picture: &Picture, wanted: Bounds<i32>) -> Option<(VideoFrame, Point<i32>)> {
        let to_stored = picture.turn.to_stored();
        let (width, height) = picture.turn.size((picture.width, picture.height));
        let (shown, stored) = (size(width, height), size(picture.width, picture.height));
        let (shown, stored) = (shown.map(f64::from), stored.map(f64::from));
        let place = scaled(wanted.map(f64::from), size(1.0 / shown.width, 1.0 / shown.height));
        let place = scaled(turned(to_stored, place), stored);
        let range = |from: f64, to: f64, length: u32| {
            let start = (from.round().max(0.0) as u32).saturating_sub(AROUND) / AROUND * AROUND;
            start..(to.round().max(0.0) as u32).saturating_add(AROUND).min(length)
        };
        let end = place.bottom_right();
        let (x, y) = (range(place.origin.x, end.x, picture.width), range(place.origin.y, end.y, picture.height));
        if x.is_empty() || y.is_empty() {
            return None;
        }
        let corners = [(x.start, y.start), (x.end, y.end)].map(|(x, y)| point(f64::from(x), f64::from(y)));
        let place = scaled(Bounds::from_corners(corners[0], corners[1]), size(1.0 / stored.width, 1.0 / stored.height));
        let place = scaled(turned(back(to_stored), place), shown);
        let part = picture.part(picture.copies().first()?, x, y)?;
        self.looks.set(self.looks.get() + 1);
        let frame = convert(&part, part.pixels()?, (LOOK, self.looks.get()), false);
        Some((frame, place.origin.map(|at| at.round() as i32)))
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
        let ((Frame { picture, frame, is_giant, .. }, bounds), area) = (self.shown()?, self.area()?);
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
            let (origin, whole) = (pixel + point(from, from), size(side, side));
            let (frame, origin) = if *is_giant {
                let (part, start) = self.part_around(picture, Bounds::new(origin, whole))?;
                (Arc::new(part), origin - start)
            } else {
                (frame.clone(), origin)
            };
            window.read_video_frame(frame, origin, whole.map(DevicePixels), background).ok()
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

/// Takes a place in the shown picture to the one in the stored picture, both from 0 to 1.
fn turned(matrix: Matrix, place: Bounds<f64>) -> Bounds<f64> {
    let [[a, b], [c, d]] = matrix.map(|row| row.map(f64::from));
    let turn = |at: Point<f64>, middle: Size<f64>| {
        let (x, y) = (at.x - middle.width, at.y - middle.height);
        (a * x + b * y, c * x + d * y)
    };
    let middle = size(0.5, 0.5);
    let ((x, y), (to_x, to_y)) = (turn(place.origin, middle), turn(place.bottom_right(), middle));
    Bounds::from_corners(point(x.min(to_x) + 0.5, y.min(to_y) + 0.5), point(x.max(to_x) + 0.5, y.max(to_y) + 0.5))
}

/// The way back of a turn.
fn back([[a, b], [c, d]]: Matrix) -> Matrix {
    [[a, c], [b, d]]
}

fn scaled(place: Bounds<f64>, by: Size<f64>) -> Bounds<f64> {
    let Bounds { origin, size: own } = place;
    Bounds::new(point(origin.x * by.width, origin.y * by.height), size(own.width * by.width, own.height * by.height))
}

/// The samples are shared, not copied. `stream` and `number` say which frame it is.
fn convert(picture: &Picture, pixels: &Samples, (stream, number): (u64, u64), is_smoothed: bool) -> VideoFrame {
    let plane = |plane: &Plane| VideoPlane {
        data: plane.data.clone(),
        width: plane.width,
        height: plane.height,
        bytes_per_row: plane.bytes_per_row,
    };
    VideoFrame {
        stream_id: stream,
        frame_id: number,
        planes: pixels.planes.each_ref().map(plane),
        images: pixels.card.clone().map(|images| Arc::new(OnCard(images)) as Arc<dyn VideoImages>),
        two_byte_samples: pixels.samples.are_two_bytes,
        sample_scale: pixels.samples.scale,
        to_rgb: pixels.to_rgb,
        to_stored: picture.turn.to_stored(),
        is_smoothed,
        alpha: pixels.alpha.as_ref().map(|alpha| VideoAlpha {
            plane: plane(&alpha.plane),
            two_byte_samples: alpha.samples.are_two_bytes,
            sample_scale: alpha.samples.scale,
            is_premultiplied: alpha.is_premultiplied,
        }),
    }
}
