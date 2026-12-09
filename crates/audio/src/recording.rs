//! Capturing a spoken prompt.
//!
//! The agent receives the audio itself: nothing here transcribes it. Capture is
//! levelled to mono 16-bit PCM at [`RECORDING_SAMPLE_RATE`], which keeps a
//! minute of speech under two megabytes while staying above the range speech
//! recognition models are trained on.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use parking_lot::Mutex;
use rodio::{ChannelCount, SampleRate, nz};

use crate::audio_pipeline::open_input_stream;
use crate::wav;

/// Rate the agent receives.
pub const RECORDING_SAMPLE_RATE: SampleRate = nz!(16_000);
/// Agents take single-channel audio, so stereo input is downmixed here.
pub const RECORDING_CHANNELS: ChannelCount = nz!(1);
/// Hard stop, so a recording the user walked away from cannot grow without
/// bound.
pub const MAX_RECORDING_DURATION: Duration = Duration::from_secs(120);

/// A finished capture, ready to hand to an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording {
    samples: Vec<i16>,
}

impl Recording {
    /// Wraps samples captured elsewhere, such as a fixture or a replay.
    pub fn from_pcm16(samples: Vec<i16>) -> Self {
        Self { samples }
    }

    /// The captured mono 16-bit PCM samples.
    pub fn samples(&self) -> &[i16] {
        &self.samples
    }

    pub fn duration(&self) -> Duration {
        Duration::from_secs_f64(self.samples.len() as f64 / RECORDING_SAMPLE_RATE.get() as f64)
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// The capture as a WAV file, which is what a prompt attaches.
    pub fn to_wav(&self) -> Vec<u8> {
        wav::encode_pcm16_mono(&self.samples, RECORDING_SAMPLE_RATE.get())
    }
}

/// A microphone capture in progress.
///
/// Capture runs on its own thread because the microphone source blocks on the
/// device's callback; dropping the recorder stops and joins it.
pub struct Recorder {
    samples: Arc<Mutex<Vec<i16>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Recorder {
    /// Opens the microphone and starts capturing.
    pub fn start(device_id: Option<cpal::DeviceId>) -> anyhow::Result<Self> {
        let microphone = open_input_stream(device_id)?;
        let source = rodio::source::UniformSourceIterator::new(
            microphone,
            RECORDING_CHANNELS,
            RECORDING_SAMPLE_RATE,
        );

        let samples = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let handle = std::thread::Builder::new()
            .name("audio-recording".into())
            .spawn({
                let samples = samples.clone();
                let stop = stop.clone();
                move || {
                    let cap = RECORDING_SAMPLE_RATE.get() as usize
                        * MAX_RECORDING_DURATION.as_secs() as usize;
                    for sample in source {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        let mut samples = samples.lock();
                        if samples.len() >= cap {
                            break;
                        }
                        samples.push(sample_to_i16(sample));
                    }
                    // The source ended or the cap was reached, so nobody is
                    // capturing any more and the caller may stop early.
                    stop.store(true, Ordering::Relaxed);
                }
            })?;

        Ok(Self {
            samples,
            stop,
            handle: Some(handle),
        })
    }

    /// Whether the microphone is still being read.
    ///
    /// Goes false on its own when the duration cap is reached, so a caller that
    /// shows a recording indicator can follow the recorder instead of a timer.
    pub fn is_capturing(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }

    /// How much has been captured so far.
    pub fn duration(&self) -> Duration {
        let samples = self.samples.lock().len();
        Duration::from_secs_f64(samples as f64 / RECORDING_SAMPLE_RATE.get() as f64)
    }

    /// Stops capture and returns what was recorded.
    pub fn stop(mut self) -> Recording {
        self.finish()
    }

    fn finish(&mut self) -> Recording {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take()
            && handle.join().is_err()
        {
            log::error!("audio capture thread panicked; keeping the samples it produced");
        }
        Recording {
            samples: std::mem::take(&mut *self.samples.lock()),
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.finish();
    }
}

/// Converts a normalized sample to 16-bit PCM, clipping overshoot.
fn sample_to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_scaled_to_the_full_sixteen_bit_range() {
        assert_eq!(sample_to_i16(0.0), 0);
        assert_eq!(sample_to_i16(1.0), i16::MAX);
        assert_eq!(sample_to_i16(-1.0), -i16::MAX);
        assert_eq!(sample_to_i16(0.5), 16_384);
    }

    #[test]
    fn overshoot_is_clipped_instead_of_wrapping() {
        assert_eq!(sample_to_i16(4.0), i16::MAX);
        assert_eq!(sample_to_i16(-4.0), -i16::MAX);
        assert_eq!(sample_to_i16(f32::INFINITY), i16::MAX);
    }

    #[test]
    fn a_recording_reports_its_duration_and_encodes_as_wav() {
        let recording = Recording {
            samples: vec![0; RECORDING_SAMPLE_RATE.get() as usize],
        };

        assert_eq!(recording.duration(), Duration::from_secs(1));
        assert!(!recording.is_empty());
        assert_eq!(recording.to_wav().len(), wav::HEADER_LEN + 32_000);
    }
}
