//! Where every track sits in the set and how fast it plays.
//!
//! The set tempo starts at the first track's. Under `Hold` the incoming
//! track plays at the set tempo for the rest of its run; under `Native` it
//! plays at its own, which becomes the set tempo (spec 6.2). A track's
//! segment runs from the start of the transition into it to the end of the
//! transition out of it.

use crate::beats::{BeatMap, FALLBACK_BPM};
use crate::doc::{MixDoc, MixTrack, TempoMode};

/// Beats the tempo at a transition is averaged over.
const GRID_SPAN: f64 = 16.0;

/// One track's stretch of the set (seconds).
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub track: usize,
    pub set_start: f64,
    pub set_end: f64,
    /// Track position at `set_start`.
    pub track_start: f64,
    /// Playback speed (> 1 faster), constant over the segment.
    pub ratio: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Timeline {
    pub segments: Vec<Segment>,
    /// Set times (start, end) of each transition.
    pub transitions: Vec<(f64, f64)>,
    pub total: f64,
    /// The set tempo while each track plays.
    pub set_bpm: Vec<f64>,
}

/// A track's beats, or a steady guess when it has no grid.
pub fn beat_map(t: &MixTrack) -> BeatMap {
    BeatMap::from_beats(&t.beats).unwrap_or_else(|| BeatMap::constant(t.bpm, 0.0, t.duration * 1000.0))
}

fn has_tempo(t: &MixTrack) -> bool {
    t.bpm > 0.0 && t.beats.len() >= 2
}

impl Segment {
    /// Set time when the track is at `track_secs`.
    pub fn set_time(&self, track_secs: f64) -> f64 {
        self.set_start + (track_secs - self.track_start) / self.ratio
    }

    /// Track position at set time `t`.
    pub fn track_time(&self, t: f64) -> f64 {
        self.track_start + (t - self.set_start) * self.ratio
    }
}

impl Timeline {
    pub fn build(doc: &MixDoc) -> Timeline {
        let mut segments: Vec<Segment> = Vec::new();
        let mut transitions = Vec::new();
        let mut set_bpm = Vec::new();
        let Some(first) = doc.tracks.first() else {
            return Timeline { segments, transitions, total: 0.0, set_bpm };
        };
        let maps: Vec<BeatMap> = doc.tracks.iter().map(beat_map).collect();
        // Tempo where it matters, from the grid (dynamic grids drift from the tag).
        let tempo = |k: usize, beat: f64| maps[k].bpm_around(beat, GRID_SPAN);
        let mut bpm = if has_tempo(first) { tempo(0, first.start_beat) } else { FALLBACK_BPM };
        set_bpm.push(bpm);
        segments.push(Segment {
            track: 0,
            set_start: 0.0,
            set_end: f64::INFINITY,
            track_start: maps[0].ms_at(first.start_beat) / 1000.0,
            ratio: 1.0,
        });
        let n = doc.transitions.len().min(doc.tracks.len() - 1);
        for k in 0..n {
            let tr = &doc.transitions[k];
            let a = segments[k].clone();
            let start = a.set_time(maps[k].ms_at(tr.start_at_beat) / 1000.0);
            let end = a.set_time(maps[k].ms_at(tr.start_at_beat + tr.length_beats()) / 1000.0).max(start);
            segments[k].set_end = end;
            transitions.push((start, end));
            // The set runs at what A plays at when B comes in.
            if has_tempo(&doc.tracks[k]) {
                bpm = tempo(k, tr.start_at_beat) * a.ratio;
            }
            let b = &doc.tracks[k + 1];
            let ratio = if !has_tempo(b) {
                1.0
            } else {
                let own = tempo(k + 1, tr.cue_in_beat);
                match tr.tempo_mode {
                    TempoMode::Native => {
                        bpm = own;
                        1.0
                    }
                    TempoMode::Hold | TempoMode::Ramp => bpm / own,
                }
            };
            set_bpm.push(bpm);
            segments.push(Segment {
                track: k + 1,
                set_start: start,
                set_end: f64::INFINITY,
                track_start: maps[k + 1].ms_at(tr.cue_in_beat) / 1000.0,
                ratio,
            });
        }
        // The last track plays to its end.
        let last = segments.last_mut().expect("at least one");
        let dur = doc.tracks[last.track].duration;
        last.set_end = last.set_time(dur).max(last.set_start);
        let total = last.set_end;
        // A track shorter than its transitions ends early.
        for s in &mut segments {
            let end_of_file = s.set_time(doc.tracks[s.track].duration);
            if end_of_file < s.set_end {
                s.set_end = end_of_file.max(s.set_start);
            }
        }
        Timeline { segments, transitions, total, set_bpm }
    }

    /// The tracks sounding at set time `t`: (track, track position, ratio).
    pub fn active_at(&self, t: f64) -> Vec<(usize, f64, f64)> {
        self.segments
            .iter()
            .filter(|s| s.set_start <= t && t < s.set_end)
            .map(|s| (s.track, s.track_time(t), s.ratio))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Curve, DeckCurves, MixTransition, Shape, validate, Issue};

    fn track(bpm: f64, secs: f64) -> MixTrack {
        let period = 60_000.0 / bpm;
        let n = (secs * 1000.0 / period) as u32;
        MixTrack {
            bpm,
            duration: secs,
            beats: (0..n).map(|k| ((k as f64 * period).round() as u32, (k % 4 + 1) as u16)).collect(),
            ..Default::default()
        }
    }

    fn blend(start: f64, beats: f64, mode: TempoMode) -> MixTransition {
        MixTransition {
            start_at_beat: start,
            cue_in_beat: 0.0,
            bars: (beats / 4.0) as u32,
            tempo_mode: mode,
            a: DeckCurves {
                volume: Curve::new(&[(0.0, 1.0, Shape::Linear), (beats, 0.0, Shape::Linear)]),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn hold_matches_b_to_the_set() {
        let doc = MixDoc {
            tracks: vec![track(120.0, 300.0), track(124.0, 300.0)],
            transitions: vec![blend(128.0, 64.0, TempoMode::Hold)],
        };
        let tl = Timeline::build(&doc);
        // Beat 128 at 120 BPM = 64 s; 64 beats more = 32 s.
        assert_eq!(tl.transitions, vec![(64.0, 96.0)]);
        // Beat times are whole ms, as in rekordbox: the grid tempo is that close.
        assert!((tl.segments[1].ratio - 120.0 / 124.0).abs() < 2e-4);
        assert_eq!(tl.segments[1].set_start, 64.0);
        assert_eq!(tl.segments[0].set_end, 96.0);
        assert!((tl.total - (64.0 + 300.0 * 124.0 / 120.0)).abs() < 0.1);
        let active = tl.active_at(80.0);
        assert_eq!(active.len(), 2);
        // B plays slower (120 of its 124 BPM): 16 s of set = 16 × 120/124 s of B.
        assert!((active[1].1 - 16.0 * 120.0 / 124.0).abs() < 1e-2);
        assert_eq!(tl.active_at(100.0).len(), 1);
    }

    #[test]
    fn native_above_8_bpm_changes_the_set_tempo() {
        let doc = MixDoc {
            tracks: vec![track(124.0, 300.0), track(128.0, 300.0), track(140.0, 300.0)],
            transitions: vec![blend(256.0, 64.0, TempoMode::Hold), blend(256.0, 16.0, TempoMode::Native)],
        };
        let tl = Timeline::build(&doc);
        for (got, want) in tl.set_bpm.iter().zip([124.0, 124.0, 140.0]) {
            assert!((got - want).abs() < 0.1, "{:?}", tl.set_bpm);
        }
        assert_eq!(tl.segments[2].ratio, 1.0);
        // Track 2 runs at 124 (stretched), so its transition comes later in set time.
        let (s, e) = tl.transitions[1];
        assert!(s > tl.transitions[0].1 && e > s);
    }

    #[test]
    fn a_track_without_grid_plays_unstretched() {
        let mut silent = track(0.0, 200.0);
        silent.bpm = 0.0;
        silent.beats.clear();
        let doc = MixDoc {
            tracks: vec![track(124.0, 300.0), silent],
            transitions: vec![blend(256.0, 64.0, TempoMode::Hold)],
        };
        let tl = Timeline::build(&doc);
        assert_eq!(tl.segments[1].ratio, 1.0);
        assert!((tl.total - (tl.segments[1].set_start + 200.0)).abs() < 1e-9);
    }

    #[test]
    fn dynamic_grid_ratio() {
        // B's grid: 64 beats at 124, then 126 — its tag says 124.
        let mut b = track(124.0, 300.0);
        let mut t = 0.0;
        b.beats = (0..500u32)
            .map(|k| {
                let ms = t;
                t += 60_000.0 / if k < 64 { 124.0 } else { 126.0 };
                (ms as u32, (k % 4 + 1) as u16)
            })
            .collect();
        let mut tr = blend(256.0, 64.0, TempoMode::Hold);
        tr.cue_in_beat = 80.0;
        let doc = MixDoc { tracks: vec![track(128.0, 300.0), b], transitions: vec![tr] };
        let tl = Timeline::build(&doc);
        assert!((tl.segments[1].ratio - 128.0 / 126.0).abs() < 2e-4, "{}", tl.segments[1].ratio);
    }

    #[test]
    fn stretch_over_six_percent_still_plays() {
        let mut doc = MixDoc {
            tracks: vec![track(120.0, 300.0), track(128.0, 300.0)],
            transitions: vec![blend(256.0, 64.0, TempoMode::Hold)],
        };
        assert!(validate(&mut doc).iter().any(|i| matches!(i, Issue::StretchHigh { .. })));
        assert!((Timeline::build(&doc).segments[1].ratio - 0.9375).abs() < 1e-3);
    }
}
