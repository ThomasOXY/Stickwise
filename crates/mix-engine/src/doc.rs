//! The set as a document: tracks in order and, between each two, a
//! transition with curves for both decks. Stored as JSON in the library and
//! sent to the UI as is.

use serde::{Deserialize, Serialize};

/// Kill level of an EQ band (dB): treated as silence.
pub const KILL_DB: f32 = -60.0;
/// Highest boost of an EQ band (dB).
pub const MAX_DB: f32 = 6.0;
/// Under `Hold`, stretching more than this (percent) gets a warning.
pub const STRETCH_WARN_PERCENT: f64 = 6.0;
/// Up to this BPM difference the incoming track follows the set tempo.
pub const HOLD_MAX_BPM_DIFF: f64 = 8.0;

/// How a curve gets from one point to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    #[default]
    Linear,
    /// Keep this value until the next point, then jump.
    Hold,
    /// S-curve (smoothstep).
    Smooth,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    /// Beats from the start of the transition (in the outgoing track's beats).
    pub beat: f64,
    pub value: f32,
    #[serde(default)]
    pub shape: Shape,
}

/// Points in beat order.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Curve(pub Vec<Point>);

impl Curve {
    pub fn new(points: &[(f64, f32, Shape)]) -> Curve {
        Curve(points.iter().map(|&(beat, value, shape)| Point { beat, value, shape }).collect())
    }

    /// Value at a beat: the first value before the first point, the last
    /// after the last, `default` for an empty curve.
    pub fn value_at(&self, beat: f64, default: f32) -> f32 {
        let p = &self.0;
        let Some(first) = p.first() else { return default };
        if beat <= first.beat {
            return first.value;
        }
        let k = p.partition_point(|q| q.beat <= beat);
        if k >= p.len() {
            return p[p.len() - 1].value;
        }
        let (a, b) = (p[k - 1], p[k]);
        let span = b.beat - a.beat;
        if span <= 0.0 {
            return b.value;
        }
        let x = ((beat - a.beat) / span) as f32;
        let f = match a.shape {
            Shape::Linear => x,
            Shape::Hold => 0.0,
            Shape::Smooth => x * x * (3.0 - 2.0 * x),
        };
        a.value + (b.value - a.value) * f
    }

    /// Beat of the last point, if any.
    pub fn last_beat(&self) -> Option<f64> {
        self.0.last().map(|p| p.beat)
    }
}

/// The curves of one deck during a transition. Empty curves mean neutral:
/// full volume, bands at 0 dB, filter off, no echo.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeckCurves {
    /// 0..=1.
    pub volume: Curve,
    /// dB, [`KILL_DB`]..=[`MAX_DB`].
    pub low: Curve,
    pub mid: Curve,
    pub high: Curve,
    /// −1 full low-pass … 0 off … +1 full high-pass.
    pub filter: Curve,
    /// Echo send 0..=1.
    pub echo: Curve,
}

/// The values of all lanes at one beat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeckState {
    pub volume: f32,
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub filter: f32,
    pub echo: f32,
}

impl DeckState {
    pub const NEUTRAL: DeckState = DeckState { volume: 1.0, low: 0.0, mid: 0.0, high: 0.0, filter: 0.0, echo: 0.0 };
}

impl DeckCurves {
    pub fn at(&self, beat: f64) -> DeckState {
        let n = DeckState::NEUTRAL;
        DeckState {
            volume: self.volume.value_at(beat, n.volume).clamp(0.0, 1.0),
            low: self.low.value_at(beat, n.low).clamp(KILL_DB, MAX_DB),
            mid: self.mid.value_at(beat, n.mid).clamp(KILL_DB, MAX_DB),
            high: self.high.value_at(beat, n.high).clamp(KILL_DB, MAX_DB),
            filter: self.filter.value_at(beat, n.filter).clamp(-1.0, 1.0),
            echo: self.echo.value_at(beat, n.echo).clamp(0.0, 1.0),
        }
    }
}

/// What the incoming track's tempo does (spec 6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TempoMode {
    /// Plays at the set tempo, and stays there.
    #[default]
    Hold,
    /// Plays at its own tempo, which becomes the set tempo.
    Native,
    /// Reserved: back to its own tempo after the transition. Plays as `Hold` for now.
    Ramp,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MixTrack {
    pub id: i64,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    pub path: String,
    /// The track's own tempo.
    pub bpm: f64,
    /// (ms, beat in bar) from the analysis or the DJ's grid; empty = no grid.
    pub beats: Vec<(u32, u16)>,
    /// Seconds.
    pub duration: f64,
    /// Level matching gain (dB).
    pub gain_db: f32,
    /// Where the first track of the set starts (beats); unused for the others,
    /// which start where their transition says.
    pub start_beat: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MixTransition {
    /// Technique id (`long-blend`, `drop-swap` …) the curves came from.
    pub technique: String,
    /// Beat of the outgoing track where the incoming one starts.
    pub start_at_beat: f64,
    /// Beat of the incoming track it starts from.
    pub cue_in_beat: f64,
    /// Blend length the technique was asked for (bars).
    pub bars: u32,
    /// Where the trick lands in A (its drop for swaps), beats from the start.
    #[serde(default)]
    pub key_beat: Option<f64>,
    pub tempo_mode: TempoMode,
    /// Outgoing deck.
    pub a: DeckCurves,
    /// Incoming deck.
    pub b: DeckCurves,
    /// Changed by the DJ: the planner leaves it alone.
    pub edited: bool,
}

impl MixTransition {
    /// Where the outgoing curves start: 0, or the earliest A point before it
    /// (an echo sent early).
    pub fn earliest_beat(&self) -> f64 {
        let a = &self.a;
        [&a.volume, &a.low, &a.mid, &a.high, &a.filter, &a.echo]
            .iter()
            .filter_map(|c| c.0.first().map(|p| p.beat))
            .fold(0.0, f64::min)
    }

    /// Real length in beats: up to where the outgoing track's volume reaches
    /// 0 (spec 6.1); the asked-for blend when the curve never gets there.
    pub fn length_beats(&self) -> f64 {
        self.a
            .volume
            .0
            .iter()
            .rev()
            .find(|p| p.value <= 0.0)
            .map(|p| p.beat)
            .unwrap_or(self.bars as f64 * 4.0)
            .max(0.0)
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MixDoc {
    pub tracks: Vec<MixTrack>,
    /// `transitions[k]` goes from `tracks[k]` to `tracks[k + 1]`.
    pub transitions: Vec<MixTransition>,
}

/// Something about the set the DJ should know.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Issue {
    /// The transition started before the previous one ended; moved.
    Overlap { transition: usize, clipped_to_beat: f64 },
    /// The incoming track is stretched by more than [`STRETCH_WARN_PERCENT`].
    StretchHigh { transition: usize, percent: f64 },
    /// The track has no beat grid; it plays unstretched on a 120 BPM guess.
    NoGrid { track: usize },
    /// The transition would run past the end of the outgoing track; moved earlier.
    PastEnd { transition: usize, clipped_to_beat: f64 },
}

/// Check a set and fix what can be fixed: a transition that would start
/// before the previous one ends is moved to the next bar after it (only two
/// tracks ever play at once).
pub fn validate(doc: &mut MixDoc) -> Vec<Issue> {
    let mut issues = Vec::new();
    for (k, t) in doc.tracks.iter().enumerate() {
        if t.beats.len() < 2 {
            issues.push(Issue::NoGrid { track: k });
        }
    }
    let n = doc.transitions.len().min(doc.tracks.len().saturating_sub(1));
    for k in 0..n {
        // A transition must end before the outgoing track does.
        let a = &doc.tracks[k];
        if a.beats.len() >= 2 && a.duration > 0.0 {
            let last = crate::timeline::beat_map(a).beat_at(a.duration * 1000.0);
            let t = &mut doc.transitions[k];
            if t.start_at_beat + t.length_beats() > last {
                let clipped = ((last - t.length_beats()) / 4.0).floor() * 4.0;
                t.start_at_beat = clipped.max(0.0);
                issues.push(Issue::PastEnd { transition: k, clipped_to_beat: t.start_at_beat });
            }
        }
        if k == 0 {
            continue;
        }
        // The previous transition ends this many beats into track k
        // (beat-matched, so beats count the same on both decks); this one's
        // curves, early points included, start after it.
        let prev = &doc.transitions[k - 1];
        let end = prev.cue_in_beat + prev.length_beats();
        let t = &mut doc.transitions[k];
        let early = t.earliest_beat();
        if t.start_at_beat + early < end {
            let clipped = ((end - early) / 4.0).ceil() * 4.0;
            t.start_at_beat = clipped;
            issues.push(Issue::Overlap { transition: k, clipped_to_beat: clipped });
        }
    }
    let mut set_bpm = doc.tracks.first().map_or(0.0, |t| t.bpm);
    for k in 0..n {
        let b = doc.tracks[k + 1].bpm;
        match doc.transitions[k].tempo_mode {
            TempoMode::Native => set_bpm = b,
            TempoMode::Hold | TempoMode::Ramp => {
                if set_bpm > 0.0 && b > 0.0 {
                    let percent = (set_bpm / b - 1.0) * 100.0;
                    if percent.abs() > STRETCH_WARN_PERCENT {
                        issues.push(Issue::StretchHigh { transition: k, percent });
                    }
                }
            }
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_shapes() {
        let lin = Curve::new(&[(0.0, 0.0, Shape::Linear), (4.0, 1.0, Shape::Linear)]);
        assert_eq!(lin.value_at(-1.0, 9.0), 0.0);
        assert_eq!(lin.value_at(2.0, 9.0), 0.5);
        assert_eq!(lin.value_at(4.0, 9.0), 1.0);
        assert_eq!(lin.value_at(8.0, 9.0), 1.0);
        let hold = Curve::new(&[(0.0, 0.0, Shape::Hold), (4.0, 1.0, Shape::Linear)]);
        assert_eq!(hold.value_at(3.99, 9.0), 0.0);
        assert_eq!(hold.value_at(4.0, 9.0), 1.0);
        let smooth = Curve::new(&[(0.0, 0.0, Shape::Smooth), (4.0, 1.0, Shape::Linear)]);
        assert_eq!(smooth.value_at(2.0, 9.0), 0.5);
        assert!(smooth.value_at(1.0, 9.0) < 0.25);
        assert_eq!(Curve::default().value_at(3.0, 9.0), 9.0);
    }

    #[test]
    fn neutral_deck() {
        assert_eq!(DeckCurves::default().at(10.0), DeckState::NEUTRAL);
    }

    fn track(bpm: f64) -> MixTrack {
        MixTrack { bpm, beats: vec![(0, 1), (500, 2)], ..Default::default() }
    }

    fn blend(start: f64, cue_in: f64, beats: f64) -> MixTransition {
        MixTransition {
            technique: "long-blend".into(),
            start_at_beat: start,
            cue_in_beat: cue_in,
            bars: (beats / 4.0) as u32,
            a: DeckCurves {
                volume: Curve::new(&[(0.0, 1.0, Shape::Linear), (beats, 0.0, Shape::Linear)]),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn round_trips_as_json() {
        let doc = MixDoc { tracks: vec![track(124.0), track(126.0)], transitions: vec![blend(256.0, 0.0, 64.0)] };
        let json = serde_json::to_string(&doc).unwrap();
        assert!(json.contains("\"startAtBeat\":256.0"));
        assert_eq!(serde_json::from_str::<MixDoc>(&json).unwrap(), doc);
    }

    #[test]
    fn length_is_where_the_outgoing_track_is_gone() {
        assert_eq!(blend(0.0, 0.0, 128.0).length_beats(), 128.0);
        let mut t = blend(0.0, 0.0, 128.0);
        t.a.volume = Curve::default();
        assert_eq!(t.length_beats(), 128.0); // from bars
    }

    #[test]
    fn overlapping_transitions_are_moved() {
        // Track 2 is entered at beat 0 with a 64-beat blend, but left at beat 40.
        let mut doc = MixDoc {
            tracks: vec![track(124.0), track(124.0), track(124.0)],
            transitions: vec![blend(256.0, 0.0, 64.0), blend(40.0, 0.0, 64.0)],
        };
        let issues = validate(&mut doc);
        assert_eq!(issues, vec![Issue::Overlap { transition: 1, clipped_to_beat: 64.0 }]);
        assert_eq!(doc.transitions[1].start_at_beat, 64.0);
        // Between bars: up to the next bar.
        doc.transitions[0].cue_in_beat = 2.0;
        doc.transitions[1].start_at_beat = 10.0;
        validate(&mut doc);
        assert_eq!(doc.transitions[1].start_at_beat, 68.0);
    }

    #[test]
    fn early_points_count_for_overlaps_and_ends_are_kept() {
        let mut doc = MixDoc {
            tracks: vec![track(124.0), track(124.0), track(124.0)],
            transitions: vec![blend(256.0, 0.0, 64.0), blend(64.0, 0.0, 64.0)],
        };
        // An echo sent 8 beats before transition 1: it would reach into transition 0.
        doc.transitions[1].a.echo = Curve::new(&[(-8.0, 1.0, Shape::Hold)]);
        let issues = validate(&mut doc);
        assert!(issues.contains(&Issue::Overlap { transition: 1, clipped_to_beat: 72.0 }));
        // Track 0 is 300 s at 124 BPM = 620 beats: a 64-beat blend from 600 runs past its end.
        let mut doc = MixDoc {
            tracks: vec![long(124.0, 300.0), long(124.0, 300.0)],
            transitions: vec![blend(600.0, 0.0, 64.0)],
        };
        let issues = validate(&mut doc);
        assert!(matches!(issues[0], Issue::PastEnd { transition: 0, .. }), "{issues:?}");
        assert!(doc.transitions[0].start_at_beat + 64.0 <= 620.0);
    }

    fn long(bpm: f64, secs: f64) -> MixTrack {
        let period = 60_000.0 / bpm;
        MixTrack {
            bpm,
            duration: secs,
            beats: (0..((secs * 1000.0 / period) as u32)).map(|k| ((k as f64 * period) as u32, (k % 4 + 1) as u16)).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn warns_about_stretch_and_missing_grids() {
        let mut doc = MixDoc {
            tracks: vec![track(120.0), track(128.0), MixTrack { bpm: 0.0, ..Default::default() }],
            transitions: vec![blend(256.0, 0.0, 64.0), blend(256.0, 0.0, 64.0)],
        };
        let issues = validate(&mut doc);
        assert!(issues.contains(&Issue::NoGrid { track: 2 }));
        assert!(issues.iter().any(|i| matches!(i, Issue::StretchHigh { transition: 0, percent } if (percent + 6.25).abs() < 1e-9)));
        // Native: no stretch, no warning.
        doc.transitions[0].tempo_mode = TempoMode::Native;
        assert!(!validate(&mut doc).iter().any(|i| matches!(i, Issue::StretchHigh { .. })));
    }
}
