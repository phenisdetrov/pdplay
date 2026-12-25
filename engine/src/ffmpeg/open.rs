//! Opens what ffmpeg can play.

use super::{
    card::{Card, GiveCard},
    decoder::Decoder,
    describe::{self, format_name},
    ffi,
    input::{Input, Part},
    is_ok,
    pictures::{Pictures, heif_image},
    seams,
    sounds::{self, Sounds},
    text::TextTrack,
};
use crate::{
    error::Error,
    file::{Cover, Held, Opened, Stop},
    image,
    parts::Parts,
    picture::Picture,
    sound::Sound,
    stream::{Lead, Streamed},
    track::Track,
};
use std::{path::Path, sync::Arc};

/// The bitrate of a place is what the file takes in the second before it.
const COUNTED: f64 = 1.0;
/// The first pieces of sound after a start lack what they build upon.
const SOUND_BEFORE: f64 = 0.25;

/// Whether there is a decoder for everything that would be played.
pub fn can_open(path: &Path) -> bool {
    let input = Input::open(path, &Part::default(), false, &Stop::default());
    input.is_ok_and(|input| is_ok(unsafe { ffi::pd_input_has_decoders(input.raw()) }))
}

pub fn open(held: &Arc<Held>, card: GiveCard, stop: &Stop) -> Result<Opened, Error> {
    let open = {
        let (held, stop) = (held.clone(), stop.clone());
        move |part: &Part| Input::open(held.path(), part, false, &stop)
    };
    let whole = open(&Part::default())?;
    if whole.info.is_heif_image != 0 {
        return Ok(Opened::image(heif_image(&whole)?));
    }
    let cover = if whole.info.has_pictures == 0 { describe::cover(&whole) } else { None };
    let subtitles = TextTrack::of(held, &whole);
    // To ffmpeg a file whose time starts over in the middle is only its first part.
    let parts = find_parts(held.path(), &whole, &open);
    let is_joined = parts.len() > 1;
    let parts = if is_joined { parts } else { vec![(Part::default(), whole.info)] };
    let duration = Some(parts.iter().map(|(_, info)| info.duration).sum()).filter(|duration| *duration > 0.0);
    // Not every part has both.
    let having = |has: fn(&ffi::Info) -> bool| {
        parts.iter().filter(|(_, info)| has(info)).map(|(part, _)| part.clone()).collect::<Vec<_>>()
    };
    let (with_pictures, with_sound) = (having(|info| info.has_pictures != 0), having(|info| info.has_sound != 0));
    let mut sound_format = None;
    if let Some(part) = with_sound.first() {
        let input = if is_joined { &open(part)? } else { &whole };
        sound_format = sounds::format(&input.info)?;
        // A file is not opened without its sound.
        Decoder::open(input, ffi::SOUND, None)?;
    }
    let first = |parts: &[Part]| if is_joined { open(&parts[0]) } else { Ok(whole) };
    let new_pictures = |input: Input, card: Option<&Card>| {
        Ok(Streamed::new(Pictures::new(input, card)?, Lead { reading: COUNTED, decoding: 0.0 }))
    };
    let new_sound =
        |input: Input| Ok(Streamed::new(Sounds::new(input)?, Lead { reading: COUNTED, decoding: SOUND_BEFORE }));
    // The pictures and the sound are read apart, so that neither waits for the other.
    let (mut pictures, mut first_sound, mut is_still) = (None, None, false);
    if with_pictures.is_empty() {
        first_sound = Some(Box::new(new_sound(first(&with_sound)?)?) as Box<dyn Track<Sound>>);
    } else {
        let card = card();
        let mut first = new_pictures(first(&with_pictures)?, card.as_ref())?;
        is_still = sound_format.is_none() && !is_joined && first.is_single()?;
        let open = open.clone();
        let open =
            move |part: &Part| Ok(Box::new(new_pictures(open(part)?, card.as_ref())?) as Box<dyn Track<Picture>>);
        pictures = Some(Box::new(Parts::new(with_pictures, Some(Box::new(first)), open)) as Box<dyn Track<Picture>>);
    }
    let sound = sound_format.map(|_| {
        let open = move |part: &Part| Ok(Box::new(new_sound(open(part)?)?) as Box<dyn Track<Sound>>);
        Box::new(Parts::new(with_sound, first_sound, open)) as Box<dyn Track<Sound>>
    });
    let cover =
        cover.filter(|_| pictures.is_none()).map(|data| Box::new(move || image::decode_cover(&data).ok()) as Cover);
    Ok(Opened { duration, sound_format, is_still, pictures, sound, cover, subtitles })
}

/// The parts of a file whose time starts over, and what is in each.
fn find_parts(path: &Path, whole: &Input, open: &impl Fn(&Part) -> Result<Input, Error>) -> Vec<(Part, ffi::Info)> {
    let (mut parts, mut start) = (Vec::new(), 0.0);
    for bytes in seams::parts(path, &format_name(whole, false)) {
        let part = Part { bytes, start };
        // What is not a file of its own has nothing to play.
        if let Ok(input) = open(&part)
            && input.info.duration > 0.0
        {
            start += input.info.duration;
            parts.push((part, input.info));
        }
    }
    parts
}
