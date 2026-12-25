//! The sound of a file as a stream.

use super::{
    Owned, Packet,
    decoder::{Decoder, Output},
    ffi,
    input::Input,
    is_ok,
};
use crate::{
    error::Error,
    sound::{Sound, SoundFormat},
    stream::{self, Received, Stream},
};
use std::{ops::RangeInclusive, sync::Arc};

/// The samples a second that sound can have. A file outside of it is damaged: the lowest ones leave nothing to build a
/// piece of sound from, the highest ones ask for gigabytes.
const RATES: RangeInclusive<i32> = 1000..=10_000_000;

pub(super) struct Sounds {
    input: Input,
    decoder: Decoder,
}

/// `None` when the file has no sound.
pub fn format(info: &ffi::Info) -> Result<Option<SoundFormat>, Error> {
    if info.has_sound == 0 {
        return Ok(None);
    }
    if !RATES.contains(&info.sample_rate) {
        return Err(Error::new("avformat_find_stream_info", format!("sample rate of {} Hz", info.sample_rate)));
    }
    Ok(Some(SoundFormat { rate: info.sample_rate as u32, channels: info.channels.max(1) as u16 }))
}

impl Sounds {
    pub fn new(input: Input) -> Result<Self, Error> {
        let decoder = Decoder::open(&input, ffi::SOUND, None)?;
        Ok(Self { input, decoder })
    }
}

impl Stream for Sounds {
    type Data = Packet;
    type Frame = Arc<super::Frame>;
    type Item = Sound;

    fn read(&mut self) -> Result<Option<stream::Packet<Packet>>, Error> {
        self.input.read(ffi::SOUND)
    }

    fn seek(&mut self, seconds: f64) -> Result<(), Error> {
        self.input.seek(seconds)
    }

    fn send(&mut self, packet: Option<&Packet>) -> Result<(), Error> {
        self.decoder.send(packet)
    }

    fn receive(&mut self) -> Result<Received<Self::Frame>, Error> {
        Ok(match self.decoder.receive()? {
            Output::Frame(frame, _) => {
                let sound = describe(&self.decoder, &frame);
                if !RATES.contains(&sound.sample_rate) || sound.channels < 1 {
                    return Err(Error::new("avcodec", "damaged data"));
                }
                Received::Frame {
                    frame: Arc::new(frame),
                    time: Some(sound.time).filter(|time| !time.is_nan()),
                    duration: f64::from(sound.samples) / f64::from(sound.sample_rate),
                }
            }
            Output::Hungry => Received::Hungry,
            Output::End => Received::End,
        })
    }

    fn flush(&mut self) {
        self.decoder.flush();
    }

    fn finish(&mut self, frame: Self::Frame, time: f64, _duration: f64) -> Result<Sound, Error> {
        let sound = describe(&self.decoder, &frame);
        let mut samples = vec![0.0; sound.samples as usize * sound.channels as usize];
        if !is_ok(unsafe { ffi::pd_sound_samples(frame.get(), samples.as_mut_ptr()) }) {
            return Err(Error::new("pd_sound_samples", "unsupported sample format"));
        }
        let format = SoundFormat { rate: sound.sample_rate as u32, channels: sound.channels as u16 };
        Ok(Sound { time, format, samples })
    }
}

fn describe(decoder: &Decoder, frame: &Owned<ffi::Frame>) -> ffi::Sound {
    let mut sound = ffi::Sound::default();
    unsafe { ffi::pd_sound_describe(decoder.raw(), frame.get(), &mut sound) };
    sound
}
