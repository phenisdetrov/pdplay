//! The subtitles that a file has itself. Its packets are passed over once more for them, in a thread of their own.

use super::{
    Packet, ffi,
    input::{Input, Part},
};
use crate::{
    error::{Error, catch},
    file::{Held, Stop},
    subtitles::{Entry, Look, Subtitles, entry_of, lines_of},
};
use std::{
    slice,
    sync::{Arc, OnceLock},
    thread,
    time::{Duration, Instant},
};

/// An entry that is on the screen has begun at most so long ago, in seconds. Others come when all is read.
const BEFORE: f64 = 10.0;
/// What is read this far ahead leaves time for something else.
const AHEAD: f64 = 60.0;
/// How long it reads at a stretch, and then waits when there is time.
const STRETCH: Duration = Duration::from_millis(20);

pub struct TextTrack {
    held: Arc<Held>,
    stream: i32,
    subtitles: OnceLock<Arc<Subtitles>>,
}

impl TextTrack {
    pub(super) fn of(held: &Arc<Held>, input: &Input) -> Option<Self> {
        let stream = unsafe { ffi::pd_text_stream(input.raw()) };
        (stream >= 0).then(|| Self { held: held.clone(), stream, subtitles: OnceLock::new() })
    }

    /// Starts reading with the first call.
    pub fn read(&self, stop: &Stop) -> &Arc<Subtitles> {
        self.subtitles.get_or_init(|| {
            let subtitles = Arc::<Subtitles>::default();
            let (held, stream, stop, read) = (self.held.clone(), self.stream, stop.clone(), subtitles.clone());
            let run = move || {
                // What cannot be read is as if it were not there.
                let _ = catch("text::read_all", || read_all(&held, stream, &stop, &read));
                read.add(Vec::new(), (0.0, f64::INFINITY));
            };
            if thread::Builder::new().name("pdplay-subtitles".to_owned()).spawn(run).is_err() {
                subtitles.add(Vec::new(), (0.0, f64::INFINITY));
            }
            subtitles
        })
    }
}

/// Reads what is missing after the position first, until nothing is.
fn read_all(held: &Held, stream: i32, stop: &Stop, subtitles: &Subtitles) -> Result<(), Error> {
    let mut input = Input::open(held.path(), &Part::default(), false, stop)?;
    unsafe { ffi::pd_text_only(input.raw(), stream) };
    let is_of_mp4 = unsafe { ffi::pd_text_is_of_mp4(input.raw(), stream) } != 0;
    // The end of what is read in one go.
    let mut end = 0.0;
    while let Some(from) = subtitles.missing((subtitles.position() - BEFORE).max(0.0)) {
        if from != end {
            input.seek(from)?;
            end = from;
        }
        let (start, mut entries) = (Instant::now(), Vec::new());
        while start.elapsed() < STRETCH && end.is_finite() {
            let Some(packet) = input.read(ffi::OTHER)? else {
                end = f64::INFINITY;
                break;
            };
            end = packet.decoded_at.unwrap_or(end).max(end);
            if let Some(data) = packet.data.filter(|_| packet.stream == stream as u32)
                && let Some(from) = packet.played_at
            {
                entries.extend(entry(&data, from, from + packet.duration, is_of_mp4));
            }
        }
        subtitles.add(entries, (from, end));
        if subtitles.missing(subtitles.position()).is_none_or(|missing| missing > subtitles.position() + AHEAD) {
            thread::sleep(start.elapsed());
        }
    }
    Ok(())
}

fn entry(packet: &Packet, start: f64, end: f64, is_of_mp4: bool) -> Option<Entry> {
    let mut size = 0;
    // SAFETY: the packet owns so many bytes.
    let data = unsafe {
        let data = ffi::pd_packet_data(packet.get(), &mut size);
        if data.is_null() { &[] } else { slice::from_raw_parts(data, size as usize) }
    };
    if is_of_mp4 {
        let lines = lines_of(&text_of_mp4(data)?);
        return (start < end && !lines.is_empty()).then_some(Entry { start, end, lines });
    }
    entry_of(start, end, &String::from_utf8_lossy(data))
}

/// The length of the text and the text, then boxes. The box `styl` tells how parts of the text look.
fn text_of_mp4(data: &[u8]) -> Option<Vec<(char, Look)>> {
    let number = |data: &[u8], at: usize| Some(usize::from(u16::from_be_bytes(*data.get(at..)?.first_chunk()?)));
    let length = number(data, 0)?;
    let (text, mut boxes) = data[2..].split_at_checked(length)?;
    let mut text: Vec<(char, Look)> = match text {
        [0xfe, 0xff, ..] => encoding_rs::UTF_16BE.decode(text).0,
        [0xff, 0xfe, ..] => encoding_rs::UTF_16LE.decode(text).0,
        _ => String::from_utf8_lossy(text),
    }
    .chars()
    .map(|sign| (sign, Look::default()))
    .collect();
    while let Some(size) = boxes.first_chunk().map(|size| u32::from_be_bytes(*size) as usize) {
        let Some(inside) = boxes.get(8..size) else { break };
        let styles = if &boxes[4..8] == b"styl" { inside.get(2..).unwrap_or_default() } else { &[] };
        for style in styles.chunks_exact(12) {
            let (from, to) = (number(style, 0)?, number(style, 2)?.min(text.len()));
            let has = |bit| style[6] & bit != 0;
            let look = Look { is_bold: has(1), is_italic: has(2), is_underlined: has(4) };
            text.get_mut(from..to).unwrap_or_default().iter_mut().for_each(|sign| sign.1 = look);
        }
        boxes = &boxes[size..];
    }
    Some(text)
}
