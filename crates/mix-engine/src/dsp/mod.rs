//! Signal processing for a deck and the master: biquads, the isolator, the
//! DJ filter, echo and the limiter. All work on interleaved stereo frames.

pub mod biquad;
pub mod echo;
pub mod filter;
pub mod isolator;
pub mod limiter;

/// dB → linear gain; at or below the kill level, silence.
pub fn db_to_gain(db: f32) -> f32 {
    if db <= crate::doc::KILL_DB { 0.0 } else { 10f32.powf(db / 20.0) }
}

#[cfg(test)]
pub(crate) mod test_util {
    pub const RATE: f32 = 44_100.0;

    /// One second of a stereo sine at `freq`, amplitude 0.5.
    pub fn sine(freq: f32, secs: f32) -> Vec<f32> {
        let n = (RATE * secs) as usize;
        (0..n)
            .flat_map(|i| {
                let v = (i as f32 * freq * std::f32::consts::TAU / RATE).sin() * 0.5;
                [v, v]
            })
            .collect()
    }

    /// RMS of the left channel over the second half (past any settling).
    pub fn rms(frames: &[f32]) -> f32 {
        let l: Vec<f32> = frames.iter().step_by(2).copied().collect();
        let half = &l[l.len() / 2..];
        (half.iter().map(|v| v * v).sum::<f32>() / half.len() as f32).sqrt()
    }

    pub fn db(ratio: f32) -> f32 {
        20.0 * ratio.max(1e-12).log10()
    }
}
