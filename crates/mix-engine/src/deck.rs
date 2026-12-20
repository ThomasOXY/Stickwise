//! A deck: a track streamed from its file, time-stretched to the tempo it
//! has to play at with its key kept (Signalsmith Stretch), at the output
//! sample rate. A file at another rate is played at the right speed and
//! transposed back to its pitch by the same stretcher.

use std::path::Path;

use signalsmith_stretch::Stretch;

use crate::EngineError;
use crate::decode::Source;

pub struct Deck {
    source: Source,
    stretch: Stretch,
    out_rate: u32,
    /// Input frames per output frame at tempo ratio 1.
    rate_ratio: f64,
    /// Fraction of an input frame carried between blocks.
    carry: f64,
    input: Vec<f32>,
}

impl Deck {
    pub fn new(path: &Path, out_rate: u32) -> Result<Deck, EngineError> {
        let source = Source::open(path)?;
        let mut stretch = Stretch::preset_default(2, out_rate);
        let rate_ratio = source.sample_rate() as f64 / out_rate as f64;
        if (rate_ratio - 1.0).abs() > 1e-9 {
            stretch.set_transpose_factor(rate_ratio as f32, None);
        }
        Ok(Deck { source, stretch, out_rate, rate_ratio, carry: 0.0, input: Vec::new() })
    }

    /// Frames of the file at its own rate.
    fn file_frame(&self, track_secs: f64) -> u64 {
        (track_secs.max(0.0) * self.source.sample_rate() as f64).round() as u64
    }

    fn read_input(&mut self, frames: usize) {
        self.input.resize(frames * 2, 0.0);
        let mut done = 0;
        while done < frames {
            let n = self.source.read(&mut self.input[done * 2..]);
            if n == 0 {
                break;
            }
            done += n;
        }
        self.input[done * 2..].fill(0.0);
    }

    /// Get ready so the next rendered frame is the track at `track_secs`,
    /// playing at `tempo_ratio` (> 1 faster).
    pub fn seek(&mut self, track_secs: f64, tempo_ratio: f64) -> Result<(), EngineError> {
        self.stretch.reset();
        self.carry = 0.0;
        self.source.seek(self.file_frame(track_secs))?;
        let in_latency = self.stretch.input_latency();
        self.read_input(in_latency);
        let pre = std::mem::take(&mut self.input);
        self.stretch.seek(&pre, tempo_ratio * self.rate_ratio);
        self.input = pre;
        // The stretcher's output runs `output_latency` behind: play that much and drop it.
        let mut drop = vec![0.0; self.stretch.output_latency() * 2];
        self.render(&mut drop, tempo_ratio);
        Ok(())
    }

    /// Fill `out` (interleaved stereo) with the next frames at `tempo_ratio`.
    /// Silence after the end of the track.
    pub fn render(&mut self, out: &mut [f32], tempo_ratio: f64) {
        let frames = out.len() / 2;
        let want = frames as f64 * tempo_ratio * self.rate_ratio + self.carry;
        let n = want.floor() as usize;
        self.carry = want - n as f64;
        self.read_input(n);
        let input = std::mem::take(&mut self.input);
        self.stretch.process(&input, &mut *out);
        self.input = input;
    }

    pub fn out_rate(&self) -> u32 {
        self.out_rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::tests::write_wav;

    /// A click (short burst) every 0.5 s, the first at 1.0 s, for 10 s.
    fn clicks(path: &Path) {
        write_wav(path, 2, 441_000, |i, _| {
            let t = i as f32 / 44_100.0;
            let since = (t - 1.0).rem_euclid(0.5);
            if t >= 1.0 && since < 0.002 { 0.9 } else { 0.0 }
        });
    }

    /// Times (s) where the level jumps up: envelope in 64-frame windows,
    /// a window over a third of the loudest one, at least 0.3 s apart.
    fn onsets(frames: &[f32], rate: f32) -> Vec<f32> {
        const W: usize = 64;
        let env: Vec<f32> = frames
            .chunks(W * 2)
            .map(|c| c.iter().step_by(2).fold(0.0f32, |m, v| m.max(v.abs())))
            .collect();
        let max = env.iter().cloned().fold(0.0, f32::max);
        let mut out: Vec<f32> = Vec::new();
        for (i, &e) in env.iter().enumerate() {
            let t = (i * W) as f32 / rate;
            if e > max / 3.0 && out.last().is_none_or(|&l| t - l > 0.3) {
                out.push(t);
            }
        }
        out
    }

    fn render(deck: &mut Deck, secs: f32, ratio: f64) -> Vec<f32> {
        let mut out = vec![0.0; (secs * deck.out_rate() as f32) as usize * 2];
        for block in out.chunks_mut(512) {
            deck.render(block, ratio);
        }
        out
    }

    #[test]
    fn stretches_to_the_tempo() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("clicks.wav");
        clicks(&p);
        let mut deck = Deck::new(&p, 44_100).unwrap();
        let ratio = 124.0 / 120.0;
        deck.seek(1.0, ratio).unwrap();
        let o = onsets(&render(&mut deck, 5.0, ratio), 44_100.0);
        assert!(o.len() >= 8, "{o:?}");
        let gaps: Vec<f32> = o.windows(2).map(|w| w[1] - w[0]).collect();
        let want = 0.5 / ratio as f32;
        assert!(gaps.iter().all(|g| (g - want).abs() < 0.003), "{gaps:?} vs {want}");
    }

    #[test]
    fn seek_lands_on_time() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("clicks.wav");
        clicks(&p);
        for rate in [44_100, 48_000] {
            let mut deck = Deck::new(&p, rate).unwrap();
            deck.seek(0.75, 1.0).unwrap();
            let o = onsets(&render(&mut deck, 1.2, 1.0), rate as f32);
            // Clicks at 1.0 and 1.5 s of the track → 0.25 and 0.75 s after the seek.
            assert!((o[0] - 0.25).abs() < 0.004, "{rate}: {o:?}");
            assert!((o[1] - 0.75).abs() < 0.004, "{rate}: {o:?}");
        }
    }

    #[test]
    fn keeps_the_pitch() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("sine.wav");
        write_wav(&p, 2, 441_000, |i, _| (i as f32 * 1000.0 * std::f32::consts::TAU / 44_100.0).sin() * 0.5);
        let mut deck = Deck::new(&p, 44_100).unwrap();
        deck.seek(1.0, 1.05).unwrap();
        let out = render(&mut deck, 2.0, 1.05);
        // Zero crossings of the left channel over the second second.
        let l: Vec<f32> = out.iter().step_by(2).skip(44_100).take(44_100).copied().collect();
        let crossings = l.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!((crossings as i32 - 1000).abs() <= 5, "{crossings}");
    }
}
