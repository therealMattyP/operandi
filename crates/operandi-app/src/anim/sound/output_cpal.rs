//! The default sound output on macOS and Windows, through `cpal`.
use super::{Lost, SharedMixer, lock};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};
use std::time::Instant;

/// Plays until dropped.
pub(super) struct Stream {
    _playing: cpal::Stream,
}

pub(super) fn open(mixer: SharedMixer, lost: Lost) -> Result<Stream, String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("this computer has no sound output")?;
    let config = device.default_output_config().map_err(|e| e.to_string())?;
    let format = config.sample_format();
    let config: StreamConfig = config.into();
    let playing = match format {
        SampleFormat::F32 => build::<f32>(&device, config, mixer, lost),
        SampleFormat::I16 => build::<i16>(&device, config, mixer, lost),
        SampleFormat::I32 => build::<i32>(&device, config, mixer, lost),
        SampleFormat::U8 => build::<u8>(&device, config, mixer, lost),
        SampleFormat::F64 => build::<f64>(&device, config, mixer, lost),
        other => return Err(format!("the sound output wants {other} samples")),
    }?;
    playing.play().map_err(|e| e.to_string())?;
    Ok(Stream { _playing: playing })
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    mixer: SharedMixer,
    lost: Lost,
) -> Result<cpal::Stream, String> {
    let (rate, channels) = (config.sample_rate, usize::from(config.channels));
    let mut mixed = Vec::new();
    let fill = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
        mixed.resize(out.len(), 0.);
        lock(&mixer).fill(&mut mixed, channels, rate, Instant::now());
        for (to, from) in out.iter_mut().zip(&mixed) {
            *to = T::from_sample(*from);
        }
    };
    let failed = move |e: cpal::Error| match e.kind() {
        // The output goes on after these.
        ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
        _ => lost(e.to_string()),
    };
    device
        .build_output_stream(config, fill, failed, None)
        .map_err(|e| e.to_string())
}
