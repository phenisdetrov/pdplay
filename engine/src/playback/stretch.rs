//! Plays sound faster or slower without changing its pitch.
//!
//! The output is built from overlapping pieces of the input. Each next piece is looked for near the place that the
//! speed asks for, where it continues the previous one best (WSOLA).

use crate::sound::SoundFormat;
use std::f32::consts::PI;

pub struct Stretch {
    rate: f64,
    channels: usize,
    speed: f64,
    /// How much of the output is made at a time; a piece of the input is twice as long. Lengths are in samples of one
    /// channel.
    hop: usize,
    /// How far from its place a piece may be.
    search: usize,
    fade_in: Vec<f32>,

    input: Vec<f32>,
    /// The time of the first sample of the input.
    start: f64,
    has_ended: bool,
    /// Where in the input the next piece should be, and where the last one would go on by itself.
    next: f64,
    natural: Option<usize>,
    /// The second half of the last piece, faded out.
    tail: Vec<f32>,

    output: Vec<f32>,
    /// How much of the output is taken already.
    taken: usize,
    /// The time of the first sample of the output.
    output_start: f64,
}

impl Stretch {
    /// Goes on from `start`.
    pub fn new(format: SoundFormat, speed: f64, start: f64) -> Self {
        let (hop, channels) = (format.rate as usize / 50, format.channels as usize);
        Self {
            rate: f64::from(format.rate),
            channels,
            speed,
            hop,
            search: hop / 2,
            fade_in: (0..hop).map(|index| 0.5 - 0.5 * (PI * (index as f32 + 0.5) / hop as f32).cos()).collect(),
            input: Vec::new(),
            start,
            has_ended: false,
            next: 0.0,
            natural: None,
            tail: vec![0.0; hop * channels],
            output: Vec::new(),
            taken: 0,
            output_start: start,
        }
    }

    pub fn set_speed(&mut self, speed: f64) {
        self.speed = speed;
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.input.extend_from_slice(samples);
    }

    /// No more input follows.
    pub fn finish(&mut self) {
        self.has_ended = true;
    }

    fn length(&self) -> usize {
        self.input.len() / self.channels
    }

    /// Up to which time there is sound.
    pub fn end(&self) -> f64 {
        self.start + self.length() as f64 / self.rate
    }

    /// The time in the file of what `read` gives next.
    pub fn position(&self) -> f64 {
        if self.taken == self.output.len() {
            return self.start + self.next / self.rate;
        }
        self.output_start + (self.taken / self.channels) as f64 * self.speed / self.rate
    }

    /// Passes over what comes before a time that is not after the end.
    pub fn skip_to(&mut self, time: f64) {
        if time <= self.position() {
            return;
        }
        self.next = (time - self.start) * self.rate;
        self.natural = None;
        self.tail.fill(0.0);
        self.output.clear();
        self.taken = 0;
        self.forget();
    }

    /// Fills `output` and tells how much of it was there.
    pub fn read(&mut self, output: &mut [f32]) -> usize {
        let mut count = 0;
        while count < output.len() {
            if self.taken == self.output.len() && !self.make() {
                break;
            }
            let length = (output.len() - count).min(self.output.len() - self.taken);
            output[count..count + length].copy_from_slice(&self.output[self.taken..][..length]);
            self.taken += length;
            count += length;
        }
        count
    }

    fn sample(&self, index: usize, channel: usize) -> f32 {
        self.input.get(index * self.channels + channel).copied().unwrap_or(0.0)
    }

    /// Makes the next part of the output if there is enough input for it.
    fn make(&mut self) -> bool {
        let wanted = self.next.round() as usize;
        let needed = (wanted + self.search).max(self.natural.unwrap_or(0)) + 2 * self.hop;
        let is_enough = if self.has_ended { wanted < self.length() } else { needed <= self.length() };
        if !is_enough {
            return false;
        }
        let from = match self.natural {
            None => wanted,
            Some(natural) if self.speed == 1.0 => natural,
            Some(natural) => self.best_place(wanted, natural),
        };
        self.output_start = self.start + self.next / self.rate;
        self.taken = 0;
        self.output.clear();
        for index in 0..self.hop {
            let fade_in = if self.natural.is_some() { self.fade_in[index] } else { 1.0 };
            for channel in 0..self.channels {
                let last = self.tail[index * self.channels + channel];
                self.output.push(last + self.sample(from + index, channel) * fade_in);
                self.tail[index * self.channels + channel] =
                    self.sample(from + self.hop + index, channel) * (1.0 - self.fade_in[index]);
            }
        }
        let natural = from + self.hop;
        self.natural = Some(natural);
        self.next = if self.speed == 1.0 { natural as f64 } else { self.next + self.hop as f64 * self.speed };
        self.forget();
        true
    }

    /// Drops the input that is not needed any more.
    fn forget(&mut self) {
        let needed = (self.next as usize).saturating_sub(self.search);
        let count = self.natural.map_or(needed, |natural| natural.min(needed)).min(self.length());
        self.input.drain(..count * self.channels);
        self.start += count as f64 / self.rate;
        self.next -= count as f64;
        self.natural = self.natural.map(|natural| natural - count);
    }

    /// Where near `wanted` the input looks most like what comes at `natural`.
    fn best_place(&self, wanted: usize, natural: usize) -> usize {
        // Every fourth sample is enough to compare shapes.
        const STRIDE: usize = 4;
        let mono = |start: usize, length: usize| -> Vec<f32> {
            let sum = |index| (0..self.channels).map(|channel| self.sample(index, channel)).sum();
            (start..start + length).map(sum).collect()
        };
        let first = wanted.saturating_sub(self.search);
        let model = mono(natural, self.hop);
        let area = mono(first, wanted + self.search - first + self.hop);
        let mut best = (f32::MIN, wanted);
        for offset in 0..=area.len() - self.hop {
            let (mut product, mut energy) = (0.0, 1e-9);
            for index in (0..self.hop).step_by(STRIDE) {
                product += model[index] * area[offset + index];
                energy += area[offset + index] * area[offset + index];
            }
            let score = product / energy.sqrt();
            if score > best.0 {
                best = (score, first + offset);
            }
        }
        best.1
    }
}
