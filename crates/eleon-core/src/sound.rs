//! Chime and alert tones, generated as in-memory WAV files.
//! No sound files are shipped; playing the bytes is done by the platform layer.

const RATE: u32 = 44_100;

fn wav(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// One soft note with a quick fade in and a longer fade out.
fn push_note(samples: &mut Vec<i16>, freq: f32, length: f32, volume: f32) {
    let total = (RATE as f32 * length) as usize;
    for n in 0..total {
        let fade_in = (n as f32 / 400.0).min(1.0);
        let fade_out = (1.0 - n as f32 / total as f32).max(0.0).sqrt();
        let tone = (2.0 * std::f32::consts::PI * freq * n as f32 / RATE as f32).sin();
        let value = (32_767.0 * volume * fade_in * fade_out * tone) as i16;
        samples.push(value);
    }
}

/// The "found it" chime: a three-note rising chime played four times.
pub fn chime_wav(volume: f32) -> Vec<u8> {
    let volume = volume.clamp(0.0, 1.0);
    let mut samples = Vec::new();
    for _ in 0..4 {
        for (freq, length) in [(784.0, 0.18), (988.0, 0.18), (1175.0, 0.55)] {
            push_note(&mut samples, freq, length, volume);
        }
    }
    wav(&samples)
}

/// A plain beep used for warnings.
pub fn tone_wav(freq: f32, seconds: f32, volume: f32) -> Vec<u8> {
    let volume = volume.clamp(0.0, 1.0);
    let mut samples = Vec::new();
    push_note(&mut samples, freq, seconds, volume);
    wav(&samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chime_is_a_valid_wav() {
        let bytes = chime_wav(0.7);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        let data_len = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
        assert_eq!(bytes.len(), 44 + data_len);
        // 4 repeats of (0.18 + 0.18 + 0.55) seconds, 16-bit mono.
        let expected = RATE as f32 * (0.18 + 0.18 + 0.55) * 4.0;
        assert!((data_len as f32 / 2.0 - expected).abs() < 64.0);
    }

    #[test]
    fn chime_has_signal() {
        let bytes = chime_wav(0.7);
        let peak = bytes[44..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .map(|s| s.unsigned_abs())
            .max()
            .unwrap();
        assert!(peak > 10_000, "peak was {peak}");
    }
}
