//! Echo in time with the track: repeats every 3/4 beat, each a bit quieter.
//! Fed after the fader, so the tail rings on when the track is gone (an
//! echo out).

/// Delay as a fraction of a beat.
pub const DELAY_BEATS: f32 = 0.75;
pub const FEEDBACK: f32 = 0.55;
const MAX_SECS: f32 = 4.0;

pub struct Echo {
    rate: f32,
    buf: Vec<[f32; 2]>,
    write: usize,
    /// Frames since something audible went into the delay line; past its
    /// length the echo is silent and skips work.
    quiet: usize,
}

impl Echo {
    pub fn new(rate: f32) -> Echo {
        Echo { rate, buf: vec![[0.0; 2]; (rate * MAX_SECS) as usize], write: 0, quiet: usize::MAX }
    }

    /// Whether anything is still ringing.
    pub fn ringing(&self) -> bool {
        self.quiet < self.buf.len()
    }

    pub fn process(&mut self, frames: &mut [f32], send: f32, beat_secs: f32) {
        if send <= 0.0 && !self.ringing() {
            return;
        }
        let beat = if beat_secs > 0.0 { beat_secs } else { 0.5 };
        let delay = ((beat * DELAY_BEATS * self.rate) as usize).clamp(1, self.buf.len() - 1);
        let len = self.buf.len();
        for f in frames.chunks_exact_mut(2) {
            let read = (self.write + len - delay) % len;
            let wet = self.buf[read];
            for ch in 0..2 {
                self.buf[self.write][ch] = f[ch] * send + wet[ch] * FEEDBACK;
                f[ch] += wet[ch];
            }
            let w = self.buf[self.write];
            self.quiet = if w[0].abs() > 1e-6 || w[1].abs() > 1e-6 { 0 } else { self.quiet.saturating_add(1) };
            self.write = (self.write + 1) % len;
        }
    }

    pub fn reset(&mut self) {
        self.buf.iter_mut().for_each(|s| *s = [0.0; 2]);
        self.quiet = usize::MAX;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_in_time_and_decays() {
        let rate = 44_100.0;
        let mut frames = vec![0.0f32; 44_100 * 2 * 2];
        frames[0] = 1.0;
        frames[1] = 1.0;
        let mut e = Echo::new(rate);
        // Send only on the first block (the impulse), then let it ring.
        let (first, rest) = frames.split_at_mut(256);
        e.process(first, 1.0, 0.5);
        for block in rest.chunks_mut(256) {
            e.process(block, 0.0, 0.5);
        }
        // 3/4 of a 0.5 s beat.
        let d = (0.375 * rate) as usize;
        let at = |k: usize| frames[k * d * 2];
        assert!((at(1) - 1.0).abs() < 1e-6);
        assert!((at(2) - FEEDBACK).abs() < 1e-6);
        assert!((at(3) - FEEDBACK * FEEDBACK).abs() < 1e-6);
        assert_eq!(frames[(0.2 * rate) as usize * 2], 0.0);
    }
}
