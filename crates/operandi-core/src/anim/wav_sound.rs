//! A WAV read into memory for the timeline: its samples to play and its
//! peaks to draw (spec TA-20, TA-60). Reading takes a moment for a long
//! recording, so the app does it on a thread.
use crate::Result;
use crate::anim::timeline_audio::check_wav;
use std::path::Path;

/// Sample frames in one bucket of the finest peak level.
const BUCKET: usize = 64;
/// How many buckets of one level make one of the next.
const LEVEL_STEP: usize = 4;

/// The lowest and highest sample in a stretch.
type Peak = (f32, f32);

/// A whole WAV, as mono or stereo samples from -1 to 1.
pub struct WavSound {
    /// Sample frames a second.
    rate: u32,
    /// 1 or 2; a file with more is mixed down to one.
    channels: usize,
    /// Interleaved.
    samples: Vec<f32>,
    /// Finest first; each level is [`LEVEL_STEP`] times coarser.
    peaks: Vec<Vec<Peak>>,
}

impl WavSound {
    /// Reads the WAV at `path`, refusing what [`check_wav`] refuses.
    pub fn read(path: &Path) -> Result<WavSound> {
        check_wav(path)?;
        let damaged = |e: hound::Error| format!("Couldn't read {}: {e}", path.display());
        let reader = hound::WavReader::open(path).map_err(damaged)?;
        let spec = reader.spec();
        let samples: std::result::Result<Vec<f32>, hound::Error> = match spec.sample_format {
            hound::SampleFormat::Float => reader.into_samples::<f32>().collect(),
            hound::SampleFormat::Int => {
                let full = 2f32.powi(i32::from(spec.bits_per_sample) - 1);
                let samples = reader.into_samples::<i32>();
                samples.map(|s| s.map(|s| s as f32 / full)).collect()
            }
        };
        let samples = samples.map_err(damaged)?;
        Ok(Self::new(
            spec.sample_rate,
            usize::from(spec.channels),
            samples,
        ))
    }

    /// A sound from interleaved `samples`.
    pub fn new(rate: u32, channels: usize, samples: Vec<f32>) -> WavSound {
        let (channels, samples) = match channels {
            1 | 2 => (channels, samples),
            n => {
                let mix = |frame: &[f32]| frame.iter().sum::<f32>() / n as f32;
                (1, samples.chunks_exact(n.max(1)).map(mix).collect())
            }
        };
        let mut finest = Vec::with_capacity(samples.len() / (BUCKET * channels) + 1);
        finest.extend(samples.chunks(BUCKET * channels).map(peak_of));
        let mut peaks = vec![finest];
        while let Some(last) = peaks.last().filter(|l| l.len() > LEVEL_STEP) {
            let coarser = last.chunks(LEVEL_STEP).filter_map(join).collect();
            peaks.push(coarser);
        }
        WavSound {
            rate,
            channels,
            samples,
            peaks,
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Its length in sample frames.
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }

    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / f64::from(self.rate)
    }

    /// The left and right sample of `frame`; silence outside the sound.
    pub fn stereo(&self, frame: i64) -> [f32; 2] {
        let frame = usize::try_from(frame).ok().filter(|f| *f < self.frames());
        let Some(at) = frame.map(|f| f * self.channels) else {
            return [0.; 2];
        };
        [self.samples[at], self.samples[at + self.channels - 1]]
    }

    /// The lowest and highest sample between two places in seconds; `None`
    /// outside the sound. Takes about the same time for any stretch.
    pub fn peak(&self, from: f64, to: f64) -> Option<Peak> {
        let rate = f64::from(self.rate);
        if to <= 0. || from >= self.seconds() || to < from {
            return None;
        }
        let first = (from.max(0.) * rate) as usize;
        let last = ((to * rate).ceil() as usize).clamp(first + 1, self.frames().max(first + 1));
        if last - first < 2 * BUCKET {
            let end = (last * self.channels).min(self.samples.len());
            let start = (first * self.channels).min(end);
            return (start < end).then(|| peak_of(&self.samples[start..end]));
        }
        // The coarsest level that still has two buckets in the stretch.
        let mut size = BUCKET;
        let mut level = &self.peaks[0];
        for coarser in &self.peaks[1..] {
            if size * LEVEL_STEP * 2 > last - first {
                break;
            }
            size *= LEVEL_STEP;
            level = coarser;
        }
        let end = last.div_ceil(size).min(level.len());
        join(&level[(first / size).min(end)..end])
    }
}

fn peak_of(samples: &[f32]) -> Peak {
    let start = samples.first().copied().unwrap_or_default();
    samples
        .iter()
        .fold((start, start), |(lo, hi), s| (lo.min(*s), hi.max(*s)))
}

fn join(peaks: &[Peak]) -> Option<Peak> {
    let joined = |a: Peak, b: Peak| (a.0.min(b.0), a.1.max(b.1));
    peaks.iter().copied().reduce(joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_find_one_loud_sample_at_every_zoom() {
        let mut samples = vec![0.; 48_000];
        samples[30_000] = 0.9;
        samples[30_001] = -0.7;
        let sound = WavSound::new(48_000, 1, samples);
        assert_eq!(sound.seconds(), 1.);
        for (from, to) in [(0., 1.), (0.5, 0.75), (0.62, 0.63), (0.6249, 0.6251)] {
            assert_eq!(sound.peak(from, to), Some((-0.7, 0.9)), "{from} to {to}");
        }
        assert_eq!(sound.peak(0., 0.5), Some((0., 0.)));
        assert_eq!(sound.peak(-1., -0.5), None);
        assert_eq!(sound.peak(1., 1.5), None);
        assert_eq!(sound.peak(0.5, 9.), Some((-0.7, 0.9)));
    }

    #[test]
    fn mono_plays_on_both_sides_and_many_channels_are_mixed() {
        let mono = WavSound::new(10, 1, vec![0.25, 0.5]);
        assert_eq!(mono.stereo(1), [0.5, 0.5]);
        assert_eq!([mono.stereo(-1), mono.stereo(2)], [[0.; 2]; 2]);
        let stereo = WavSound::new(10, 2, vec![0.1, 0.2, 0.3, 0.4]);
        assert_eq!((stereo.frames(), stereo.stereo(1)), (2, [0.3, 0.4]));
        let four = WavSound::new(10, 4, vec![1., 0., 0., 0.]);
        assert_eq!((four.frames(), four.stereo(0)), (1, [0.25, 0.25]));
    }
}
