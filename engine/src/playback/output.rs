//! Where finished sound goes.

use crate::{error::Error, sound::SoundFormat};
use cpal::{
    BufferSize, OutputCallbackInfo, SampleFormat, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::any::Any;

/// Fills a buffer; the second argument tells in how many seconds its start will be heard.
pub type Render = Box<dyn FnMut(&mut [f32], f64) + Send>;

pub trait SoundOutput: Send + Sync {
    /// Starts asking for sound. `wanted` is the format of the file; `make` gets the one that is really used. Goes on
    /// until the returned value is dropped.
    fn start(
        &self,
        wanted: SoundFormat,
        make: &mut dyn FnMut(SoundFormat) -> Render,
    ) -> Result<Box<dyn Any + Send>, Error>;
}

/// The default device of the system sound server.
pub struct SystemOutput;

impl SoundOutput for SystemOutput {
    fn start(
        &self,
        wanted: SoundFormat,
        make: &mut dyn FnMut(SoundFormat) -> Render,
    ) -> Result<Box<dyn Any + Send>, Error> {
        let device = cpal::default_host().default_output_device();
        let device = device.ok_or_else(|| Error::new("cpal::default_output_device", "None"))?;
        // The sound server converts better than we do, so the format of the file goes first.
        let mut formats = device.supported_output_configs().map_err(Error::of("cpal::supported_output_configs"))?;
        let has_wanted = formats.any(|format| {
            format.sample_format() == SampleFormat::F32
                && format.channels() == wanted.channels
                && (format.min_sample_rate()..=format.max_sample_rate()).contains(&wanted.rate)
        });
        let format = if has_wanted {
            wanted
        } else {
            let default = device.default_output_config().map_err(Error::of("cpal::default_output_config"))?;
            SoundFormat { rate: default.sample_rate(), channels: default.channels() }
        };
        let mut render = make(format);
        let config =
            StreamConfig { channels: format.channels, sample_rate: format.rate, buffer_size: BufferSize::Default };
        let ask = move |output: &mut [f32], info: &OutputCallbackInfo| {
            let time = info.timestamp();
            render(output, time.playback.duration_since(time.callback).as_secs_f64());
        };
        let stream = device.build_output_stream(config, ask, |_| {}, None);
        let stream = stream.map_err(Error::of("cpal::build_output_stream"))?;
        stream.play().map_err(Error::of("cpal::play"))?;
        Ok(Box::new(stream))
    }
}
