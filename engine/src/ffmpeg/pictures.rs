//! The pictures of a file as a stream.

use super::{
    Card, Frame, Owned, Packet,
    card::{self, Copies},
    decoder::{Decoder, Output},
    ffi,
    input::Input,
    is_ok,
};
use crate::{
    error::Error,
    picture::{Alpha, Content, Picture, Pixels, Plane, RGB, Samples},
    stream::{self, Received, Stream},
    turn::Turn,
};
use std::{ffi::c_int, mem::MaybeUninit, ptr, sync::Arc};

/// How long a picture lasts when the file does not say it.
const DURATION: f64 = 0.04;

pub(super) struct Pictures {
    input: Input,
    decoder: Decoder,
    /// Set as long as the card decodes.
    card: Option<Card>,
    copies: Copies,
}

/// A frame as the decoder gives it, and what is in it.
pub(super) struct Decoded {
    frame: Arc<Frame>,
    alpha: Option<Arc<Frame>>,
    info: ffi::Picture,
}

// SAFETY: `info` points into the frames, which are not changed after they were decoded.
unsafe impl Send for Decoded {}
unsafe impl Sync for Decoded {}

impl Pictures {
    pub fn new(input: Input, card: Option<&Card>) -> Result<Self, Error> {
        let card = card.filter(|card| !card.is_lost());
        let decoder = Decoder::open(&input, ffi::PICTURES, card)?;
        let card = card.filter(|_| decoder.is_on_card()).cloned();
        Ok(Self { input, decoder, card, copies: Copies::default() })
    }

    fn describe(&self, frame: &Frame, alpha: Option<&Frame>) -> Result<ffi::Picture, Error> {
        if self.card.is_some() {
            return card::describe(&self.decoder, frame);
        }
        describe(self.decoder.raw(), frame, alpha)
    }
}

impl Stream for Pictures {
    type Data = Packet;
    type Frame = Arc<Decoded>;
    type Item = Picture;

    fn read(&mut self) -> Result<Option<stream::Packet<Packet>>, Error> {
        self.input.read(ffi::PICTURES)
    }

    fn seek(&mut self, seconds: f64) -> Result<(), Error> {
        self.input.seek(seconds)
    }

    fn keyframe(&self, seconds: f64) -> Option<usize> {
        self.input.keyframe(seconds)
    }

    fn send(&mut self, packet: Option<&Packet>) -> Result<(), Error> {
        self.decoder.send(packet)
    }

    fn receive(&mut self) -> Result<Received<Self::Frame>, Error> {
        if self.card.as_ref().is_some_and(Card::is_lost) {
            return Err(card::failure("Card::lose"));
        }
        Ok(match self.decoder.receive()? {
            Output::Frame(frame, alpha) => {
                let info = self.describe(&frame, alpha.as_ref())?;
                let shown_for = [info.duration, self.input.info.picture_duration].into_iter().find(|time| *time > 0.0);
                Received::Frame {
                    time: Some(info.time).filter(|time| !time.is_nan()),
                    duration: shown_for.unwrap_or(DURATION),
                    frame: Arc::new(Decoded { frame: Arc::new(frame), alpha: alpha.map(Arc::new), info }),
                }
            }
            Output::Hungry => Received::Hungry,
            Output::End => Received::End,
        })
    }

    fn flush(&mut self) {
        self.decoder.flush();
    }

    fn leave_out(&mut self, leave_out: bool) {
        self.decoder.leave_out(leave_out);
    }

    fn finish(&mut self, frame: Self::Frame, time: f64, duration: f64) -> Result<Picture, Error> {
        let mut picture = match &self.card {
            Some(card) => {
                let pixels = self.copies.copy(card, &frame.frame, &frame.info)?;
                self::picture(&frame.info, false, pixels)
            }
            None => in_memory(&frame),
        };
        (picture.time, picture.duration) = (time, duration);
        Ok(picture)
    }

    fn is_finished(&self, picture: &Picture, is_patient: bool) -> Result<bool, Error> {
        let card = picture.pixels().and_then(|pixels| pixels.card.as_ref());
        card.map_or(Ok(true), |picture| picture.is_there(is_patient))
    }

    fn fall_back(&mut self) -> Result<bool, Error> {
        if self.card.take().is_none() {
            return Ok(false);
        }
        self.copies = Copies::default();
        self.decoder = Decoder::open(&self.input, ffi::PICTURES, None)?;
        Ok(true)
    }
}

fn describe(decoder: *const ffi::Decoder, frame: &Frame, alpha: Option<&Frame>) -> Result<ffi::Picture, Error> {
    let mut picture = MaybeUninit::uninit();
    let alpha = alpha.map_or(ptr::null_mut(), Owned::get);
    if !is_ok(unsafe { ffi::pd_picture_describe(decoder, frame.get(), alpha, picture.as_mut_ptr()) }) {
        return Err(Error::new("pd_picture_describe", "unsupported pixel format"));
    }
    // SAFETY: it is filled when the call succeeds.
    Ok(unsafe { picture.assume_init() })
}

/// The image of a HEIF file.
pub fn heif_image(input: &Input) -> Result<Picture, Error> {
    let (mut frame, mut alpha) = (ptr::null_mut(), ptr::null_mut());
    let frame = super::with_reason(|reason| {
        let code = unsafe { ffi::pd_heif_decode(input.raw(), &mut frame, &mut alpha, reason) };
        Owned::new(frame, ffi::pd_frame_free).filter(|_| is_ok(code))
    })?;
    let alpha = Owned::new(alpha, ffi::pd_frame_free);
    let info = describe(ptr::null(), &frame, alpha.as_ref())?;
    Ok(in_memory(&Decoded { frame: Arc::new(frame), alpha: alpha.map(Arc::new), info }))
}

/// How the file says to turn a picture.
pub fn turn([a, b, c, d]: [f32; 4]) -> Turn {
    Turn::of_matrix([[a, b], [c, d]])
}

fn picture(info: &ffi::Picture, has_alpha: bool, pixels: Pixels) -> Picture {
    let size = (info.width as u32, info.height as u32);
    let (pixel_aspect, turn) = (info.pixel_aspect, turn(info.turn));
    Picture { pixel_aspect, turn, ..Picture::new(size, has_alpha, Content::Pixels(pixels)) }
}

/// A plane whose samples are not used.
fn blank() -> Plane {
    Plane { data: Arc::new([0u8; 2]), width: 1, height: 1, bytes_per_row: 2 }
}

fn in_memory(decoded: &Decoded) -> Picture {
    let Decoded { frame, alpha, info } = decoded;
    let is_gray = info.is_gray != 0;
    let plane = |index: usize| {
        // The factors of the colors of a gray picture are 0.
        if is_gray && index > 0 { blank() } else { plane(frame, &info.planes[index], index, info.samples) }
    };
    let alpha = (info.has_alpha != 0).then(|| transparency(alpha.as_ref().unwrap_or(frame), info)).flatten();
    // A palette always has a place for alpha.
    let has_alpha = info.has_alpha != 0 && (info.is_palette == 0 || alpha.is_some());
    let planes = [plane(0), plane(1), plane(2)];
    let pixels = Pixels {
        planes,
        card: None,
        samples: samples(info.samples),
        to_rgb: to_rgb(info),
        alpha,
        copies: Arc::default(),
    };
    picture(info, has_alpha, pixels).prepared()
}

/// How the samples are written once they are in a plane of the engine.
pub fn samples(raw: ffi::Samples) -> Samples {
    // What has to be unpacked gets two bytes and loses its shift.
    let shift = if raw.is_plain != 0 { raw.shift } else { 0 };
    let are_two_bytes = raw.is_plain == 0 || raw.depth + shift > 8;
    let largest = largest(raw);
    Samples { are_two_bytes, scale: if are_two_bytes { 65535.0 } else { 255.0 } / largest as f32 }
}

/// The largest value of such a sample in a plane of the engine.
fn largest(raw: ffi::Samples) -> u32 {
    let shift = if raw.is_plain != 0 { raw.shift } else { 0 };
    ((1u32 << raw.depth) - 1) << shift
}

/// The bytes of a plane inside a frame.
struct Bytes {
    _frame: Arc<Frame>,
    start: *const u8,
    length: usize,
}

// SAFETY: they are not changed any more and live as long as the frame.
unsafe impl Send for Bytes {}
unsafe impl Sync for Bytes {}

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.start, self.length) }
    }
}

fn plane(frame: &Arc<Frame>, raw: &ffi::Plane, component: usize, samples: ffi::Samples) -> Plane {
    let (width, height) = (raw.width as u32, raw.height as u32);
    if samples.is_plain != 0 {
        let row = width as usize * if self::samples(samples).are_two_bytes { 2 } else { 1 };
        // The last row may be shorter than the others.
        let length = raw.bytes_per_row as usize * (height as usize - 1) + row;
        let data = Bytes { _frame: frame.clone(), start: raw.data, length };
        return Plane { data: Arc::new(data), width, height, bytes_per_row: raw.bytes_per_row as u32 };
    }
    let mut unpacked = vec![0u16; width as usize * height as usize];
    unsafe { ffi::pd_plane_unpack(frame.get(), component as c_int, unpacked.as_mut_ptr()) };
    let data: Vec<u8> = unpacked.iter().flat_map(|sample| sample.to_le_bytes()).collect();
    Plane { data: Arc::new(data), width, height, bytes_per_row: width * 2 }
}

/// `None` when nothing is transparent.
fn transparency(frame: &Arc<Frame>, info: &ffi::Picture) -> Option<Alpha> {
    let samples = samples(info.alpha_samples);
    let plane = plane(frame, &info.alpha, info.alpha_component as usize, info.alpha_samples);
    let largest = largest(info.alpha_samples);
    let mut rows = (*plane.data).as_ref().chunks(plane.bytes_per_row as usize);
    let width = plane.width as usize;
    let is_opaque = if samples.are_two_bytes {
        let largest = (largest as u16).to_le_bytes();
        rows.all(|row| row[..width * 2].as_chunks().0.iter().all(|sample| *sample == largest))
    } else {
        // Without a break in the middle this takes many bytes at a time.
        rows.all(|row| row[..width].iter().fold(255, |least, sample| least.min(*sample)) as u32 >= largest)
    };
    (!is_opaque).then(|| Alpha { plane, samples, is_premultiplied: info.is_premultiplied != 0 })
}

/// What turns the samples of a picture into RGB.
pub fn to_rgb(info: &ffi::Picture) -> [[f32; 4]; 3] {
    if info.is_rgb != 0 {
        let [red, green, blue] = RGB;
        return if info.is_bgr != 0 { [blue, green, red] } else { [red, green, blue] };
    }
    let largest = ((1u32 << info.samples.depth) - 1) as f64;
    let step = f64::powi(2.0, info.samples.depth - 8);
    // The offset and the span of the luma, then the span of the colors, as shares of the largest value.
    let (black, luma, color) = if info.full_range != 0 {
        (0.0, 1.0, 1.0)
    } else {
        (16.0 * step / largest, 219.0 * step / largest, 224.0 * step / largest)
    };
    let middle = 128.0 * step / largest;
    let y = 1.0 / luma;
    if info.is_gray != 0 {
        return [[y as f32, 0.0, 0.0, (-black * y) as f32]; 3];
    }
    let row = |cb: f64, cr: f64| {
        let (cb, cr) = (cb / color, cr / color);
        [y as f32, cb as f32, cr as f32, (-black * y - middle * (cb + cr)) as f32]
    };
    // The numbers are those of ffmpeg's AVColorSpace.
    let (red, blue) = match info.matrix {
        1 => (0.2126, 0.0722),
        4 => (0.30, 0.11),
        5 | 6 => (0.299, 0.114),
        7 => (0.212, 0.087),
        // The planes hold Cg and Co.
        8 => return [row(-1.0, 1.0), row(1.0, 0.0), row(-1.0, -1.0)],
        9 | 10 => (0.2627, 0.0593),
        // The file does not say it: small pictures come from the time of BT.601.
        _ if info.width < 1280 && info.height <= 576 => (0.299, 0.114),
        _ => (0.2126, 0.0722),
    };
    let green = 1.0 - red - blue;
    [
        row(0.0, 2.0 * (1.0 - red)),
        row(-2.0 * (1.0 - blue) * blue / green, -2.0 * (1.0 - red) * red / green),
        row(2.0 * (1.0 - blue), 0.0),
    ]
}
