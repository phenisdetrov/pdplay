//! A video that is made up: each picture is its number.

use pdplay_engine::{
    error::Error,
    file::Opened,
    picture::{Content, Picture},
    stream::{Lead, Packet, Received, Stream, Streamed},
};
use std::{
    ops::Range,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

/// The length of a picture.
const LENGTH: f64 = 0.04;

/// Every second picture is coded after the one that follows it, and nothing else is decoded from it.
#[derive(Clone)]
pub struct Made {
    pub count: usize,
    /// How many pictures there are from one keyframe to the next.
    pub distance: usize,
    /// What decoding takes for each picture that is not left out.
    pub cost: Duration,
    /// Nothing gets decoded while this is locked.
    pub gate: Arc<Mutex<()>>,
    /// Pictures that are not there.
    pub gap: Range<usize>,
    /// Reading fails here.
    pub fails_at: Option<usize>,
    /// Reading fails with a crash.
    pub crashes: bool,
    /// The first decoder cannot decode this one, and a second one takes over.
    pub breaks_at: Option<usize>,
    /// What a picture takes in memory, as far as the player knows.
    pub bytes: u32,
    /// Whether the file has a list of its keyframes.
    pub is_listed: bool,
    pub counts: Arc<Counts>,
}

#[derive(Default)]
pub struct Counts {
    pub read: AtomicUsize,
    pub decoded: AtomicUsize,
    pub left_out: AtomicUsize,
}

impl Counts {
    /// What was counted since the last time.
    pub fn take(count: &AtomicUsize) -> usize {
        count.swap(0, Ordering::Relaxed)
    }
}

impl Default for Made {
    fn default() -> Self {
        Self {
            count: 1500,
            distance: 250,
            cost: Duration::ZERO,
            gate: Arc::default(),
            gap: 0..0,
            fails_at: None,
            crashes: false,
            breaks_at: None,
            bytes: 3,
            is_listed: true,
            counts: Arc::default(),
        }
    }
}

impl Made {
    pub fn track(&self) -> Streamed<Decoder> {
        let decoder = Decoder {
            made: self.clone(),
            next: 0,
            last: None,
            inside: Vec::new(),
            leaves_out: false,
            has_ended: false,
        };
        Streamed::new(decoder, Lead::default())
    }

    pub fn open(&self) -> Opened {
        Opened {
            duration: Some(self.count as f64 * LENGTH),
            sound_format: None,
            is_still: false,
            pictures: Some(Box::new(self.track())),
            sound: None,
            cover: None,
            subtitles: None,
        }
    }

    /// The number of what is coded at a place.
    fn at(&self, place: usize) -> usize {
        let (start, offset) = (place / self.distance * self.distance, place % self.distance);
        let end = (start + self.distance).min(self.count);
        match offset {
            0 => place,
            offset if offset % 2 == 0 => place - 1,
            _ if place + 1 < end => place + 1,
            _ => place,
        }
    }

    fn is_needless(&self, place: usize) -> bool {
        self.at(place) < place
    }
}

/// The number that a picture shows.
pub fn number(picture: &Picture) -> usize {
    let bytes: Vec<usize> = (0..3).map(|plane| super::rows(picture, plane)[0].into()).collect();
    assert_eq!(bytes[2], 0, "a picture was decoded without those before it");
    bytes[0] + 256 * bytes[1]
}

pub struct Decoder {
    made: Made,
    /// The place that is read next.
    next: usize,
    /// The last place that others are decoded from.
    last: Option<usize>,
    /// Numbers, and whether they are right.
    inside: Vec<(usize, bool)>,
    leaves_out: bool,
    has_ended: bool,
}

impl Stream for Decoder {
    type Data = usize;
    type Frame = (usize, bool);
    type Item = Picture;

    fn read(&mut self) -> Result<Option<Packet<usize>>, Error> {
        while self.made.gap.contains(&self.next) {
            self.next += 1;
        }
        let place = self.next;
        if place >= self.made.count {
            return Ok(None);
        }
        if self.made.fails_at.is_some_and(|fails_at| place >= fails_at) {
            assert!(!self.made.crashes, "it was not made for this");
            return Err(Error::new("Disk::read", "it is gone"));
        }
        self.made.counts.read.fetch_add(1, Ordering::Relaxed);
        self.next += 1;
        Ok(Some(Packet {
            data: Some(place),
            is_key: place.is_multiple_of(self.made.distance),
            decoded_at: Some(place as f64 * LENGTH - LENGTH),
            played_at: Some(self.made.at(place) as f64 * LENGTH),
            duration: LENGTH,
            stream: 0,
            place: place as i64,
            is_sound: false,
            bytes: 1000,
        }))
    }

    fn seek(&mut self, seconds: f64) -> Result<(), Error> {
        self.next = (seconds / LENGTH + 1e-6) as usize / self.made.distance * self.made.distance;
        Ok(())
    }

    fn keyframe(&self, seconds: f64) -> Option<usize> {
        self.made.is_listed.then(|| (seconds / LENGTH + 1e-3) as usize / self.made.distance)
    }

    fn send(&mut self, place: Option<&usize>) -> Result<(), Error> {
        let Some(&place) = place else {
            self.has_ended = true;
            return Ok(());
        };
        if self.made.breaks_at.is_some_and(|breaks_at| place >= breaks_at) {
            return Err(Error::new("Card", "it is broken"));
        }
        let is_needless = self.made.is_needless(place);
        if is_needless && self.leaves_out {
            self.made.counts.left_out.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        self.made.counts.decoded.fetch_add(1, Ordering::Relaxed);
        thread::sleep(self.made.cost);
        drop(self.made.gate.lock().unwrap());
        let mut before = (0..place).rev().filter(|place| !self.made.is_needless(*place));
        let is_right = place.is_multiple_of(self.made.distance) || self.last == before.next();
        self.inside.push((self.made.at(place), is_right));
        self.inside.sort();
        if !is_needless {
            self.last = Some(place);
        }
        Ok(())
    }

    fn receive(&mut self) -> Result<Received<(usize, bool)>, Error> {
        if self.inside.len() > 2 || self.has_ended && !self.inside.is_empty() {
            let frame = self.inside.remove(0);
            return Ok(Received::Frame { frame, time: Some(frame.0 as f64 * LENGTH), duration: LENGTH });
        }
        Ok(if self.has_ended { Received::End } else { Received::Hungry })
    }

    fn flush(&mut self) {
        self.inside.clear();
        (self.last, self.has_ended) = (None, false);
    }

    fn leave_out(&mut self, leaves_out: bool) {
        self.leaves_out = leaves_out;
    }

    fn finish(&mut self, (number, is_right): (usize, bool), time: f64, duration: f64) -> Result<Picture, Error> {
        let bytes = [(number % 256) as u8, (number / 256) as u8, u8::from(!is_right)];
        let mut picture = Picture { time, duration, ..Picture::of_bytes(&bytes, 3, (1, 1), false) };
        if let Content::Pixels(pixels) = &mut picture.content {
            pixels.planes[0].bytes_per_row = self.made.bytes - 2;
        }
        Ok(picture)
    }

    fn fall_back(&mut self) -> Result<bool, Error> {
        self.flush();
        Ok(self.made.breaks_at.take().is_some())
    }
}
