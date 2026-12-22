//! The recording, as the interfaces hand it over: 16-bit signed samples, little-endian, one
//! channel, [`SAMPLE_RATE`] per second. The cloud engines get it as a WAV file.

use super::DictationError;

/// Samples per second the interfaces record at (what Wispr Flow asks for; ElevenLabs takes it).
pub const SAMPLE_RATE: u32 = 16_000;
/// Bytes per sample: 16-bit, one channel.
const BYTES_PER_SAMPLE: usize = 2;
/// Shorter is a click on the microphone by mistake (ElevenLabs needs 100 ms at least).
pub const MIN_MILLIS: u64 = 300;
/// Wispr Flow takes 6 minutes at most; the interfaces stop at [`MAX_SECONDS`].
pub const MAX_SECONDS: u32 = 300;
/// What the core still accepts: the interfaces' limit, and some slack.
const MAX_ACCEPTED_SECONDS: u64 = 360;

/// The length of a recording of `bytes` bytes, in milliseconds.
pub fn duration_millis(bytes: usize) -> u64 {
    (bytes / BYTES_PER_SAMPLE) as u64 * 1000 / u64::from(SAMPLE_RATE)
}

/// A recording the engines can take: whole samples, neither too short nor too long.
pub fn check(pcm16: &[u8]) -> Result<(), DictationError> {
    if !pcm16.len().is_multiple_of(BYTES_PER_SAMPLE) {
        return Err(DictationError::BadAudio);
    }
    let millis = duration_millis(pcm16.len());
    if millis < MIN_MILLIS {
        return Err(DictationError::TooShort);
    }
    if millis > MAX_ACCEPTED_SECONDS * 1000 {
        return Err(DictationError::TooLong);
    }
    Ok(())
}

/// The recording as a WAV file: the 44-byte RIFF header (PCM, mono, 16 kHz, 16 bits), then
/// the samples.
pub fn wav(pcm16: &[u8]) -> Vec<u8> {
    let data_len = pcm16.len() as u32;
    let byte_rate = SAMPLE_RATE * BYTES_PER_SAMPLE as u32;
    let mut out = Vec::with_capacity(44 + pcm16.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    // PCM, one channel.
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    // Block align, bits per sample.
    out.extend_from_slice(&(BYTES_PER_SAMPLE as u16).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm16);
    out
}

/// `seconds` of silence (tests).
#[cfg(test)]
pub fn silence(seconds: f64) -> Vec<u8> {
    vec![0; (seconds * f64::from(SAMPLE_RATE)) as usize * BYTES_PER_SAMPLE]
}

// MARK: - From the microphone

/// The loudness of the microphone's samples (`f32`, −1 to 1), 0 (−50 dB and below) to 1
/// (0 dB), for the meter beside the microphone.
pub fn level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let power = samples
        .iter()
        .map(|s| f64::from(*s) * f64::from(*s))
        .sum::<f64>()
        / samples.len() as f64;
    let decibels = 20.0 * power.sqrt().max(1e-6).log10();
    ((decibels + 50.0) / 50.0).clamp(0.0, 1.0) as f32
}

/// The microphone's samples as they come (`f32`, −1 to 1, `channels` interleaved, `rate`
/// frames per second), turned into the recording the engines take ([`wav`]): one channel,
/// [`SAMPLE_RATE`], 16-bit little-endian. Each output sample is the mean of the input it spans
/// (an area average, which also keeps what a 48 kHz microphone hears above 8 kHz from folding
/// back into the voice). For the interfaces that record without a converter of the system's
/// (Windows and Linux).
#[derive(Debug, Clone)]
pub struct Converter {
    channels: usize,
    /// Input frames per output sample.
    step: f64,
    /// Input time already in the current output sample, in frames (below `step`).
    filled: f64,
    /// The current output sample's sum, weighted by time.
    sum: f64,
    /// A frame cut between two buffers (its first channels).
    partial: Vec<f32>,
    pcm: Vec<u8>,
}

impl Converter {
    /// `None` without a rate or a channel (a microphone that tells neither cannot be read).
    pub fn new(rate: u32, channels: u16) -> Option<Self> {
        if rate == 0 || channels == 0 {
            return None;
        }
        Some(Self {
            channels: usize::from(channels),
            step: f64::from(rate) / f64::from(SAMPLE_RATE),
            filled: 0.0,
            sum: 0.0,
            partial: Vec::new(),
            pcm: Vec::new(),
        })
    }

    /// The next samples, interleaved. Past [`MAX_ACCEPTED_SECONDS`] of recording, the rest is
    /// left out (the interfaces stop at [`MAX_SECONDS`]).
    pub fn push(&mut self, samples: &[f32]) {
        let mut rest = samples;
        if !self.partial.is_empty() {
            let missing = self.channels - self.partial.len();
            let take = missing.min(rest.len());
            self.partial.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.partial.len() < self.channels {
                return;
            }
            let frame = std::mem::take(&mut self.partial);
            self.frame(mean(&frame));
        }
        let mut frames = rest.chunks_exact(self.channels);
        for frame in &mut frames {
            self.frame(mean(frame));
        }
        self.partial.extend_from_slice(frames.remainder());
    }

    /// One input frame, already one channel: spread over the output samples it spans.
    fn frame(&mut self, value: f64) {
        if self.is_full() {
            return;
        }
        let mut left = 1.0;
        while left > 0.0 {
            let room = self.step - self.filled;
            if left < room {
                self.sum += value * left;
                self.filled += left;
                return;
            }
            self.sum += value * room;
            left -= room;
            let sample = self.sum / self.step;
            self.emit(sample);
            self.sum = 0.0;
            self.filled = 0.0;
        }
    }

    fn emit(&mut self, value: f64) {
        let scaled = (value.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16;
        self.pcm.extend_from_slice(&scaled.to_le_bytes());
    }

    fn is_full(&self) -> bool {
        duration_millis(self.pcm.len()) > MAX_ACCEPTED_SECONDS * 1000
    }

    /// The length recorded so far, in milliseconds.
    pub fn millis(&self) -> u64 {
        duration_millis(self.pcm.len())
    }

    /// The recording: what [`super::Dictation::transcribe`] takes. A last output sample that
    /// is not whole is left out (a sixteen-thousandth of a second).
    pub fn finish(self) -> Vec<u8> {
        self.pcm
    }
}

/// The frame's channels mixed into one.
fn mean(frame: &[f32]) -> f64 {
    frame.iter().map(|s| f64::from(*s)).sum::<f64>() / frame.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wav_header_for_16_khz_mono() {
        let pcm = vec![1u8, 0, 2, 0];
        let wav = wav(&pcm);
        assert_eq!(wav.len(), 48);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 40);
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([wav[20], wav[21]]), 1, "PCM");
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1, "mono");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(u32::from_le_bytes(wav[28..32].try_into().unwrap()), 32_000);
        assert_eq!(u16::from_le_bytes([wav[34], wav[35]]), 16, "bits");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 4);
        assert_eq!(&wav[44..], &pcm[..]);
    }

    fn samples(pcm: &[u8]) -> Vec<i16> {
        pcm.chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect()
    }

    #[test]
    fn a_48_khz_stereo_microphone_becomes_16_khz_mono() {
        let mut converter = Converter::new(48_000, 2).unwrap();
        // One second: left at half volume, right silent; mixed, a quarter.
        let frame = [0.5f32, 0.0];
        let second: Vec<f32> = frame.iter().copied().cycle().take(96_000).collect();
        // In uneven buffers, one cut inside a frame.
        converter.push(&second[..1001]);
        converter.push(&second[1001..50_000]);
        converter.push(&second[50_000..]);
        assert_eq!(converter.millis(), 1000);
        let pcm = converter.finish();
        assert_eq!(pcm.len(), 32_000, "16 000 samples of 2 bytes");
        assert!(
            samples(&pcm).iter().all(|s| *s == 8192),
            "a quarter of full scale"
        );
        assert_eq!(check(&pcm), Ok(()));
    }

    #[test]
    fn an_uneven_rate_keeps_the_length_and_the_voice() {
        // 44.1 kHz mono: a 440 Hz tone for half a second.
        let rate = 44_100;
        let tone: Vec<f32> = (0..rate / 2)
            .map(|n| (2.0 * std::f32::consts::PI * 440.0 * n as f32 / rate as f32).sin() * 0.8)
            .collect();
        let mut converter = Converter::new(rate, 1).unwrap();
        for chunk in tone.chunks(512) {
            converter.push(chunk);
        }
        let out = samples(&converter.finish());
        assert!((7_999..=8_000).contains(&out.len()), "{}", out.len());
        // The tone is still there: about 0.8 × 0.707 of full scale in RMS.
        let rms = (out.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / out.len() as f64)
            .sqrt()
            / f64::from(i16::MAX);
        assert!((0.5..0.6).contains(&rms), "{rms}");
    }

    #[test]
    fn a_slower_microphone_is_stretched_and_loud_samples_are_clamped() {
        let mut converter = Converter::new(8_000, 1).unwrap();
        converter.push(&[2.0, -2.0]);
        let out = samples(&converter.finish());
        assert_eq!(out, [i16::MAX, i16::MAX, -i16::MAX, -i16::MAX]);
        assert!(Converter::new(0, 1).is_none());
        assert!(Converter::new(16_000, 0).is_none());
    }

    #[test]
    fn a_recording_stops_growing_past_the_limit() {
        let mut converter = Converter::new(16_000, 1).unwrap();
        let minute = vec![0.1f32; 16_000 * 60];
        for _ in 0..7 {
            converter.push(&minute);
        }
        assert!(converter.millis() <= (MAX_ACCEPTED_SECONDS + 1) * 1000);
    }

    #[test]
    fn the_level_follows_the_voice() {
        assert_eq!(level(&[]), 0.0);
        assert_eq!(level(&[0.0; 64]), 0.0);
        assert!((level(&[1.0, -1.0]) - 1.0).abs() < 1e-6);
        let quiet = level(&[0.01; 64]);
        assert!(quiet > 0.0 && quiet < 0.3, "{quiet}");
    }

    #[test]
    fn checks_the_length() {
        assert_eq!(duration_millis(32_000), 1000);
        assert_eq!(check(&silence(0.1)), Err(DictationError::TooShort));
        assert_eq!(check(&silence(2.0)), Ok(()));
        assert_eq!(check(&silence(361.0)), Err(DictationError::TooLong));
        assert_eq!(check(&[0; 32_001]), Err(DictationError::BadAudio));
    }
}
