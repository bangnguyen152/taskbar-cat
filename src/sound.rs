use crate::config::SoundType;
use std::f32::consts::PI;

const SAMPLE_RATE: u32 = 22_050;

fn add_tone(buf: &mut [f32], freq_start: f32, freq_end: f32, start_s: f32, dur_s: f32, amp: f32, triangle: bool) {
    let start_i = (start_s * SAMPLE_RATE as f32) as usize;
    let count = (dur_s * SAMPLE_RATE as f32) as usize;
    let mut phase = 0.0f32;
    for i in 0..count {
        let idx = start_i + i;
        if idx >= buf.len() {
            break;
        }
        let u = i as f32 / count.max(1) as f32;
        let freq = freq_start * (freq_end / freq_start).powf(u);
        phase += 2.0 * PI * freq / SAMPLE_RATE as f32;
        let env = if u < 0.06 {
            u / 0.06
        } else {
            ((1.0 - u) / 0.94).powf(1.8)
        };
        let wave = if triangle {
            (2.0 / PI) * phase.sin().asin()
        } else {
            phase.sin()
        };
        buf[idx] += wave * amp * env;
    }
}

pub fn synthesize_wav(kind: SoundType) -> Vec<u8> {
    let dur_s = match kind {
        SoundType::Chime => 0.62,
        SoundType::Meow => 0.42,
        SoundType::Bell => 0.56,
    };
    let num_samples = (dur_s * SAMPLE_RATE as f32) as usize;
    let mut mix = vec![0.0f32; num_samples];

    match kind {
        SoundType::Chime => {
            add_tone(&mut mix, 587.33, 587.33, 0.00, 0.26, 0.42, false);
            add_tone(&mut mix, 783.99, 783.99, 0.11, 0.28, 0.38, false);
            add_tone(&mut mix, 1046.50, 1046.50, 0.22, 0.36, 0.32, true);
        }
        SoundType::Meow => {
            add_tone(&mut mix, 520.0, 780.0, 0.00, 0.15, 0.46, true);
            add_tone(&mut mix, 780.0, 430.0, 0.13, 0.25, 0.42, true);
        }
        SoundType::Bell => {
            for offset in [0.0, 0.24] {
                add_tone(&mut mix, 880.0, 880.0, offset, 0.22, 0.38, false);
                add_tone(&mut mix, 1320.0, 1320.0, offset, 0.18, 0.22, true);
            }
        }
    }

    let data_bytes = (num_samples * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in mix {
        let clamped = s.clamp(-0.98, 0.98);
        let sample = (clamped * i16::MAX as f32) as i16;
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

#[cfg(windows)]
pub fn play_alert(kind: SoundType) {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

    let wav = synthesize_wav(kind);
    // Keep buffer alive for async WinMM playback on a tiny detached thread.
    std::thread::spawn(move || unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
        std::thread::sleep(std::time::Duration::from_millis(750));
    });
}

#[cfg(not(windows))]
pub fn play_alert(_kind: SoundType) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_non_silent_wav_for_all_sounds() {
        for kind in [SoundType::Chime, SoundType::Meow, SoundType::Bell] {
            let wav = synthesize_wav(kind);
            assert!(wav.len() > 44);
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[12..16], b"fmt ");
            assert_eq!(&wav[36..40], b"data");
            let max_amp = wav[44..]
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
                .max()
                .unwrap_or(0);
            assert!(max_amp > 5000, "{kind:?} too quiet: {max_amp}");
        }
    }
}
