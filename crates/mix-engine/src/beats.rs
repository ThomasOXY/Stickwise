//! Beat maps: where each beat of a track lies, so positions can be kept in
//! beats and turned into time (and back) through the track's own grid.

/// The beats of a track in milliseconds. Beat 0 is the first downbeat;
/// earlier beats are negative.
#[derive(Debug, Clone, PartialEq)]
pub struct BeatMap {
    beats_ms: Vec<f64>,
    first_downbeat: usize,
}

/// Tempo assumed for a track nobody analysed.
pub const FALLBACK_BPM: f64 = 120.0;

impl BeatMap {
    /// From analysed or edited beats: (time ms, beat in bar 1..=4), as the
    /// ANLZ beat grid and `analysis::grid::Grid::beats` give them.
    /// `None` for fewer than two beats.
    pub fn from_beats(beats: &[(u32, u16)]) -> Option<BeatMap> {
        if beats.len() < 2 {
            return None;
        }
        let mut beats_ms: Vec<f64> = beats.iter().map(|b| b.0 as f64).collect();
        beats_ms.dedup();
        if beats_ms.len() < 2 || beats_ms.windows(2).any(|w| w[1] <= w[0]) {
            return None;
        }
        let first_downbeat = beats.iter().position(|b| b.1 == 1).unwrap_or(0);
        Some(BeatMap { beats_ms, first_downbeat })
    }

    /// A steady grid: `bpm` (≤ 0 → [`FALLBACK_BPM`]) with a downbeat at
    /// `anchor_ms`, covering `duration_ms`.
    pub fn constant(bpm: f64, anchor_ms: f64, duration_ms: f64) -> BeatMap {
        let bpm = if bpm.is_finite() && bpm > 0.0 { bpm } else { FALLBACK_BPM };
        let period = 60_000.0 / bpm;
        let before = (anchor_ms / period).floor().max(0.0) as usize;
        let start = anchor_ms - before as f64 * period;
        let count = (((duration_ms.max(anchor_ms) - start) / period).ceil() as usize + 1).max(2);
        BeatMap {
            beats_ms: (0..count).map(|k| start + k as f64 * period).collect(),
            first_downbeat: before,
        }
    }

    fn period_before(&self) -> f64 {
        self.beats_ms[1] - self.beats_ms[0]
    }

    fn period_after(&self) -> f64 {
        let n = self.beats_ms.len();
        self.beats_ms[n - 1] - self.beats_ms[n - 2]
    }

    /// Time (ms) of a beat position; linear between beats, the first and
    /// last beat periods extended outside them. Never below 0.
    pub fn ms_at(&self, beat: f64) -> f64 {
        self.ms_extended(beat).max(0.0)
    }

    /// [`BeatMap::ms_at`] without clamping at 0 (before the file starts).
    fn ms_extended(&self, beat: f64) -> f64 {
        let i = beat + self.first_downbeat as f64;
        let n = self.beats_ms.len();
        let ms = if i <= 0.0 {
            self.beats_ms[0] + i * self.period_before()
        } else if i >= (n - 1) as f64 {
            self.beats_ms[n - 1] + (i - (n - 1) as f64) * self.period_after()
        } else {
            let k = i.floor() as usize;
            let f = i - k as f64;
            self.beats_ms[k] + f * (self.beats_ms[k + 1] - self.beats_ms[k])
        };
        ms
    }

    /// Beat position of a time (ms), the inverse of [`BeatMap::ms_at`].
    pub fn beat_at(&self, ms: f64) -> f64 {
        let n = self.beats_ms.len();
        let i = if ms <= self.beats_ms[0] {
            (ms - self.beats_ms[0]) / self.period_before()
        } else if ms >= self.beats_ms[n - 1] {
            (n - 1) as f64 + (ms - self.beats_ms[n - 1]) / self.period_after()
        } else {
            let k = self.beats_ms.partition_point(|&b| b <= ms) - 1;
            k as f64 + (ms - self.beats_ms[k]) / (self.beats_ms[k + 1] - self.beats_ms[k])
        };
        i - self.first_downbeat as f64
    }

    /// Average tempo over the `span` beats around a beat position: steadier
    /// than one beat when beat times are whole milliseconds.
    pub fn bpm_around(&self, beat: f64, span: f64) -> f64 {
        let a = self.ms_extended(beat - span / 2.0);
        let b = self.ms_extended(beat + span / 2.0);
        if b > a { 60_000.0 * span / (b - a) } else { FALLBACK_BPM }
    }

    /// Tempo at a beat position.
    pub fn bpm_at(&self, beat: f64) -> f64 {
        let a = self.ms_at(beat.floor());
        let b = self.ms_at(beat.floor() + 1.0);
        if b > a { 60_000.0 / (b - a) } else { FALLBACK_BPM }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_grid() {
        let m = BeatMap::constant(120.0, 500.0, 10_000.0);
        assert_eq!(m.ms_at(0.0), 500.0);
        assert_eq!(m.ms_at(4.0), 2500.0);
        assert_eq!(m.beat_at(2500.0), 4.0);
        assert_eq!(m.ms_at(-1.0), 0.0);
        assert_eq!(m.ms_at(-2.0), 0.0); // clamped
        assert!((m.bpm_at(3.5) - 120.0).abs() < 1e-9);
        // Past the end, the last period goes on.
        assert!((m.ms_at(40.0) - 20_500.0).abs() < 1e-9);
    }

    #[test]
    fn unknown_tempo_falls_back() {
        let m = BeatMap::constant(0.0, 0.0, 5_000.0);
        assert!((m.bpm_at(1.0) - FALLBACK_BPM).abs() < 1e-9);
    }

    #[test]
    fn tempo_change_round_trips() {
        // 20 beats every 500 ms, then 30 every 480 ms; downbeat on the 3rd.
        let mut beats = Vec::new();
        let mut t = 100u32;
        for k in 0..50u32 {
            beats.push((t, ((k + 2) % 4 + 1) as u16));
            t += if k < 20 { 500 } else { 480 };
        }
        let m = BeatMap::from_beats(&beats).unwrap();
        assert_eq!(m.first_downbeat, 2);
        assert_eq!(m.ms_at(0.0), 1100.0);
        let mut b = -2.0;
        while b < 40.0 {
            assert!((m.beat_at(m.ms_at(b)) - b).abs() < 1e-6, "beat {b}");
            b += 0.25;
        }
        assert!((m.bpm_at(1.0) - 120.0).abs() < 1e-9);
        assert!((m.bpm_at(30.0) - 125.0).abs() < 1e-9);
    }

    #[test]
    fn too_few_beats() {
        assert!(BeatMap::from_beats(&[(100, 1)]).is_none());
        assert!(BeatMap::from_beats(&[(100, 1), (100, 2)]).is_none());
    }
}
