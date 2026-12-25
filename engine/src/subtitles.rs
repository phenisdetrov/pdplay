//! Subtitles: entries of text with their time, from an SRT or from a track of the open file.

use crate::error::Error;
use encoding_rs::{UTF_8, WINDOWS_1251};
use std::{
    fs,
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

/// Far more than a film needs. What is larger was given by mistake.
const LARGEST_FILE: u64 = 16 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_underlined: bool,
}

/// A piece of a line that looks the same all over.
pub type Piece = (String, Look);

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// In seconds.
    pub start: f64,
    /// The first moment without it.
    pub end: f64,
    /// Neither the list nor any line is empty.
    pub lines: Vec<Vec<Piece>>,
}

/// The entries of one file, in the order of their time. While a track is read, there may be more and more of them.
#[derive(Default)]
pub struct Subtitles {
    known: Mutex<Known>,
    /// The bits of the position that was asked for last.
    position: AtomicU64,
}

#[derive(Default)]
struct Known {
    entries: Vec<Arc<Entry>>,
    /// The spans of time whose entries are here, apart from each other and in order.
    read: Vec<(f64, f64)>,
}

impl Subtitles {
    pub fn of(entries: Vec<Entry>) -> Self {
        let subtitles = Self::default();
        subtitles.add(entries, (0.0, f64::INFINITY));
        subtitles
    }

    /// Reads an SRT.
    pub fn read(path: &Path) -> Result<Self, Error> {
        let metadata = fs::metadata(path).map_err(Error::of("fs::metadata"))?;
        if !metadata.is_file() {
            return Err(Error::new("fs::Metadata::is_file", "It is not a regular file"));
        }
        if metadata.len() > LARGEST_FILE {
            return Err(Error::new("fs::Metadata::len", format!("It is larger than {LARGEST_FILE} bytes")));
        }
        let entries = entries_of(&decode(&fs::read(path).map_err(Error::of("fs::read"))?));
        if entries.is_empty() {
            return Err(Error::new("subtitles::entries_of", "It is not an SRT, no entry with a time is in it"));
        }
        Ok(Self::of(entries))
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is on the screen at this position. A track is read from there on.
    pub fn at(&self, position: f64) -> Vec<Arc<Entry>> {
        self.position.store(position.to_bits(), Ordering::Relaxed);
        let known = self.known();
        let begun = known.entries.partition_point(|entry| entry.start <= position);
        known.entries[..begun].iter().filter(|entry| position < entry.end).cloned().collect()
    }

    /// Whether what is on the screen there may still be on its way.
    pub fn is_coming(&self, position: f64) -> bool {
        self.missing(position) == Some(position)
    }

    /// Everything that is known.
    pub fn all(&self) -> Vec<Arc<Entry>> {
        self.known().entries.clone()
    }

    pub fn count(&self) -> usize {
        self.known().entries.len()
    }

    // ---- reading a track

    pub fn position(&self) -> f64 {
        f64::from_bits(self.position.load(Ordering::Relaxed))
    }

    /// The first moment from this one on whose entries are not read. After the last one it goes on at the beginning.
    pub fn missing(&self, from: f64) -> Option<f64> {
        let known = self.known();
        let first_from = |from: f64| {
            let inside = known.read.iter().find(|(start, end)| (*start..*end).contains(&from));
            inside.map_or(from, |(_, end)| *end)
        };
        [from, 0.0].map(first_from).into_iter().find(|moment| moment.is_finite())
    }

    /// Takes the entries that begin in this span. One that is there already is left out.
    pub fn add(&self, entries: Vec<Entry>, (start, end): (f64, f64)) {
        let mut known = self.known();
        for entry in entries {
            let from = known.entries.partition_point(|other| other.start < entry.start);
            let to = known.entries.partition_point(|other| other.start <= entry.start);
            if !known.entries[from..to].iter().any(|other| **other == entry) {
                known.entries.insert(to, Arc::new(entry));
            }
        }
        let (mut start, mut end) = (start, end);
        known.read.retain(|(from, to)| {
            let is_apart = *to < start || *from > end;
            if !is_apart {
                (start, end) = (start.min(*from), end.max(*to));
            }
            is_apart
        });
        if start < end {
            known.read.push((start, end));
        }
        known.read.sort_by(|one, other| one.0.total_cmp(&other.0));
    }
}

/// By its first bytes, else UTF-8, and what is not that is Windows-1251.
fn decode(bytes: &[u8]) -> String {
    let by_mark = encoding_rs::Encoding::for_bom(bytes).map(|(encoding, _)| encoding);
    let encoding = by_mark.unwrap_or(if std::str::from_utf8(bytes).is_ok() { UTF_8 } else { WINDOWS_1251 });
    encoding.decode(bytes).0.into_owned()
}

fn entries_of(text: &str) -> Vec<Entry> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let times: Vec<_> = lines.iter().enumerate().filter_map(|(index, line)| Some((index, times_of(line)?))).collect();
    let ends = times.iter().skip(1).map(|(index, _)| *index).map(|next| {
        // The number of the next one stands before its time.
        let number = lines[next - 1].trim();
        let has_number = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
        if has_number { next - 1 } else { next }
    });
    let ends = ends.chain([lines.len()]);
    let entry = |((index, (start, end)), last): (&(usize, (f64, f64)), usize)| {
        let first = (index + 1).min(last);
        entry_of(*start, *end, &lines[first..last].join("\n"))
    };
    times.iter().zip(ends).filter_map(entry).collect()
}

/// `None` when there is nothing to see of it. The text is that of an SRT.
pub fn entry_of(start: f64, end: f64, text: &str) -> Option<Entry> {
    let lines = lines_of(&read_tags(text));
    (start < end && !lines.is_empty()).then_some(Entry { start, end, lines })
}

/// `00:01:02,500 --> 00:01:04,000`, and maybe something behind it.
fn times_of(line: &str) -> Option<(f64, f64)> {
    let (start, end) = line.split_once("-->")?;
    Some((time_of(start.trim())?, time_of(end.split_whitespace().next()?)?))
}

fn time_of(text: &str) -> Option<f64> {
    let (seconds, thousandths) = text.split_once([',', '.']).unwrap_or((text, "0"));
    let number = |text: &str| {
        let is_number = (1..=9).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit());
        text.parse::<u32>().ok().filter(|_| is_number).map(f64::from)
    };
    let mut parts = seconds.split(':').map(str::trim);
    let (hours, minutes, seconds) = (number(parts.next()?)?, number(parts.next()?)?, number(parts.next()?)?);
    if parts.next().is_some() {
        return None;
    }
    Some(hours * 3600.0 + minutes * 60.0 + seconds + number(thousandths)? / 1000.0)
}

/// Every character with its look.
fn read_tags(text: &str) -> Vec<(char, Look)> {
    let (mut read, mut look, mut rest) = (Vec::new(), Look::default(), text);
    while let Some(sign) = rest.chars().next() {
        if let Some(length) = tag_at(rest, &mut look) {
            rest = &rest[length..];
        } else {
            read.push((sign, look));
            rest = &rest[sign.len_utf8()..];
        }
    }
    read
}

/// How long the tag is that the text begins with, after which it has this look.
fn tag_at(text: &str, look: &mut Look) -> Option<usize> {
    if text.starts_with("{\\") {
        return text.find('}').map(|end| end + 1);
    }
    let end = text.find('>')?;
    let tag = text[..end].strip_prefix('<')?;
    let (name, is_on) = tag.strip_prefix('/').map_or((tag, true), |name| (name, false));
    match name.split_whitespace().next()?.to_ascii_lowercase().as_str() {
        "b" => look.is_bold = is_on,
        "i" => look.is_italic = is_on,
        "u" => look.is_underlined = is_on,
        "s" | "font" => {}
        _ => return None,
    }
    Some(end + 1)
}

/// The lines that have anything to see, without the spaces around them.
pub fn lines_of(text: &[(char, Look)]) -> Vec<Vec<Piece>> {
    let lines = text.split(|(sign, _)| matches!(sign, '\n' | '\r')).map(|line| {
        let is_seen = |(sign, _): &(char, Look)| !sign.is_whitespace() && !sign.is_control();
        let first = line.iter().position(is_seen)?;
        let last = line.iter().rposition(is_seen)?;
        let mut pieces: Vec<Piece> = Vec::new();
        for (sign, look) in &line[first..=last] {
            let sign = if sign.is_whitespace() { ' ' } else { *sign };
            match pieces.last_mut() {
                _ if sign.is_control() => {}
                Some((text, before)) if before == look => text.push(sign),
                _ => pieces.push((sign.into(), *look)),
            }
        }
        Some(pieces)
    });
    lines.flatten().collect()
}
