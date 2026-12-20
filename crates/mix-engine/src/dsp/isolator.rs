//! A 3-band isolator like a DJ mixer's EQ: Linkwitz-Riley crossovers at
//! 250 Hz and 2.5 kHz; each band from kill to +6 dB.
//!
//! The low band goes through the 2.5 kHz crossover's all-pass so the three
//! bands add up flat: at 0 dB the output is the input, phase-shifted only.

use super::biquad::{BUTTERWORTH_Q, Biquad, Coeffs, Kind, cascade};
use super::db_to_gain;

pub const LOW_MID_HZ: f32 = 250.0;
pub const MID_HIGH_HZ: f32 = 2_500.0;

pub struct Isolator {
    lp1: [Biquad; 2],
    hp1: [Biquad; 2],
    lp2: [Biquad; 2],
    hp2: [Biquad; 2],
    ap2: Biquad,
    gains: [f32; 3],
}

impl Isolator {
    pub fn new(rate: f32) -> Isolator {
        let b = |k, f| Biquad::new(Coeffs::new(k, rate, f, BUTTERWORTH_Q));
        Isolator {
            lp1: [b(Kind::LowPass, LOW_MID_HZ), b(Kind::LowPass, LOW_MID_HZ)],
            hp1: [b(Kind::HighPass, LOW_MID_HZ), b(Kind::HighPass, LOW_MID_HZ)],
            lp2: [b(Kind::LowPass, MID_HIGH_HZ), b(Kind::LowPass, MID_HIGH_HZ)],
            hp2: [b(Kind::HighPass, MID_HIGH_HZ), b(Kind::HighPass, MID_HIGH_HZ)],
            ap2: b(Kind::AllPass, MID_HIGH_HZ),
            gains: [1.0; 3],
        }
    }

    /// Process a block; gains glide from the last block's to these.
    pub fn process(&mut self, frames: &mut [f32], low_db: f32, mid_db: f32, high_db: f32) {
        let to = [db_to_gain(low_db), db_to_gain(mid_db), db_to_gain(high_db)];
        let from = self.gains;
        let n = (frames.len() / 2).max(1) as f32;
        for (i, f) in frames.chunks_exact_mut(2).enumerate() {
            let t = (i + 1) as f32 / n;
            let g = [0, 1, 2].map(|k| from[k] + (to[k] - from[k]) * t);
            for ch in 0..2 {
                let x = f[ch];
                let low = cascade(&mut self.lp1, ch, x);
                let low = self.ap2.tick(ch, low);
                let rest = cascade(&mut self.hp1, ch, x);
                let mid = cascade(&mut self.lp2, ch, rest);
                let high = cascade(&mut self.hp2, ch, rest);
                f[ch] = g[0] * low + g[1] * mid + g[2] * high;
            }
        }
        self.gains = to;
    }

    pub fn reset(&mut self) {
        for b in self.lp1.iter_mut().chain(&mut self.hp1).chain(&mut self.lp2).chain(&mut self.hp2) {
            b.reset();
        }
        self.ap2.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::KILL_DB;
    use crate::dsp::test_util::*;

    fn through(freq: f32, low: f32, mid: f32, high: f32) -> f32 {
        let input = sine(freq, 1.0);
        let mut out = input.clone();
        let mut iso = Isolator::new(RATE);
        iso.gains = [low, mid, high].map(db_to_gain);
        for block in out.chunks_mut(128) {
            iso.process(block, low, mid, high);
        }
        db(rms(&out) / rms(&input))
    }

    #[test]
    fn flat_at_zero_db() {
        for f in [40.0, 100.0, 250.0, 1_000.0, 2_500.0, 8_000.0, 15_000.0] {
            assert!(through(f, 0.0, 0.0, 0.0).abs() < 0.1, "{f} Hz");
        }
    }

    #[test]
    fn kills_each_band() {
        // A 4th-order crossover: deep below it, -30 dB an octave and a bit under.
        assert!(through(60.0, KILL_DB, 0.0, 0.0) < -40.0);
        assert!(through(100.0, KILL_DB, 0.0, 0.0) < -28.0);
        assert!(through(1_000.0, KILL_DB, 0.0, 0.0).abs() < 1.0);
        assert!(through(8_000.0, KILL_DB, 0.0, 0.0).abs() < 1.0);
        assert!(through(800.0, 0.0, KILL_DB, 0.0) < -18.0);
        assert!(through(100.0, 0.0, KILL_DB, 0.0).abs() < 1.0);
        assert!(through(10_000.0, 0.0, 0.0, KILL_DB) < -40.0);
        assert!(through(100.0, 0.0, 0.0, KILL_DB).abs() < 1.0);
    }

    #[test]
    fn boosts() {
        assert!((through(60.0, 6.0, 0.0, 0.0) - 6.0).abs() < 0.5);
    }
}
