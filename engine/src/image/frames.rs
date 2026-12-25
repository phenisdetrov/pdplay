//! The frames of an image as a stream: a packet is a whole frame, and only the first one is a keyframe, since the
//! others may be changes to the ones before them.

use super::{Format, HELD, SHOWN, decoder, jpeg_xl, limit, measure::Measures};
use crate::{
    error::Error,
    file::Held,
    picture::Picture,
    stream::{Packet, Received, Stream},
    turn::Turn,
};
use ::image::{
    AnimationDecoder, ColorType, DynamicImage, ImageDecoder, ImageFormat,
    codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder},
};
use std::{fs::File, io::BufReader, path::Path, sync::Arc};

/// A frame as `Picture::of_bytes` takes it.
pub struct Raster {
    pub bytes: Vec<u8>,
    pub channels: usize,
    pub size: (u32, u32),
    pub is_premultiplied: bool,
}

/// A frame in its place.
#[derive(Clone)]
pub struct Placed {
    raster: Arc<Raster>,
    time: f64,
    duration: f64,
}

/// Decodes one frame after another.
pub type Rasters = Box<dyn Iterator<Item = Result<Raster, Error>> + Send>;

pub struct Frames {
    held: Arc<Held>,
    format: Format,
    turn: Turn,
    measures: Measures,
    /// Of all frames, or `None` when they have to be decoded from the beginning again.
    rasters: Option<Rasters>,
    next: usize,
    next_time: f64,
    sent: Option<Placed>,
    has_ended: bool,
}

impl Frames {
    pub fn new(held: Arc<Held>, format: Format, turn: Turn, measures: Measures) -> Result<Self, Error> {
        let rasters = Some(start(held.path(), format)?);
        Ok(Self { held, format, turn, measures, rasters, next: 0, next_time: 0.0, sent: None, has_ended: false })
    }
}

fn start(path: &Path, format: Format) -> Result<Rasters, Error> {
    let Format::Common(format) = format else { return jpeg_xl::rasters(path) };
    let file = || File::open(path).map(BufReader::new).map_err(Error::of("File::open"));
    match format {
        ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(file()?).map_err(Error::of("GifDecoder::new"))?;
            limit(&mut decoder, HELD)?;
            Ok(animation(decoder))
        }
        ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(file()?).map_err(Error::of("WebPDecoder::new"))?;
            let is_animated = decoder.has_animation();
            limit(&mut decoder, if is_animated { HELD } else { SHOWN })?;
            if is_animated { Ok(animation(decoder)) } else { still(decoder) }
        }
        ImageFormat::Png => {
            let mut decoder = PngDecoder::new(file()?).map_err(Error::of("PngDecoder::new"))?;
            let is_animated = decoder.is_apng().map_err(Error::of("PngDecoder::is_apng"))?;
            limit(&mut decoder, if is_animated { HELD } else { SHOWN })?;
            if !is_animated {
                return still(decoder);
            }
            Ok(animation(decoder.apng().map_err(Error::of("PngDecoder::apng"))?))
        }
        format => {
            let mut decoder = decoder(path, format)?;
            limit(&mut decoder, SHOWN)?;
            still(decoder)
        }
    }
}

fn still(decoder: impl ImageDecoder) -> Result<Rasters, Error> {
    use ColorType::*;
    let image = DynamicImage::from_decoder(decoder).map_err(Error::of("DynamicImage::from_decoder"))?;
    let image = match image.color() {
        L8 | La8 | Rgb8 | Rgba8 => image,
        color if color.has_alpha() => DynamicImage::ImageRgba8(image.into_rgba8()),
        _ => DynamicImage::ImageRgb8(image.into_rgb8()),
    };
    let (size, channels) = ((image.width(), image.height()), image.color().channel_count().into());
    let raster = Raster { bytes: image.into_bytes(), channels, size, is_premultiplied: false };
    Ok(Box::new(std::iter::once(Ok(raster))))
}

fn animation<'a>(decoder: impl AnimationDecoder<'a> + 'static) -> Rasters
where
    'a: 'static,
{
    struct Animation(::image::Frames<'static>);

    // SAFETY: the decoders of animations here own plain data and a file.
    unsafe impl Send for Animation {}

    impl Iterator for Animation {
        type Item = Result<Raster, Error>;

        fn next(&mut self) -> Option<Self::Item> {
            let frame = self.0.next()?.map_err(Error::of("Frames::next"));
            Some(frame.map(|frame| {
                let image = frame.into_buffer();
                Raster { size: image.dimensions(), channels: 4, bytes: image.into_raw(), is_premultiplied: false }
            }))
        }
    }

    Box::new(Animation(decoder.into_frames()))
}

impl Stream for Frames {
    type Data = Placed;
    type Frame = Placed;
    type Item = Picture;

    fn read(&mut self) -> Result<Option<Packet<Self::Data>>, Error> {
        let rasters = match &mut self.rasters {
            Some(rasters) => rasters,
            None => self.rasters.insert(start(self.held.path(), self.format)?),
        };
        let Some(raster) = rasters.next().transpose()? else { return Ok(None) };
        let (place, time) = (self.next, self.next_time);
        let length = self.measures.frames.get(place).copied().unwrap_or_default();
        self.next += 1;
        self.next_time += length.seconds;
        Ok(Some(Packet {
            data: Some(Placed { raster: Arc::new(raster), time, duration: length.seconds }),
            is_key: place == 0,
            decoded_at: Some(time),
            played_at: Some(time),
            duration: length.seconds,
            stream: 0,
            place: place as i64,
            is_sound: false,
            bytes: length.bytes,
        }))
    }

    fn seek(&mut self, _seconds: f64) -> Result<(), Error> {
        (self.rasters, self.next, self.next_time) = (None, 0, 0.0);
        Ok(())
    }

    /// A packet is a whole picture, so not many of them may be kept.
    fn has_one_start(&self) -> bool {
        true
    }

    fn send(&mut self, frame: Option<&Self::Data>) -> Result<(), Error> {
        self.sent = frame.cloned();
        self.has_ended = frame.is_none();
        Ok(())
    }

    fn receive(&mut self) -> Result<Received<Self::Frame>, Error> {
        Ok(match self.sent.take() {
            Some(frame) => Received::Frame { time: Some(frame.time), duration: frame.duration, frame },
            None if self.has_ended => Received::End,
            None => Received::Hungry,
        })
    }

    fn flush(&mut self) {
        (self.sent, self.has_ended) = (None, false);
    }

    fn finish(&mut self, frame: Self::Frame, time: f64, duration: f64) -> Result<Picture, Error> {
        let Raster { bytes, channels, size, is_premultiplied } = &*frame.raster;
        let picture = Picture::of_bytes(bytes, *channels, *size, *is_premultiplied);
        Ok(Picture { time, duration, turn: self.turn, has_alpha: self.measures.has_alpha, ..picture })
    }
}
