//! Per-beat features of the decoded audio for the structure analysis.

use analysis::structure::BeatFeatures;

use crate::bands;

/// Frames per second the bands are measured in.
const FPS: f64 = 200.0;

/// One entry per beat of `beats` (time ms, beat number): band levels over
/// [beat, next beat), onset strength and level. The last beat lasts as long
/// as the median beat.
pub fn beat_features(samples: &[f32], rate: u32, beats: &[(u32, u16)]) -> Vec<BeatFeatures> {
    if beats.is_empty() || rate == 0 {
        return Vec::new();
    }
    let f = bands::frames(samples, rate, FPS);
    let n = f.low.len();
    // Positive rise of mid + high from frame to frame.
    let flux: Vec<f32> = (0..n).map(|i| if i == 0 { 0.0 } else { ((f.mid[i] + f.high[i]) - (f.mid[i - 1] + f.high[i - 1])).max(0.0) }).collect();
    let mut gaps: Vec<u32> = beats.windows(2).map(|w| w[1].0.saturating_sub(w[0].0)).collect();
    gaps.sort_unstable();
    let median = gaps.get(gaps.len() / 2).copied().unwrap_or(500);
    let frame = |ms: u32| ((ms as f64 / 1000.0) * FPS) as usize;
    beats
        .iter()
        .enumerate()
        .map(|(i, &(time_ms, beat_number))| {
            let end = beats.get(i + 1).map(|b| b.0).unwrap_or(time_ms + median);
            let (a, b) = (frame(time_ms).min(n), frame(end).min(n));
            let mean = |v: &[f32]| if b > a { v[a..b].iter().sum::<f32>() / (b - a) as f32 } else { 0.0 };
            BeatFeatures {
                time_ms,
                beat_number,
                low: mean(&f.low),
                mid: mean(&f.mid),
                high: mean(&f.high),
                flux: mean(&flux),
                rms: mean(&f.peak),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    /// 128 BPM: 8 bars of a 60 Hz "kick" on every beat, then 8 bars of
    /// 3 kHz-ish noise only. Returns samples and the grid.
    fn signal() -> (Vec<f32>, Vec<(u32, u16)>) {
        let beat = 60.0 / 128.0;
        let beats = 16 * 4;
        let mut s = vec![0f32; (beats as f64 * beat * RATE as f64) as usize];
        let mut seed = 1u32;
        for (i, x) in s.iter_mut().enumerate() {
            let t = i as f64 / RATE as f64;
            let k = (t / beat) as usize;
            let in_beat = t - k as f64 * beat;
            if k < 32 {
                if in_beat < 0.15 {
                    *x = (0.8 * (2.0 * std::f64::consts::PI * 60.0 * t).sin() * (1.0 - in_beat / 0.15)) as f32;
                }
            } else {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let n = ((seed >> 16) as f32 / 32_768.0) - 1.0;
                *x = 0.3 * n * (2.0 * std::f32::consts::PI * 3000.0 * t as f32).sin();
            }
        }
        let grid = (0..beats).map(|i| ((i as f64 * beat * 1000.0) as u32, (i % 4 + 1) as u16)).collect();
        (s, grid)
    }

    fn mean(f: &[BeatFeatures], from_bar: usize, to_bar: usize, get: fn(&BeatFeatures) -> f32) -> f32 {
        let v = &f[(from_bar - 1) * 4..to_bar * 4];
        v.iter().map(get).sum::<f32>() / v.len() as f32
    }

    #[test]
    fn kick_bars_have_low_energy() {
        let (s, g) = signal();
        let f = beat_features(&s, RATE, &g);
        assert!(mean(&f, 1, 8, |b| b.low) > 5.0 * mean(&f, 9, 16, |b| b.low));
    }

    #[test]
    fn noise_bars_have_high_energy() {
        let (s, g) = signal();
        let f = beat_features(&s, RATE, &g);
        assert!(mean(&f, 9, 16, |b| b.high) > 5.0 * mean(&f, 1, 8, |b| b.high));
    }

    #[test]
    fn one_entry_per_beat() {
        let (s, g) = signal();
        let f = beat_features(&s, RATE, &g);
        assert_eq!(f.len(), g.len());
        assert!(f.iter().zip(&g).all(|(a, b)| a.time_ms == b.0 && a.beat_number == b.1));
    }

    #[test]
    fn empty_grid_gives_nothing() {
        let (s, _) = signal();
        assert!(beat_features(&s, RATE, &[]).is_empty());
    }
}
