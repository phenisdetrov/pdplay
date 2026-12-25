//! What ffmpeg can tell about a file.

use super::{
    ffi,
    input::{Input, Part},
    pictures::turn,
    text,
};
use crate::{
    description::{Description, StreamDescription, StreamKind, Tag},
    error::Error,
    file::{Stop, start_of},
    image, profile,
};
use std::{ffi::c_int, path::Path, ptr};

pub fn describe(path: &Path) -> Result<Description, Error> {
    let input = Input::open(path, &Part::default(), true, &Stop::default())?;
    let streams = input.streams().map(|(index, stream)| describe_stream(&stream, tags(&input, index))).collect();
    let mut file = Description { tags: tags(&input, -1), streams, ..Default::default() };
    name_format(&mut file, &input, path);
    Ok(file)
}

/// How the pixels of an image are written that something else decodes, and its color space.
pub fn describe_pixels(path: &Path, size: (u32, u32)) -> Option<(Option<String>, Option<String>)> {
    let image = describe(path).ok()?.streams.into_iter().find(|stream| stream.size == Some(size))?;
    Some((image.pixel_format, image.color_space))
}

/// The color space with these numbers of ITU-T H.273.
pub fn color_space_of_numbers(primaries: u8, transfer: u8) -> Option<String> {
    let (mut primaries_name, mut transfer_name) = (ptr::null(), ptr::null());
    unsafe { ffi::pd_color_names(primaries.into(), transfer.into(), &mut primaries_name, &mut transfer_name) };
    color_space([None, text(primaries_name), text(transfer_name)])
}

/// The names that differ, as ffmpeg itself writes them: one when all say the same.
fn color_space(names: [Option<String>; 3]) -> Option<String> {
    let mut names: Vec<String> = names.into_iter().flatten().collect();
    names.dedup();
    (!names.is_empty()).then(|| names.join("/"))
}

pub fn format_name(input: &Input, is_long: bool) -> String {
    text(unsafe { ffi::pd_format_name(input.raw(), is_long.into()) }).unwrap_or_default()
}

/// An index below 0 is for the file itself.
fn tags(input: &Input, index: c_int) -> Vec<Tag> {
    let (mut tag, mut name, mut value) = (ptr::null(), ptr::null(), ptr::null());
    std::iter::from_fn(|| {
        tag = unsafe { ffi::pd_next_tag(input.raw(), index, tag, &mut name, &mut value) };
        (!tag.is_null()).then(|| Some((text(name)?, text(value)?))).flatten()
    })
    .collect()
}

/// The image that stands for the file: the one that is marked as its front cover, otherwise the first one.
pub fn cover(input: &Input) -> Option<Vec<u8>> {
    let covers: Vec<_> = input.streams().filter(|(_, stream)| !stream.cover.is_null()).collect();
    let is_front = |(name, value): &Tag| {
        // The second is how the tags of APE say it.
        name == "comment" && value == "Cover (front)" || name.eq_ignore_ascii_case("Cover Art (Front)")
    };
    let front = covers.iter().find(|(index, _)| tags(input, *index).iter().any(is_front));
    let (_, stream) = front.or(covers.first())?;
    // SAFETY: it lives as long as the input.
    Some(unsafe { std::slice::from_raw_parts(stream.cover, stream.cover_size as usize) }.to_vec())
}

fn name_format(file: &mut Description, input: &Input, path: &Path) {
    let brand = file.tags.iter().find(|(name, _)| name == "major_brand").map_or("", |(_, brand)| brand.trim_end());
    let short = format_name(input, false);
    let (is_image, format) = match short.as_str() {
        // The files of WebM have this name at their start.
        "matroska,webm" if start_of(path).windows(4).any(|name| name == b"webm") => (false, "WebM"),
        "matroska,webm" => (false, "Matroska"),
        "mov,mp4,m4a,3gp,3g2,mj2" => match brand {
            "avif" | "avis" => (true, "AVIF"),
            "heic" | "heix" | "heim" | "heis" | "hevc" | "hevx" => (true, "HEIC"),
            "mif1" | "mif2" | "msf1" => (true, "HEIF"),
            "" | "qt" => (false, "QuickTime"),
            _ => (false, "MP4"),
        },
        "mp3" => (false, "MP3"),
        "aiff" => (false, "AIFF"),
        "wav" => (false, "WAV"),
        short if short.ends_with("_pipe") => return name_image(file),
        _ => {
            file.format = before_brackets(&format_name(input, true)).trim_start_matches("raw ").to_owned();
            return;
        }
    };
    (file.is_image, file.format) = (is_image, format.to_owned());
}

/// To ffmpeg an image is a stream of them.
fn name_image(file: &mut Description) {
    for stream in &mut file.streams {
        (stream.kind, stream.frame_rate) = (StreamKind::Image, None);
    }
    let codec = file.streams.first_mut().and_then(|stream| stream.codec.take()).unwrap_or_default();
    (file.is_image, file.format) = (true, codec.trim_end_matches(" image").to_owned());
}

fn describe_stream(raw: &ffi::Stream, mut tags: Vec<Tag>) -> StreamDescription {
    let index = tags.iter().position(|(name, _)| name == "language");
    // The file says `und` when it does not know the language.
    let language = index.map(|index| tags.remove(index).1).filter(|language| language != "und");
    // Matroska has it only as a tag.
    let measured = || tags.iter().find(|(name, _)| name == "BPS").and_then(|(_, value)| value.parse().ok());
    let bitrate = Some(raw.bitrate as f64).filter(|bitrate| *bitrate > 0.0).or_else(measured);
    // SAFETY: they live as long as the input.
    let bytes = |start: *const u8, length: i64| {
        (!start.is_null()).then(|| unsafe { std::slice::from_raw_parts(start, length as usize) })
    };
    let size = (raw.width > 0 && raw.height > 0).then(|| turn(raw.turn).size((raw.width as u32, raw.height as u32)));
    // There is no decoder for PNG in ffmpeg.
    let cover = bytes(raw.cover, raw.cover_size).filter(|_| size.is_none()).and_then(image::describe_cover);
    let (cover_size, cover_pixels) = cover.map_or((None, None), |(size, pixels)| (Some(size), pixels));
    // The order of the bytes in the memory of the decoder is not a property of the file.
    let pixels = text(raw.pixel_format).map(|name| name.trim_end_matches("le").trim_end_matches("be").to_owned());
    let names = || color_space([text(raw.matrix), text(raw.primaries), text(raw.transfer)]);
    let channels = text(raw.channels.as_ptr()).map(|name| before_brackets(&name).replace("(side)", ""));
    StreamDescription {
        kind: match raw.kind {
            0 => StreamKind::Video,
            1 => StreamKind::Audio,
            2 => StreamKind::Subtitles,
            3 => StreamKind::Attachment,
            5 => StreamKind::Image,
            _ => StreamKind::Data,
        },
        codec: text(raw.codec).map(|name| codec_name(&name, text(raw.codec_long).as_deref())),
        profile: text(raw.profile),
        size: size.or(cover_size),
        frame_rate: (raw.frame_rate > 0.0).then_some(raw.frame_rate),
        pixel_format: pixels.or(cover_pixels),
        color_space: bytes(raw.icc, raw.icc_size).and_then(profile::name).or_else(names),
        sample_rate: (raw.sample_rate > 0).then_some(raw.sample_rate as u32),
        channels: channels.filter(|name| !name.is_empty()),
        bitrate,
        language,
        tags,
    }
}

/// The names of ffmpeg are long: `H.265 / HEVC (High Efficiency Video Coding)`.
fn codec_name(name: &str, long: Option<&str>) -> String {
    let short = match name {
        "h264" => "H.264",
        "hevc" => "HEVC",
        "vvc" => "VVC",
        "av1" => "AV1",
        "vp8" => "VP8",
        "vp9" => "VP9",
        "mpeg4" => "MPEG-4",
        "mpeg2video" => "MPEG-2",
        "mpeg1video" => "MPEG-1",
        "mjpeg" => "JPEG",
        "vc1" => "VC-1",
        "ffv1" => "FFV1",
        "flv1" => "Sorenson H.263",
        "ac3" => "AC-3",
        "eac3" => "E-AC-3",
        "dts" => "DTS",
        "subrip" => "SubRip",
        "hdmv_pgs_subtitle" => "PGS",
        _ => before_brackets(long.unwrap_or(name)),
    };
    short.to_owned()
}

fn before_brackets(name: &str) -> &str {
    name.split(" (").next().unwrap_or(name)
}
