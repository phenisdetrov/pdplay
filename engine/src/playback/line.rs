//! The sound from the position on, without gaps: where the file has none, there is silence.

use super::{
    reader::{Order, Reel},
    resample::Resampler,
    stretch::Stretch,
};
use crate::{
    error::Error,
    sound::{Sound, SoundFormat},
    track::{Advance, Place},
};

/// So much is decoded ahead.
const AHEAD: f64 = 0.5;
/// So much has to be there to start with.
const TO_START: f64 = 0.1;
/// Times may be off by this much without a gap or an overlap.
const GAP: f64 = 0.05;
/// A gap that is longer than this is a mistake in the file, if not even the duration is known.
const LONGEST_GAP: f64 = 3600.0;
/// Silence is made in pieces of this length.
const SILENCE: f64 = 0.1;
/// The sound may be this much further than the picture that it goes on from.
const NEAR: f64 = 0.005;
/// So many samples are brought to the format of the device at a time.
const PIECE: usize = 256;

pub struct Line {
    format: SoundFormat,
    duration: Option<f64>,
    speed: f64,
    /// All that is ready to be played.
    stretch: Stretch,
    /// The file has no sound up to this time, and what comes next is this one.
    silent_until: f64,
    next: Option<Sound>,
    is_to_end: bool,

    /// Where the position has gone, until its sound is there.
    goal: Option<f64>,
    /// What the track is looking for. Otherwise it goes on after the last sound.
    looking_for: Option<f64>,
    /// There is not enough to start with.
    is_dry: bool,
    failure: Option<Error>,

    /// Sound in the format of the device that it has not asked for yet.
    resampler: Resampler,
    resampled: Vec<f32>,
}

impl Line {
    /// Of a file from its beginning, which is where a new track starts.
    pub fn new(format: SoundFormat, duration: Option<f64>, speed: f64) -> Self {
        Self {
            format,
            duration,
            speed,
            stretch: Stretch::new(format, speed, 0.0),
            silent_until: 0.0,
            next: None,
            is_to_end: false,
            goal: Some(0.0),
            looking_for: Some(0.0),
            is_dry: true,
            failure: None,
            resampler: Resampler::new(format, format),
            resampled: Vec::new(),
        }
    }

    pub fn set_speed(&mut self, speed: f64) {
        self.speed = speed;
        self.stretch.set_speed(speed);
    }

    pub fn failure(&self) -> Option<&Error> {
        self.failure.as_ref()
    }

    /// Whether there is not enough to go on.
    pub fn is_waiting(&self) -> bool {
        self.goal.is_some() || self.is_dry
    }

    /// Whether there is enough to go on for a while.
    pub fn is_fed(&self) -> bool {
        !self.is_waiting() && (self.is_to_end || self.buffered() >= TO_START)
    }

    fn buffered(&self) -> f64 {
        self.stretch.end() - self.stretch.position()
    }

    pub fn is_over(&self, position: f64) -> bool {
        self.goal.is_none() && self.is_to_end && self.next.is_none() && self.stretch.end() <= position
    }

    /// Moves to another time.
    pub fn go_to(&mut self, time: f64) {
        let is_here = self.goal.is_none() && self.stretch.position() - NEAR <= time && time <= self.stretch.end();
        self.is_dry = true;
        if is_here {
            self.skip_to(time);
        } else {
            self.goal = Some(time);
        }
        self.fill();
    }

    /// Passes over what comes before a time.
    pub fn skip_to(&mut self, time: f64) {
        self.resampled.clear();
        if time > self.stretch.end() {
            self.stretch = Stretch::new(self.format, self.speed, time);
        } else {
            self.stretch.skip_to(time);
        }
        self.fill();
    }

    fn restart(&mut self, time: f64) {
        self.stretch = Stretch::new(self.format, self.speed, time);
        (self.silent_until, self.next, self.is_to_end) = (time, None, false);
        self.resampler = Resampler::new(self.format, self.format);
        self.resampled.clear();
    }

    /// Fills `output` and tells how much of it was there, and what time in the file it starts at.
    pub fn read(&mut self, output: &mut [f32], format: SoundFormat) -> (usize, f64) {
        if !self.resampler.is_for(self.format, format) {
            self.resampler = Resampler::new(self.format, format);
            self.resampled.clear();
        }
        let waiting = (self.resampled.len() / format.channels as usize) as f64 / f64::from(format.rate);
        let position = self.stretch.position() - waiting * self.speed;
        let count = if format == self.format { self.stretch.read(output) } else { self.read_resampled(output) };
        self.is_dry = count < output.len() && !self.is_to_end;
        self.fill();
        (count, position)
    }

    fn read_resampled(&mut self, output: &mut [f32]) -> usize {
        let mut piece = vec![0.0; PIECE * self.format.channels as usize];
        while self.resampled.len() < output.len() {
            let count = self.stretch.read(&mut piece);
            if count == 0 {
                break;
            }
            self.resampled.extend_from_slice(&self.resampler.resample(&piece[..count]));
        }
        let count = output.len().min(self.resampled.len());
        output[..count].copy_from_slice(&self.resampled[..count]);
        self.resampled.drain(..count);
        count
    }

    /// Takes what comes next as far as it is needed.
    fn fill(&mut self) {
        let (rate, channels) = (f64::from(self.format.rate), self.format.channels as usize);
        while self.buffered() < AHEAD {
            let end = self.stretch.end();
            let latest = self.duration.unwrap_or(end + LONGEST_GAP);
            if let Some(sound) = self.next.as_ref().filter(|sound| (end + GAP..=latest).contains(&sound.time)) {
                self.silent_until = self.silent_until.max(sound.time);
            }
            let silence = (self.silent_until - end).min(SILENCE) * rate;
            if silence > 0.5 {
                self.stretch.push(&vec![0.0; silence.ceil() as usize * channels]);
            } else if let Some(sound) = self.next.take() {
                let early = Some(end - sound.time).filter(|early| *early > GAP).unwrap_or(0.0);
                let first = (early * rate).round() as usize * channels;
                self.stretch.push(sound.samples.get(first..).unwrap_or_default());
            } else {
                break;
            }
        }
        if self.is_to_end && self.next.is_none() {
            self.stretch.finish();
        }
        self.is_dry &= !self.is_to_end && self.buffered() < TO_START;
    }
}

impl Reel<Sound> for Line {
    fn lacks(&self, _position: f64, _runs: bool) -> bool {
        let is_known = self.is_to_end || self.next.is_some() || self.silent_until > self.stretch.end();
        self.goal.is_some() || !is_known && self.buffered() < AHEAD
    }

    fn order(&mut self, position: f64, runs: bool, _leads_to: &dyn Fn(f64) -> bool) -> Option<Order> {
        if !self.lacks(position, runs) {
            return None;
        }
        match self.goal {
            Some(time) if self.looking_for != Some(time) => {
                self.looking_for = Some(time);
                Some(Order::Go(Place::At { time, with_first: false }))
            }
            _ => Some(Order::GoOn),
        }
    }

    fn receive(&mut self, result: Result<Advance<Sound>, Error>) {
        let advance = result.unwrap_or_else(|error| {
            self.failure = Some(error);
            Advance::End
        });
        if let Some(time) = self.looking_for {
            if self.goal != Some(time) || matches!(advance, Advance::Nothing(until) if until <= time) {
                return;
            }
            let start = if let Advance::Item(sound) = &advance { sound.time.min(time) } else { time };
            self.restart(start);
        }
        match advance {
            Advance::Item(sound) => self.next = Some(sound),
            Advance::Nothing(until) => self.silent_until = self.silent_until.max(until),
            Advance::End => self.is_to_end = true,
            Advance::First(_) => {}
        }
        self.fill();
        if self.looking_for.take().is_some()
            && let Some(time) = self.goal.take()
        {
            self.skip_to(time);
        }
    }
}
