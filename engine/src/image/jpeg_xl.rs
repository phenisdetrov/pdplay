//! JPEG XL, which `image` does not decode.

use super::{
    HELD, check_size, exif,
    frames::{Raster, Rasters},
    measure::{Length, Measures},
};
use crate::{
    description::{Description, StreamDescription, StreamKind},
    error::Error,
    ffmpeg, profile,
};
use jxl_oxide::{
    AuxBoxData, EnumColourEncoding, ExtraChannelType, InitializeResult, JxlImage, RenderingIntent,
    color::{ColourEncoding, WhitePoint},
};
use std::{fs::File, io::Read, path::Path};

/// `start` is how the file starts.
pub fn recognize(start: &[u8], path: &Path) -> bool {
    // The second kind starts with two bytes that may start anything.
    start.starts_with(b"\0\0\0\x0cJXL \r\n\x87\n") || (start.starts_with(b"\xff\n") && has_header(path))
}

/// Reads no more than that takes.
pub fn has_header(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else { return false };
    let mut image = JxlImage::builder().build_uninit();
    let mut piece = [0; 4096];
    loop {
        let length = file.read(&mut piece).unwrap_or(0);
        if length == 0 || image.feed_bytes(&piece[..length]).is_err() {
            return false;
        }
        match image.try_init() {
            Ok(InitializeResult::NeedMoreData(more)) => image = more,
            Ok(InitializeResult::Initialized(_)) => return true,
            Err(_) => return false,
        }
    }
}

fn open(path: &Path) -> Result<JxlImage, Error> {
    let image = JxlImage::builder().open(path).map_err(Error::of("JxlImage::open"))?;
    check_size((image.width(), image.height()), HELD)?;
    Ok(image)
}

fn has_alpha(image: &JxlImage) -> bool {
    image.image_header().metadata.ec_info.iter().any(|channel| channel.is_alpha())
}

pub fn measure(path: &Path) -> Result<Measures, Error> {
    let image = open(path)?;
    let Some(animation) = &image.image_header().metadata.animation else {
        return Ok(Measures { has_alpha: has_alpha(&image), frames: Vec::new() });
    };
    let tick = f64::from(animation.tps_denominator) / f64::from(animation.tps_numerator);
    let mut start = 0;
    let frames = (0..image.num_loaded_keyframes()).map(|frame| {
        // Those that are not shown by themselves belong to the next one that is.
        let end = image.frame_by_keyframe(frame).map_or(start, |frame| frame.index() + 1);
        let parts = (start..end).filter_map(|part| image.frame(part));
        start = end;
        let ticks = image.frame_header(frame).map_or(0, |header| header.duration);
        Length { seconds: f64::from(ticks) * tick, bytes: parts.map(|part| part.toc().total_byte_size() as u64).sum() }
    });
    let frames = frames.collect();
    Ok(Measures { has_alpha: has_alpha(&image), frames })
}

pub fn rasters(path: &Path) -> Result<Rasters, Error> {
    let mut image = open(path)?;
    image.request_color_encoding(EnumColourEncoding::srgb(RenderingIntent::Relative));
    // An image without a single frame is damaged; the decoder says how.
    let count = image.num_loaded_keyframes().max(1);
    Ok(Box::new((0..count).map(move |frame| raster(&image, frame))))
}

fn raster(image: &JxlImage, frame: usize) -> Result<Raster, Error> {
    let frame = image.render_frame(frame).map_err(Error::of("JxlImage::render_frame"))?;
    let mut stream = frame.stream();
    let (size, channels) = ((stream.width(), stream.height()), stream.channels() as usize);
    let mut bytes = vec![0u8; size.0 as usize * size.1 as usize * channels];
    stream.write_to_buffer(&mut bytes);
    let mut kinds = frame.extra_channels().0.iter().map(|channel| channel.ty());
    let is_premultiplied = kinds.any(|kind| matches!(kind, ExtraChannelType::Alpha { alpha_associated: true }));
    Ok(Raster { bytes, channels, size, is_premultiplied })
}

pub fn describe(path: &Path) -> Result<Description, Error> {
    let image = open(path)?;
    let metadata = &image.image_header().metadata;
    let bits = metadata.bit_depth.bits_per_sample();
    // The names that ffmpeg has for the same.
    let pixels = match (metadata.grayscale(), has_alpha(&image), bits) {
        (true, false, 8) => "gray".to_owned(),
        (true, false, _) => format!("gray{bits}"),
        (true, true, _) => format!("ya{bits}"),
        (false, false, 8 | 16) => format!("rgb{}", bits * 3),
        (false, true, 8) => "rgba".to_owned(),
        (false, true, 16) => "rgba64".to_owned(),
        (false, false, _) => format!("gbrp{bits}"),
        (false, true, _) => format!("gbrap{bits}"),
    };
    let encoding = &metadata.colour_encoding;
    let color_space = match image.original_icc() {
        Some(profile) => profile::name(profile),
        None => encoding.cicp().and_then(|[primaries, transfer, ..]| {
            // P3 has two numbers, one for each of its white points.
            let is_display =
                matches!(encoding, ColourEncoding::Enum(encoding) if encoding.white_point == WhitePoint::D65);
            let primaries = if primaries == 11 && is_display { 12 } else { primaries };
            ffmpeg::color_space_of_numbers(primaries, transfer)
        }),
    };
    let exif = match image.aux_boxes().first_exif() {
        Ok(AuxBoxData::Data(data)) => {
            exif::of_data(data.payload().get(data.tiff_header_offset() as usize..).unwrap_or_default())
        }
        _ => Vec::new(),
    };
    let stream = StreamDescription {
        kind: StreamKind::Image,
        size: Some((image.width(), image.height())),
        pixel_format: Some(pixels),
        color_space,
        ..Default::default()
    };
    Ok(Description { exif, streams: vec![stream], ..Default::default() })
}
