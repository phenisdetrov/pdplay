//! Finds where the time of a file starts over, such as where two recordings are joined into one. ffmpeg takes such a
//! file for its first part.
//!
//! Containers without an index put marks between their data that tell where in time they are. A mark that is earlier
//! than one before it belongs to a later part. To find it without reading the whole file, ever larger steps are made
//! from the start of a part, and then halved between the last mark of it and the first one after it.

use std::{fs::File, ops::Range, os::unix::fs::FileExt, path::Path};

/// Marks are in 1/90000 s.
const SECOND: i64 = 90_000;
/// The clock of MPEG starts over by itself after this.
const CLOCK_END: i64 = 1 << 33;
/// Marks one after the other are not further apart than this.
const LONGEST_STEP: i64 = SECOND;
/// A time that goes back by less is not a new part.
const LEAST_JUMP: i64 = SECOND / 2;

/// So much is read around a seam and at the start of each part, elsewhere only a block here and there.
const WHOLE: u64 = 1 << 20;
const BLOCK: u64 = 1 << 16;
/// A mark that lies across the end of a block fits into this.
const MARK: u64 = 2048;
/// A mark comes within this much of any place.
const BETWEEN_MARKS: u64 = 4 << 20;

#[derive(Clone, Copy)]
struct Mark {
    /// Where it is in the file.
    at: u64,
    stream: u32,
    time: i64,
    /// Whether a part of an Ogg can start here.
    is_first: bool,
}

/// Finds the marks of a container in a block of it.
type FindMarks = fn(block: &[u8], from: u64) -> Vec<Mark>;

/// The parts of a file that ffmpeg has recognized as `format`: the whole file when its time does not start over.
pub fn parts(path: &Path, format: &str) -> Vec<Range<u64>> {
    let find_marks: FindMarks = match format {
        "mpegts" => transport_marks,
        "mpeg" => program_marks,
        "ogg" => ogg_marks,
        _ => return Vec::new(),
    };
    let Ok(file) = File::open(path) else { return Vec::new() };
    let size = file.metadata().map_or(0, |metadata| metadata.len());
    let search = Search { file, find_marks, is_ogg: format == "ogg", is_transport: format == "mpegts" };
    // A later part can hide an earlier one, so what is on both sides of a seam is searched again.
    let (mut starts, mut left) = (vec![0], vec![0..size]);
    while let Some(range) = left.pop() {
        if let Some(start) = search.seam(range.clone()) {
            starts.push(start);
            left.extend([range.start..start, start..range.end]);
        }
    }
    starts.sort_unstable();
    let ends = starts.iter().skip(1).copied().chain([size]);
    starts.iter().copied().zip(ends).map(|(from, to)| from..to).collect()
}

struct Search {
    file: File,
    find_marks: FindMarks,
    is_ogg: bool,
    is_transport: bool,
}

/// What is known of a part up to some mark in it.
#[derive(Clone)]
struct Part {
    streams: Vec<u32>,
    last: Mark,
}

impl Search {
    fn read(&self, range: Range<u64>) -> Vec<u8> {
        let mut block = vec![0; range.end.saturating_sub(range.start) as usize];
        let mut length = 0;
        while let Ok(read @ 1..) = self.file.read_at(&mut block[length..], range.start + length as u64) {
            length += read;
        }
        block.truncate(length);
        block
    }

    fn marks(&self, range: Range<u64>) -> Vec<Mark> {
        (self.find_marks)(&self.read(range.clone()), range.start)
    }

    /// The part that starts with these marks.
    fn part(&self, marks: &[Mark]) -> Option<Part> {
        let first = *marks.first()?;
        if !self.is_ogg {
            return Some(Part { streams: vec![first.stream], last: first });
        }
        // Every stream of a part starts before the first of them goes on.
        let start = marks.iter().take_while(|mark| mark.is_first == first.is_first);
        Some(Part { streams: start.map(|mark| mark.stream).collect(), last: first })
    }

    /// Whether a mark belongs to a later part, `None` when it does not tell. A time may go back by `jump`.
    fn is_past(&self, part: &Part, mark: &Mark, jump: i64) -> Option<bool> {
        let is_known = part.streams.contains(&mark.stream);
        if self.is_ogg { Some(!is_known) } else { is_known.then(|| mark.time < part.last.time - jump) }
    }

    /// The first mark that tells something in a range.
    fn probe(&self, part: &Part, range: Range<u64>) -> Option<(Mark, bool)> {
        range.clone().step_by(BLOCK as usize).find_map(|at| {
            let marks = self.marks(at..(at + BLOCK + MARK).min(range.end));
            marks.iter().find_map(|mark| self.is_past(part, mark, 0).map(|is_past| (*mark, is_past)))
        })
    }

    /// Where the next part starts in a range that starts with one.
    fn seam(&self, range: Range<u64>) -> Option<u64> {
        let mut from = range.start;
        loop {
            let marks = self.marks(from..(from + WHOLE).min(range.end));
            let mut part = self.part(&marks)?;
            let mut past = None;
            for mark in &marks {
                match self.is_past(&part, mark, LEAST_JUMP) {
                    Some(true) => past = past.or(Some(*mark)),
                    Some(false) if past.is_none() => part.last = *mark,
                    _ => {}
                }
            }
            let mut step = WHOLE;
            while past.is_none() && from + step / 2 < range.end {
                // The last block is the end of the file.
                let at = (from + step).min(range.end.saturating_sub(BLOCK)).max(part.last.at);
                match self.probe(&part, at..(at + BETWEEN_MARKS).min(range.end)) {
                    Some((mark, true)) => past = Some(mark),
                    Some((mark, false)) => part.last = mark,
                    None => {}
                }
                step *= 2;
            }
            let mut end = past?.at;
            while end.saturating_sub(part.last.at) > WHOLE {
                let middle = part.last.at + (end - part.last.at) / 2;
                match self.probe(&part, middle..end) {
                    Some((mark, false)) => part.last = mark,
                    Some((mark, true)) => end = mark.at,
                    None => end = middle,
                }
            }
            match self.start_after(part, (end + 2 * WHOLE).min(range.end)) {
                Ok(start) => return Some(start).filter(|start| *start > range.start),
                // It was only a damaged time.
                Err(last) => from = last.max(end) + 1,
            }
        }
    }

    /// Where exactly the part after this one starts, `Err` with the last mark when there is none up to `end`.
    fn start_after(&self, mut part: Part, end: u64) -> Result<u64, u64> {
        let from = part.last.at;
        let block = self.read(from..end);
        let marks = (self.find_marks)(&block, from);
        if self.is_ogg {
            let start = marks.iter().find(|mark| mark.is_first && !part.streams.contains(&mark.stream));
            return start.map(|mark| mark.at).ok_or(end);
        }
        let marks: Vec<Mark> = marks.into_iter().filter(|mark| part.streams.contains(&mark.stream)).collect();
        for pair in marks.windows(2) {
            let (mark, next) = (pair[0], pair[1]);
            if mark.time < part.last.time - LEAST_JUMP {
                let follows = |step: i64| (0..LONGEST_STEP).contains(&step);
                let is_clock_end = follows((mark.time - part.last.time).rem_euclid(CLOCK_END));
                // A damaged time is alone.
                if !is_clock_end && follows(next.time - mark.time) {
                    let between = &block[(part.last.at - from) as usize..(mark.at - from) as usize];
                    let early = self.is_transport.then(|| early_packet(between, part.last.time, mark.time)).flatten();
                    return Ok(early.map_or(mark.at, |at| part.last.at + at as u64));
                }
            }
            part.last = mark;
        }
        Err(part.last.at)
    }
}

// ---- MPEG-TS: packets of 188 bytes, some with a clock

/// The first packet from `from` on, and how far the next one is.
fn first_packet(block: &[u8], from: usize) -> Option<(usize, usize)> {
    (from..block.len()).find_map(|at| {
        let is_step = |size: &usize| (0..6).all(|number| block.get(at + number * size) == Some(&0x47));
        [188, 192, 204].into_iter().find(is_step).map(|size| (at, size))
    })
}

fn for_each_packet(block: &[u8], mut each: impl FnMut(usize, &[u8])) {
    let Some((mut at, mut size)) = first_packet(block, 0) else { return };
    while let Some(packet) = block.get(at..at + 188) {
        if packet[0] == 0x47 {
            each(at, packet);
            at += size;
        } else if let Some(next) = first_packet(block, at) {
            (at, size) = next;
        } else {
            return;
        }
    }
}

fn transport_marks(block: &[u8], from: u64) -> Vec<Mark> {
    let mut marks = Vec::new();
    for_each_packet(block, |at, packet| {
        let has_clock = packet[3] & 0x20 != 0 && packet[4] >= 7 && packet[5] & 0x10 != 0;
        if has_clock {
            let time = packet[6..11].iter().fold(0, |time, byte| time << 8 | i64::from(*byte)) >> 7;
            let stream = u32::from(packet[1] & 0x1f) << 8 | u32::from(packet[2]);
            marks.push(Mark { at: from + at as u64, stream, time, is_first: false });
        }
    });
    marks
}

/// The first packet of a part may come before its first clock. Its own time tells which clock it belongs to.
fn early_packet(block: &[u8], last: i64, next: i64) -> Option<usize> {
    let mut found = None;
    for_each_packet(block, |at, packet| {
        let payload = 4 + if packet[3] & 0x20 != 0 { 1 + packet[4] as usize } else { 0 };
        if packet[1] & 0x40 != 0
            && let Some(header) = packet.get(payload..payload + 14)
            && header.starts_with(&[0, 0, 1])
            && header[7] & 0x80 != 0
        {
            let time = mpeg_time(&header[9..14]);
            if (time - next).abs() < (time - last).abs() {
                found.get_or_insert(at);
            }
        }
    });
    found
}

// ---- MPEG-PS: packs that start with a clock

fn program_marks(block: &[u8], from: u64) -> Vec<Mark> {
    let packs = block.windows(9).enumerate().filter(|(_, pack)| pack.starts_with(&[0, 0, 1, 0xba]));
    let marks = packs.filter_map(|(at, pack)| {
        let time = match pack[4] >> 4 {
            // MPEG-1
            2 => mpeg_time(&pack[4..9]),
            4..8 => {
                let [a, b, c, d, e] = [pack[4], pack[5], pack[6], pack[7], pack[8]].map(i64::from);
                (a >> 3 & 7) << 30 | (a & 3) << 28 | b << 20 | (c >> 3) << 15 | (c & 3) << 13 | d << 5 | e >> 3
            }
            _ => return None,
        };
        Some(Mark { at: from + at as u64, stream: 0, time, is_first: false })
    });
    marks.collect()
}

/// 33 bits as MPEG writes them into five bytes: 3, 15 and 15, each with one more bit after it.
fn mpeg_time(bytes: &[u8]) -> i64 {
    let bytes = [0, 1, 2, 3, 4].map(|index| i64::from(bytes[index]));
    (bytes[0] >> 1 & 7) << 30 | bytes[1] << 22 | (bytes[2] >> 1) << 15 | bytes[3] << 7 | bytes[4] >> 1
}

// ---- Ogg: pages, whose streams have new numbers in every part

fn ogg_marks(block: &[u8], from: u64) -> Vec<Mark> {
    let pages = block.windows(18).enumerate().filter(|(_, page)| page.starts_with(b"OggS\0"));
    let marks = pages.map(|(at, page)| {
        let stream = u32::from_le_bytes([page[14], page[15], page[16], page[17]]);
        Mark { at: from + at as u64, stream, time: 0, is_first: page[5] & 2 != 0 }
    });
    marks.collect()
}
