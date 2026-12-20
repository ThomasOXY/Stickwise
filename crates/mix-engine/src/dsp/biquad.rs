//! RBJ cookbook biquads (transposed direct form II), one state per channel.

use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    LowPass,
    HighPass,
    AllPass,
}

/// Q of a Butterworth section; two in a row make a Linkwitz-Riley crossover.
pub const BUTTERWORTH_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

impl Coeffs {
    pub fn new(kind: Kind, rate: f32, freq: f32, q: f32) -> Coeffs {
        let w = 2.0 * PI * (freq / rate).clamp(1e-5, 0.49);
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        let a0 = 1.0 + alpha;
        let (b0, b1, b2) = match kind {
            Kind::LowPass => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0),
            Kind::HighPass => ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0),
            Kind::AllPass => (1.0 - alpha, -2.0 * c, 1.0 + alpha),
        };
        Coeffs { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: -2.0 * c / a0, a2: (1.0 - alpha) / a0 }
    }
}

/// A biquad over stereo frames.
#[derive(Debug, Clone)]
pub struct Biquad {
    pub c: Coeffs,
    z: [[f32; 2]; 2],
}

impl Biquad {
    pub fn new(c: Coeffs) -> Biquad {
        Biquad { c, z: [[0.0; 2]; 2] }
    }

    #[inline]
    pub fn tick(&mut self, ch: usize, x: f32) -> f32 {
        let c = self.c;
        let z = &mut self.z[ch];
        let y = c.b0 * x + z[0];
        z[0] = c.b1 * x - c.a1 * y + z[1];
        z[1] = c.b2 * x - c.a2 * y;
        y
    }

    pub fn reset(&mut self) {
        self.z = [[0.0; 2]; 2];
    }
}

/// Two sections in a row (a 4th-order filter).
#[inline]
pub fn cascade(pair: &mut [Biquad; 2], ch: usize, x: f32) -> f32 {
    let y = pair[0].tick(ch, x);
    pair[1].tick(ch, y)
}
