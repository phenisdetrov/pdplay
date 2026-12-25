//! What a file says about its frames before any of them is decoded.

use super::{Format, decoder, jpeg_xl};
use crate::error::Error;
use ::image::{ImageDecoder, ImageFormat};
use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

/// What an animation shows a frame for when it does not say it. Other programs do the same.
const FRAME: f64 = 0.1;

#[derive(Default)]
pub struct Measures {
    /// Whether the format has a place for transparency, also when nothing is transparent.
    pub has_alpha: bool,
    /// Nothing when the file has no frames of its own lengths.
    pub frames: Vec<Length>,
}

/// How long a frame is shown and how much it takes in the file.
#[derive(Clone, Copy, Default)]
pub struct Length {
    pub seconds: f64,
    pub bytes: u64,
}

pub fn measure(path: &Path, format: Format) -> Result<Measures, Error> {
    let mut measures = match format {
        Format::Common(format) => {
            let mut file = BufReader::new(File::open(path).map_err(Error::of("File::open"))?);
            let mut measures = Measures::default();
            // The frames after damage are not played either.
            let _ = match format {
                ImageFormat::Gif => gif(&mut file, &mut measures),
                ImageFormat::WebP => webp(&mut file, &mut measures.frames),
                ImageFormat::Png => png(&mut file, &mut measures.frames),
                _ => None,
            };
            // The decoder of GIF gives alpha for every file.
            measures.has_alpha |= format != ImageFormat::Gif && decoder(path, format)?.color_type().has_alpha();
            measures
        }
        _ => jpeg_xl::measure(path)?,
    };
    if measures.frames.len() > 1 {
        for frame in measures.frames.iter_mut().filter(|frame| frame.seconds == 0.0) {
            frame.seconds = FRAME;
        }
    }
    Ok(measures)
}

fn bytes<const LENGTH: usize>(file: &mut impl Read) -> Option<[u8; LENGTH]> {
    let mut bytes = [0; LENGTH];
    file.read_exact(&mut bytes).ok().map(|()| bytes)
}

fn gif(file: &mut BufReader<File>, measures: &mut Measures) -> Option<()> {
    let colors = |flags: u8| if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let header: [u8; 13] = bytes(file)?;
    file.seek_relative(colors(header[10])).ok()?;
    let mut frame = Length::default();
    loop {
        // An extension or an image, both followed by parts with their lengths.
        let is_image = match bytes(file)? {
            [0x21] => false,
            [0x2c] => true,
            _ => return Some(()),
        };
        let mut is_control = false;
        if is_image {
            let descriptor: [u8; 9] = bytes(file)?;
            // With the byte before the parts.
            let rest = colors(descriptor[8]) + 1;
            file.seek_relative(rest).ok()?;
            frame.bytes += 10 + rest as u64;
        } else {
            is_control = bytes(file)? == [0xf9];
            frame.bytes += 2;
        }
        loop {
            let [length] = bytes(file)?;
            frame.bytes += 1 + u64::from(length);
            if length == 0 {
                break;
            }
            let mut rest = i64::from(length);
            if is_control && length >= 4 {
                let [flags, delay @ .., _]: [u8; 4] = bytes(file)?;
                // One of the colors stands for transparency.
                measures.has_alpha |= flags & 1 != 0;
                frame.seconds = f64::from(u16::from_le_bytes(delay)) / 100.0;
                rest -= 4;
            }
            file.seek_relative(rest).ok()?;
        }
        if is_image {
            measures.frames.push(std::mem::take(&mut frame));
        }
    }
}

fn webp(file: &mut BufReader<File>, frames: &mut Vec<Length>) -> Option<()> {
    let _: [u8; 12] = bytes(file)?;
    loop {
        let name: [u8; 4] = bytes(file)?;
        let length = i64::from(u32::from_le_bytes(bytes(file)?));
        let mut rest = length + (length & 1);
        if &name == b"ANMF" {
            let frame: [u8; 16] = bytes(file)?;
            rest -= 16;
            let milliseconds = u32::from_le_bytes([frame[12], frame[13], frame[14], 0]);
            frames.push(Length { seconds: f64::from(milliseconds) / 1000.0, bytes: length as u64 + 8 });
        }
        file.seek_relative(rest).ok()?;
    }
}

fn png(file: &mut BufReader<File>, frames: &mut Vec<Length>) -> Option<()> {
    let _: [u8; 8] = bytes(file)?;
    loop {
        let length = i64::from(u32::from_be_bytes(bytes(file)?));
        let name: [u8; 4] = bytes(file)?;
        // With the checksum.
        let mut rest = length + 4;
        if &name == b"fcTL" {
            let control: [u8; 26] = bytes(file)?;
            rest -= 26;
            let number = |at: usize| f64::from(u16::from_be_bytes([control[at], control[at + 1]]));
            // The format says that 0 stands for 100 here.
            let parts = if number(22) == 0.0 { 100.0 } else { number(22) };
            frames.push(Length { seconds: number(20) / parts, bytes: 0 });
        }
        // What comes before the first control is not a part of the animation.
        if let Some(frame) = frames.last_mut().filter(|_| [b"fcTL", b"fdAT", b"IDAT"].contains(&&name)) {
            frame.bytes += length as u64 + 12;
        }
        file.seek_relative(rest).ok()?;
    }
}
