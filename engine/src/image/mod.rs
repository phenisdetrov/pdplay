//! Images that ffmpeg does not read, or reads worse: still and animated ones, and drawings.

mod exif;
mod frames;
mod jpeg_xl;
mod measure;
mod svg;

pub use exif::of_file as exif;

use crate::{
    description::{Description, StreamDescription, StreamKind, Tag},
    error::{Error, catch},
    ffmpeg,
    file::{Held, Opened, start_of},
    picture::Picture,
    profile,
    stream::{Lead, Streamed},
    track::Advance,
    turn::Turn,
};
use ::image::{ImageDecoder, ImageFormat, ImageReader, Limits};
use frames::Frames;
use measure::measure;
use std::{
    fs::File,
    io::{BufReader, Cursor},
    path::Path,
    sync::Arc,
};

/// What a picture may take while it is decoded. A file that asks for more is damaged or made to harm: a few bytes are
/// enough to ask for all the memory.
const LARGEST: u64 = 4 << 30;

/// What a pixel takes in the player.
const SHOWN: u64 = 4;
/// What a pixel takes where the whole picture is held several times at once: in an animation the picture, the frame and
/// what is under it, in JPEG XL the numbers that the decoder counts with, in an SVG each use of the picture.
const HELD: u64 = 16;

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    /// What the `image` crate decodes.
    Common(ImageFormat),
    JpegXl,
    Svg,
}

impl Format {
    fn name(self) -> &'static str {
        match self {
            Self::Common(ImageFormat::Png) => "PNG",
            Self::Common(ImageFormat::Jpeg) => "JPEG",
            Self::Common(ImageFormat::Gif) => "GIF",
            Self::Common(ImageFormat::WebP) => "WebP",
            Self::Common(ImageFormat::Bmp) => "BMP",
            Self::Common(ImageFormat::Tiff) => "TIFF",
            Self::Common(ImageFormat::Ico) => "ICO",
            Self::Common(ImageFormat::Pnm) => "PNM",
            Self::Common(ImageFormat::Qoi) => "QOI",
            Self::Common(_) => "",
            Self::JpegXl => "JPEG XL",
            Self::Svg => "SVG",
        }
    }
}

/// `None` when it is not an image that is decoded here.
pub fn recognize(path: &Path) -> Option<Format> {
    let start = start_of(path);
    let common = ::image::guess_format(&start).ok().filter(ImageFormat::reading_enabled);
    common
        .map(Format::Common)
        .or_else(|| jpeg_xl::recognize(&start, path).then_some(Format::JpegXl))
        .or_else(|| svg::recognize(&start, path).then_some(Format::Svg))
}

/// Whether the beginning of the image is right.
pub fn can_open(path: &Path, format: Format) -> bool {
    match format {
        Format::Common(format) => reader(path, format).is_ok_and(|reader| reader.into_dimensions().is_ok()),
        Format::JpegXl => jpeg_xl::has_header(path),
        // Its root element has been seen.
        Format::Svg => true,
    }
}

pub fn open(held: &Arc<Held>, format: Format) -> Result<Opened, Error> {
    let path = held.path();
    if format == Format::Svg {
        return Ok(Opened::image(svg::open(path)?));
    }
    let measures = measure(path, format)?;
    let is_still = measures.frames.len() < 2;
    let duration: f64 = measures.frames.iter().map(|frame| frame.seconds).sum();
    // Damage shows here rather than on the screen.
    let frames = Frames::new(held.clone(), format, turn(path, format), measures)?;
    Ok(Opened {
        duration: Some(duration).filter(|duration| *duration > 0.0),
        sound_format: None,
        is_still,
        pictures: Some(Box::new(Streamed::new(frames, Lead::default()))),
        sound: None,
        cover: None,
        subtitles: None,
    })
}

/// The picture of an image that lies inside another file, of an animated one the first.
pub fn decode_cover(data: &[u8]) -> Result<Picture, Error> {
    catch("image::decode_cover", || {
        let nothing = || Error::new("image::decode_cover", "There is no picture");
        let held = Arc::new(Held::of_data(data)?);
        let format = recognize(held.path()).ok_or_else(nothing)?;
        let mut pictures = open(&held, format)?.pictures.ok_or_else(nothing)?;
        loop {
            match pictures.advance(&mut Vec::new())? {
                Advance::Item(picture) => return Ok(picture),
                Advance::First(_) | Advance::Nothing(_) => {}
                Advance::End => return Err(nothing()),
            }
        }
    })
}

fn reader(path: &Path, format: ImageFormat) -> Result<ImageReader<BufReader<File>>, Error> {
    let file = File::open(path).map_err(Error::of("File::open"))?;
    Ok(ImageReader::with_format(BufReader::new(file), format))
}

fn decoder(path: &Path, format: ImageFormat) -> Result<impl ImageDecoder, Error> {
    reader(path, format)?.into_decoder().map_err(Error::of("ImageReader::into_decoder"))
}

/// Has to come before anything is decoded.
fn check_size((width, height): (u32, u32), pixel: u64) -> Result<(), Error> {
    if (u64::from(width) * u64::from(height)).saturating_mul(pixel) <= LARGEST {
        return Ok(());
    }
    let largest = LARGEST >> 30;
    Err(Error::new("image::check_size", format!("The picture is {width}x{height}, which takes more than {largest} GB")))
}

/// A frame may say that it is larger than the picture.
fn limit(decoder: &mut impl ImageDecoder, pixel: u64) -> Result<(), Error> {
    let (width, height) = decoder.dimensions();
    check_size((width, height), pixel.max(decoder.color_type().bytes_per_pixel().into()))?;
    let mut limits = Limits::no_limits();
    // The picture, the frame, and what is under the frame.
    limits.max_alloc = Some(u64::from(width) * u64::from(height) * 4 * 3 + (256 << 20));
    decoder.set_limits(limits).map_err(Error::of("ImageDecoder::set_limits"))
}

/// How EXIF says to turn an image. JPEG XL says it by itself, and its decoder does it.
fn turn(path: &Path, format: Format) -> Turn {
    match format {
        // Its EXIF is among the fields of the image itself, which the decoder reads without the whole file.
        Format::Common(format @ ImageFormat::Tiff) => {
            let turn = decoder(path, format).ok().and_then(|mut decoder| decoder.orientation().ok());
            turn.map_or(Turn::default(), |turn| Turn::of_exif(turn.to_exif().into()))
        }
        Format::Common(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP) => exif::turn(path),
        _ => Turn::default(),
    }
}

// ---- what is written in it

pub fn describe(path: &Path, format: Format) -> Result<Description, Error> {
    let mut file = match format {
        Format::Common(format) => describe_common(path, format)?,
        Format::JpegXl => jpeg_xl::describe(path)?,
        Format::Svg => {
            let picture = svg::open(path)?;
            let size = Some((picture.width, picture.height));
            let image = StreamDescription { kind: StreamKind::Image, size, ..Default::default() };
            Description { streams: vec![image], ..Default::default() }
        }
    };
    (file.is_image, file.format) = (true, format.name().to_owned());
    Ok(file)
}

fn describe_common(path: &Path, format: ImageFormat) -> Result<Description, Error> {
    let mut decoder = decoder(path, format)?;
    let size = decoder.dimensions();
    let profile = decoder.icc_profile().ok().flatten();
    let (pixel_format, color_space) = pixels(path, format, size).unwrap_or_default();
    let image = StreamDescription {
        kind: StreamKind::Image,
        size: Some(turn(path, Format::Common(format)).size(size)),
        pixel_format,
        color_space: profile.as_deref().and_then(profile::name).or(color_space),
        ..Default::default()
    };
    let tags = if format == ImageFormat::Png { png_texts(path).unwrap_or_default() } else { Vec::new() };
    Ok(Description { tags, exif: exif::of_file(path), streams: vec![image], ..Default::default() })
}

/// How the pixels are written in the file and their color space. The decoders of images tell only how they give them,
/// so ffmpeg is asked.
fn pixels(path: &Path, format: ImageFormat, size: (u32, u32)) -> Option<(Option<String>, Option<String>)> {
    match format {
        // ffmpeg has no decoder for it.
        ImageFormat::Png => {
            let info = png::Decoder::new(BufReader::new(File::open(path).ok()?)).read_info().ok()?;
            Some((Some(png_pixels(info.info())), png_color_space(info.info())))
        }
        // ffmpeg gives the colors in place of the palette.
        ImageFormat::Gif => {
            let color_space = ffmpeg::describe_pixels(path, size).and_then(|(_, color_space)| color_space);
            Some((Some("pal8".to_owned()), color_space))
        }
        _ => ffmpeg::describe_pixels(path, size),
    }
}

/// The names that ffmpeg has for the same.
fn png_pixels(info: &png::Info) -> String {
    use png::ColorType::*;
    let bits = info.bit_depth as usize;
    match (info.color_type, bits) {
        (Indexed, _) => "pal8".to_owned(),
        (Grayscale, 8) => "gray".to_owned(),
        (Grayscale, 1) => "monob".to_owned(),
        (Grayscale, _) => format!("gray{bits}"),
        (GrayscaleAlpha, _) => format!("ya{bits}"),
        (Rgb, _) => format!("rgb{}", bits * 3),
        (Rgba, 8) => "rgba".to_owned(),
        (Rgba, _) => format!("rgba{}", bits * 4),
    }
}

fn png_color_space(info: &png::Info) -> Option<String> {
    if let Some(color) = &info.coding_independent_code_points {
        return ffmpeg::color_space_of_numbers(color.color_primaries, color.transfer_function);
    }
    info.srgb.and_then(|_| ffmpeg::color_space_of_numbers(1, 13))
}

fn png_texts(path: &Path) -> Option<Vec<Tag>> {
    let mut reader = png::Decoder::new(BufReader::new(File::open(path).ok()?)).read_info().ok()?;
    // They may also come after the picture. When it is damaged, there are those from before it.
    let _ = reader.finish();
    let info = reader.info();
    let plain = info.uncompressed_latin1_text.iter().map(|text| (text.keyword.clone(), text.text.clone()));
    let packed =
        info.compressed_latin1_text.iter().filter_map(|text| Some((text.keyword.clone(), text.get_text().ok()?)));
    let unicode = info.utf8_text.iter().filter_map(|text| Some((text.keyword.clone(), text.get_text().ok()?)));
    Some(plain.chain(packed).chain(unicode).collect())
}

/// The size of an image that lies inside another file, and how its pixels are written.
pub fn describe_cover(data: &[u8]) -> Option<((u32, u32), Option<String>)> {
    let reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let is_png = reader.format() == Some(ImageFormat::Png);
    let info = is_png.then(|| png::Decoder::new(Cursor::new(data)).read_info().ok()).flatten();
    Some((reader.into_dimensions().ok()?, info.map(|info| png_pixels(info.info()))))
}

/// Whether an image inside another file is not too large. One that cannot be read is not shown anyway.
fn has_usable_size(data: &[u8]) -> bool {
    let reader = ImageReader::new(Cursor::new(data)).with_guessed_format();
    reader.is_ok_and(|reader| reader.into_dimensions().is_ok_and(|size| check_size(size, HELD).is_ok()))
}
