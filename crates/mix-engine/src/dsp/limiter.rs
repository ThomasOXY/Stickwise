//! Master limiter: nothing leaves above −1 dBFS when two tracks overlap.
//! Looks 5 ms ahead, so the gain is down before a peak arrives, and lets go
//! over 100 ms.

use std::collections::VecDeque;

/// −1 dBFS.
pub const CEILING: f32 = 0.891_250_9;
const LOOKAHEAD_SECS: f32 = 0.005;
const RELEASE_SECS: f32 = 0.1;

pub struct Limiter {
    delay: VecDeque<[f32; 2]>,
    lookahead: usize,
    /// (frame index, gain needed) — increasing gains, the window's minimum first.
    needed: VecDeque<(u64, f32)>,
    index: u64,
    gain: f32,
    release: f32,
}

impl Limiter {
    pub fn new(rate: f32) -> Limiter {
        let lookahead = (rate * LOOKAHEAD_SECS) as usize;
        Limiter {
            delay: VecDeque::from(vec![[0.0; 2]; lookahead]),
            lookahead,
            needed: VecDeque::new(),
            index: 0,
            gain: 1.0,
            release: 1.0 - (-1.0 / (rate * RELEASE_SECS)).exp(),
        }
    }

    pub fn process(&mut self, frames: &mut [f32]) {
        for f in frames.chunks_exact_mut(2) {
            let x = [f[0], f[1]];
            let peak = x[0].abs().max(x[1].abs());
            let need = if peak > CEILING { CEILING / peak } else { 1.0 };
            while self.needed.back().is_some_and(|&(_, g)| g >= need) {
                self.needed.pop_back();
            }
            self.needed.push_back((self.index, need));
            let oldest = self.index.saturating_sub(self.lookahead as u64);
            while self.needed.front().is_some_and(|&(i, _)| i < oldest) {
                self.needed.pop_front();
            }
            let target = self.needed.front().map_or(1.0, |&(_, g)| g);
            self.gain = if target < self.gain { target } else { self.gain + (target - self.gain) * self.release };
            self.delay.push_back(x);
            let y = self.delay.pop_front().unwrap_or([0.0; 2]);
            let g = self.gain;
            f[0] = (y[0] * g).clamp(-CEILING, CEILING);
            f[1] = (y[1] * g).clamp(-CEILING, CEILING);
            self.index += 1;
        }
    }

    pub fn reset(&mut self) {
        self.delay.iter_mut().for_each(|s| *s = [0.0; 2]);
        self.needed.clear();
        self.gain = 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::test_util::*;

    #[test]
    fn keeps_peaks_under_the_ceiling() {
        // Two full-scale sines summed: peaks near 2.
        let a = sine(100.0, 1.0);
        let b = sine(150.0, 1.0);
        let mut mix: Vec<f32> = a.iter().zip(&b).map(|(x, y)| (x + y) * 2.0).collect();
        let mut l = Limiter::new(RATE);
        for block in mix.chunks_mut(256) {
            l.process(block);
        }
        assert!(mix.iter().all(|v| v.is_finite() && v.abs() <= CEILING + 1e-6));
        assert!(rms(&mix) > 0.3, "not just silence");
    }

    #[test]
    fn quiet_audio_passes_delayed() {
        let input = sine(440.0, 0.1);
        let mut out = input.clone();
        let mut l = Limiter::new(RATE);
        l.process(&mut out);
        let d = l.lookahead * 2;
        assert!(out[d..].iter().zip(&input).all(|(o, i)| (o - i).abs() < 1e-6));
    }
}
