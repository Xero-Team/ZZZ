//! Canonical PCM WAV encoding.
//!
//! Agents that accept audio take a container, not bare frames. A WAV header is
//! forty-four bytes of little-endian integers, so this stays a small function
//! rather than a dependency.

use std::time::Duration;

/// Bytes of the canonical header this writer emits.
pub const HEADER_LEN: usize = 44;

const FORMAT_PCM: u16 = 1;
const BITS_PER_SAMPLE: u16 = 16;

/// Wraps mono 16-bit PCM in a WAV container.
pub fn encode_pcm16_mono(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_len = size_of_val(samples) as u32;
    let mut wav = Vec::with_capacity(HEADER_LEN + data_len as usize);

    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVE");

    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&FORMAT_PCM.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    // Mono 16-bit: two bytes per frame, and the same rate in bytes per second.
    let byte_rate = sample_rate * u32::from(BITS_PER_SAMPLE / 8);
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&(BITS_PER_SAMPLE / 8).to_le_bytes());
    wav.extend_from_slice(&BITS_PER_SAMPLE.to_le_bytes());

    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }

    wav
}

/// How long a mono 16-bit PCM WAV file plays, when `bytes` is one.
///
/// Reading the length back matters for audio a thread was saved with: the
/// editor shows that duration, and the agent's own copy is not available as
/// frames any more.
pub fn pcm16_mono_duration(bytes: &[u8]) -> Option<Duration> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }

    let mut sample_rate = None;
    let mut offset: usize = 12;
    // A chunk length read off the file is untrusted: both the skip and the
    // bounds check saturate rather than wrap, so a lying header ends the walk
    // instead of overflowing into a second pass over the same bytes.
    while bytes.len() >= offset.saturating_add(8) {
        let id = &bytes[offset..offset + 4];
        let declared_len = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().ok()?);
        let body = offset + 8;
        let end = body
            .checked_add(declared_len as usize)
            .map_or(bytes.len(), |end| end.min(bytes.len()));

        match id {
            b"fmt " if end - body >= 16 => {
                let bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
                if bits != BITS_PER_SAMPLE {
                    return None;
                }
                let rate = u32::from_le_bytes(bytes[body + 4..body + 8].try_into().ok()?);
                sample_rate = Some(rate);
            }
            b"data" => {
                let rate = sample_rate.filter(|rate| *rate > 0)?;
                let frames = (end - body) / size_of::<i16>();
                return Some(Duration::from_secs_f64(frames as f64 / rate as f64));
            }
            _ => {}
        }

        // Chunks are word aligned, so an odd length carries one pad byte.
        offset = body
            .saturating_add(declared_len as usize)
            .saturating_add(declared_len as usize & 1);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16_at(bytes: &[u8], offset: usize) -> u16 {
        u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
    }

    fn u32_at(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ])
    }

    #[test]
    fn header_describes_mono_pcm16_at_the_given_rate() {
        let wav = encode_pcm16_mono(&[0; 16], 16_000);

        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32_at(&wav, 4), (HEADER_LEN + 32 - 8) as u32);
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u32_at(&wav, 16), 16);
        assert_eq!(u16_at(&wav, 20), FORMAT_PCM);
        assert_eq!(u16_at(&wav, 22), 1, "mono");
        assert_eq!(u32_at(&wav, 24), 16_000);
        assert_eq!(u32_at(&wav, 28), 32_000, "bytes per second");
        assert_eq!(u16_at(&wav, 32), 2, "block align");
        assert_eq!(u16_at(&wav, 34), BITS_PER_SAMPLE);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32_at(&wav, 40), 32);
        assert_eq!(wav.len(), HEADER_LEN + 32);
    }

    #[test]
    fn samples_are_written_little_endian_after_the_header() {
        let wav = encode_pcm16_mono(&[1, -1, i16::MAX, i16::MIN], 48_000);

        assert_eq!(
            wav[HEADER_LEN..],
            [1, 0, 0xff, 0xff, 0xff, 0x7f, 0x00, 0x80]
        );
    }

    #[test]
    fn an_empty_recording_is_a_valid_header_only_file() {
        let wav = encode_pcm16_mono(&[], 16_000);

        assert_eq!(wav.len(), HEADER_LEN);
        assert_eq!(u32_at(&wav, 4), (HEADER_LEN - 8) as u32);
        assert_eq!(u32_at(&wav, 40), 0);
    }

    #[test]
    fn the_duration_of_a_written_file_reads_back() {
        let one_second = encode_pcm16_mono(&vec![0; 16_000], 16_000);

        assert_eq!(
            pcm16_mono_duration(&one_second),
            Some(Duration::from_secs(1))
        );
        assert_eq!(
            pcm16_mono_duration(&encode_pcm16_mono(&vec![0; 24_000], 48_000)),
            Some(Duration::from_millis(500))
        );
        assert_eq!(
            pcm16_mono_duration(&encode_pcm16_mono(&[], 16_000)),
            Some(Duration::ZERO)
        );
    }

    #[test]
    fn bytes_that_are_not_a_wav_file_have_no_duration() {
        let mut not_riff = encode_pcm16_mono(&[0; 32], 16_000);
        not_riff[0] = b'X';
        assert_eq!(pcm16_mono_duration(&not_riff), None);

        let mut not_wave = encode_pcm16_mono(&[0; 32], 16_000);
        not_wave[8] = b'X';
        assert_eq!(pcm16_mono_duration(&not_wave), None);

        assert_eq!(pcm16_mono_duration(b"RIFF"), None);
        assert_eq!(pcm16_mono_duration(b""), None);
    }

    #[test]
    fn a_header_without_a_data_chunk_has_no_duration() {
        let wav = encode_pcm16_mono(&[0; 32], 16_000);
        assert_eq!(pcm16_mono_duration(&wav[..HEADER_LEN - 8]), None);
    }

    #[test]
    fn a_chunk_that_lies_about_its_length_ends_the_walk() {
        let mut wav = encode_pcm16_mono(&[0; 32], 16_000);
        // The `fmt ` chunk claims to run past the end of the file, so the walk
        // must stop rather than seek back into bytes it already read.
        wav[16..20].copy_from_slice(&u32::MAX.to_le_bytes());

        assert_eq!(pcm16_mono_duration(&wav), None);
    }
}
