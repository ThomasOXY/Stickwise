//! The one-knob DJ filter: left of centre a low-pass sweeping 20 kHz → 80 Hz,
//! right of centre a high-pass sweeping 20 Hz → 8 kHz, off in the middle.

use super::biquad::{Biquad, Coeffs, Kind, cascade};

const Q: f32 = 0.9;
/// Below this distance from the centre the filter is off.
const DEAD_ZONE: f32 = 0.02;

pub struct DjFilter {
    rate: f32,
    stages: [Biquad; 2],
    kind: Option<Kind>,
}

impl DjFilter {
    pub fn new(rate: f32) -> DjFilter {
        let c = Coeffs::new(Kind::LowPass, rate, 20_000.0, Q);
        DjFilter { rate, stages: [Biquad::new(c), Biquad::new(c)], kind: None }
    }

    /// Cutoff for a knob position.
    fn setting(value: f32) -> Option<(Kind, f32)> {
        let v = value.clamp(-1.0, 1.0);
        if v.abs() < DEAD_ZONE {
            None
        } else if v < 0.0 {
            Some((Kind::LowPass, 20_000.0 * (80.0f32 / 20_000.0).powf(-v)))
        } else {
            Some((Kind::HighPass, 20.0 * (8_000.0f32 / 20.0).powf(v)))
        }
    }

    pub fn process(&mut self, frames: &mut [f32], value: f32) {
        let Some((kind, freq)) = Self::setting(value) else {
            if self.kind.take().is_some() {
                self.stages.iter_mut().for_each(Biquad::reset);
            }
            return;
        };
        if self.kind != Some(kind) {
            self.stages.iter_mut().for_each(Biquad::reset);
            self.kind = Some(kind);
        }
        let c = Coeffs::new(kind, self.rate, freq, Q);
        for s in &mut self.stages {
            s.c = c;
        }
        for f in frames.chunks_exact_mut(2) {
            for ch in 0..2 {
                f[ch] = cascade(&mut self.stages, ch, f[ch]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::test_util::*;

    fn through(freq: f32, value: f32) -> (Vec<f32>, f32) {
        through_for(freq, value, 1.0)
    }

    fn through_for(freq: f32, value: f32, secs: f32) -> (Vec<f32>, f32) {
        let input = sine(freq, secs);
        let mut out = input.clone();
        let mut f = DjFilter::new(RATE);
        for block in out.chunks_mut(128) {
            f.process(block, value);
        }
        let gain = db(rms(&out) / rms(&input));
        (out, gain)
    }

    #[test]
    fn sweeps_both_ways() {
        assert!(through(8_000.0, -1.0).1 < -40.0);
        assert!(through(100.0, 1.0).1 < -30.0);
        assert!(through(100.0, -0.3).1.abs() < 1.0);
        assert!(through(8_000.0, 0.3).1.abs() < 1.5);
    }

    #[test]
    fn centre_is_bypass() {
        let input = sine(1_000.0, 0.1);
        assert_eq!(through_for(1_000.0, 0.0, 0.1).0, input);
        assert_eq!(through_for(1_000.0, 0.01, 0.1).0, input);
    }
}
