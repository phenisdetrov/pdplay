//! Brings sound from one format to another.

use crate::sound::SoundFormat;
use std::{borrow::Cow, f64::consts::PI, sync::LazyLock};

/// So many waves of the highest tone that is kept take part in a new sample on each side of it.
const REACH: usize = 16;
/// The curve between two of its values is as good as straight.
const VALUES_PER_WAVE: usize = 256;

/// How much of a sample goes into a new one, by the distance between them in waves.
static WEIGHTS: LazyLock<Vec<f32>> = LazyLock::new(|| {
    let weight = |distance: f64| {
        let is_far = distance >= REACH as f64;
        let window = if is_far { 0.0 } else { 0.5 + 0.5 * (PI * distance / REACH as f64).cos() };
        let wave = if distance == 0.0 { 1.0 } else { (PI * distance).sin() / (PI * distance) };
        (wave * window) as f32
    };
    (0..(REACH + 2) * VALUES_PER_WAVE).map(|index| weight(index as f64 / VALUES_PER_WAVE as f64)).collect()
});

pub struct Resampler {
    from: SoundFormat,
    to: SoundFormat,
    /// How far apart the new samples are, and how long a wave of the highest tone is, both in old samples. Tones that
    /// the new rate has no place for are left out.
    step: f64,
    wave: f64,
    /// So many old samples on each side take part in a new one.
    reach: usize,
    /// What the next samples are made of, already in the new channels.
    input: Vec<f32>,
    /// Where in it the next one is.
    next: f64,
}

impl Resampler {
    pub fn new(from: SoundFormat, to: SoundFormat) -> Self {
        let step = f64::from(from.rate) / f64::from(to.rate);
        let wave = step.max(1.0);
        let reach = (REACH as f64 * wave).ceil() as usize;
        Self { from, to, step, wave, reach, input: vec![0.0; reach * to.channels as usize], next: reach as f64 }
    }

    pub fn is_for(&self, from: SoundFormat, to: SoundFormat) -> bool {
        (self.from, self.to) == (from, to)
    }

    pub fn resample<'a>(&mut self, samples: &'a [f32]) -> Cow<'a, [f32]> {
        let channels = self.to.channels as usize;
        let samples = remix(samples, self.from.channels as usize, channels);
        if self.from.rate == self.to.rate {
            return samples;
        }
        self.input.extend_from_slice(&samples);
        let count = self.input.len() / channels;
        let mut output = Vec::new();
        while self.next as usize + self.reach < count {
            let first = self.next as usize + 1 - self.reach;
            let start = output.len();
            output.resize(start + channels, 0.0);
            let taken = self.input[first * channels..].chunks_exact(channels).take(2 * self.reach);
            for (index, sample) in (first..).zip(taken) {
                let distance = (index as f64 - self.next).abs() / self.wave * VALUES_PER_WAVE as f64;
                let (place, rest) = (distance as usize, distance.fract() as f32);
                let weight = WEIGHTS[place] + (WEIGHTS[place + 1] - WEIGHTS[place]) * rest;
                for (sum, value) in output[start..].iter_mut().zip(sample) {
                    *sum += value * weight / self.wave as f32;
                }
            }
            self.next += self.step;
        }
        let used = (self.next as usize).saturating_sub(self.reach).min(count);
        self.input.drain(..used * channels);
        self.next -= used as f64;
        output.into()
    }
}

fn remix(samples: &[f32], from: usize, to: usize) -> Cow<'_, [f32]> {
    if from == to {
        return samples.into();
    }
    let mut output = Vec::with_capacity(samples.len() / from * to);
    for all in samples.chunks_exact(from) {
        match (from, to) {
            (1, _) => output.extend(std::iter::repeat_n(all[0], to)),
            (_, 1) => output.push(all.iter().sum::<f32>() / from as f32),
            // Front left and right come first, then the center; the rest goes to both sides.
            (_, 2) => {
                let rest: f32 = all[2..].iter().sum();
                let share = 1.0 / (1.0 + 0.5 * (from - 2) as f32);
                output.extend([(all[0] + 0.5 * rest) * share, (all[1] + 0.5 * rest) * share]);
            }
            _ => output.extend((0..to).map(|channel| all.get(channel).copied().unwrap_or(0.0))),
        }
    }
    output.into()
}
