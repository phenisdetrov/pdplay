//! What is heard.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundFormat {
    pub rate: u32,
    pub channels: u16,
}

/// A piece of sound: one sample for each channel, then the next ones.
#[derive(Clone, Debug)]
pub struct Sound {
    /// When it starts, in seconds.
    pub time: f64,
    pub format: SoundFormat,
    pub samples: Vec<f32>,
}

impl Sound {
    /// In seconds.
    pub fn duration(&self) -> f64 {
        (self.samples.len() / self.format.channels as usize) as f64 / f64::from(self.format.rate)
    }
}
