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
    // To ffmpeg a file whose time starts over in the middle is only its first part.
    let (first, parts, duration) = match find_parts(held.path(), &whole, &open) {
        Some((first, parts, duration)) => (first, parts, Some(duration)),
        None => {
            let duration = Some(whole.info.duration).filter(|duration| *duration > 0.0);
            (whole, vec![Part::default()], duration)
        }
    };
    let sound_format = sounds::format(&first.info)?;
    if sound_format.is_some() {
        // A file is not opened without its sound.
        Decoder::open(&first, ffi::SOUND, None)?;
    }
    let new_pictures = |input: Input, card: Option<&Card>| {
        Ok(Streamed::new(Pictures::new(input, card)?, Lead { reading: COUNTED, decoding: 0.0 }))
    };
    let new_sound =
        |input: Input| Ok(Streamed::new(Sounds::new(input)?, Lead { reading: COUNTED, decoding: SOUND_BEFORE }));
    // The pictures and the sound are read apart, so that neither waits for the other.
    let (mut pictures, mut first_sound, mut is_still) = (None, None, false);
    if first.info.has_pictures != 0 {
        let card = card();
        let mut first = new_pictures(first, card.as_ref())?;
        is_still = sound_format.is_none() && parts.len() == 1 && first.is_single()?;
        let open = open.clone();
        let open =
            move |part: &Part| Ok(Box::new(new_pictures(open(part)?, card.as_ref())?) as Box<dyn Track<Picture>>);
        pictures = Some(Box::new(Parts::new(parts.clone(), Some(Box::new(first)), open)) as Box<dyn Track<Picture>>);
    } else {
        first_sound = Some(Box::new(new_sound(first)?) as Box<dyn Track<Sound>>);
    }
    let sound = sound_format.map(|_| {
        let open = move |part: &Part| Ok(Box::new(new_sound(open(part)?)?) as Box<dyn Track<Sound>>);
        Box::new(Parts::new(parts, first_sound, open)) as Box<dyn Track<Sound>>
    });
    let cover = cover.map(|data| Box::new(move || image::decode_cover(&data).ok()) as Cover);
    Ok(Opened { duration, sound_format, is_still, pictures, sound, cover })
}

/// The first part, all of them and how long they are together, `None` when there is only one.
fn find_parts(
    path: &Path,
    whole: &Input,
    open: &impl Fn(&Part) -> Result<Input, Error>,
) -> Option<(Input, Vec<Part>, f64)> {
    let (mut first, mut parts, mut start) = (None, Vec::new(), 0.0);
    for bytes in seams::parts(path, &format_name(whole, false)) {
        let part = Part { bytes, start };
        // What is not a file of its own has nothing to play.
        if let Ok(input) = open(&part)
            && input.info.duration > 0.0
        {
            start += input.info.duration;
            parts.push(part);
            first.get_or_insert(input);
        }
    }
    first.filter(|_| parts.len() > 1).map(|first| (first, parts, start))
}
