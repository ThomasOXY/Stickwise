//! Curves from a technique: the planner picks how A hands over to B, this
//! turns it into volume / EQ / echo moves both decks make, which the DJ can
//! then fine-tune point by point.

use analysis::set_planner::{Technique, Transition};

use crate::beats::BeatMap;
use crate::doc::{Curve, DeckCurves, HOLD_MAX_BPM_DIFF, KILL_DB, MixTransition, Shape, TempoMode};

use Shape::{Hold, Linear, Smooth};

/// Default curves for a technique: (outgoing A, incoming B), beats from the
/// start of the transition. `key_beat` is where the trick lands in A (its
/// drop for drop swaps and double drops), relative to the start.
pub fn curves_for(technique: Technique, bars: u32, key_beat: Option<f64>) -> (DeckCurves, DeckCurves) {
    let l = (bars.max(1) * 4) as f64;
    let c = Curve::new;
    match technique {
        Technique::LongBlend => (
            DeckCurves {
                volume: c(&[(l / 2.0, 1.0, Linear), (l, 0.0, Linear)]),
                low: c(&[(0.0, 0.0, Hold), (l / 2.0, KILL_DB, Linear)]),
                ..Default::default()
            },
            DeckCurves {
                volume: c(&[(0.0, 0.0, Linear), (l / 2.0, 1.0, Linear)]),
                low: c(&[(0.0, KILL_DB, Hold), (l / 2.0, 0.0, Linear)]),
                ..Default::default()
            },
        ),
        Technique::BreakdownBlend => (
            DeckCurves {
                volume: c(&[(32.0, 1.0, Linear), (64.0, 0.0, Linear)]),
                ..Default::default()
            },
            DeckCurves {
                volume: c(&[(0.0, 0.0, Smooth), (32.0, 1.0, Linear)]),
                low: c(&[(0.0, KILL_DB, Hold), (64.0, 0.0, Linear)]),
                ..Default::default()
            },
        ),
        Technique::DropSwap => {
            let k = key_beat.unwrap_or(l);
            (
                DeckCurves {
                    volume: c(&[(0.0, 1.0, Hold), (k, 0.0, Linear)]),
                    ..Default::default()
                },
                DeckCurves {
                    volume: c(&[(0.0, 0.7, Hold), (k, 1.0, Linear)]),
                    low: c(&[(0.0, KILL_DB, Hold), (k, 0.0, Linear)]),
                    ..Default::default()
                },
            )
        }
        Technique::DoubleDrop => {
            let k = key_beat.unwrap_or(l);
            (
                DeckCurves {
                    low: c(&[(0.0, 0.0, Hold), (k, KILL_DB, Linear)]),
                    volume: c(&[(k + 32.0, 1.0, Linear), (k + 48.0, 0.0, Linear)]),
                    ..Default::default()
                },
                DeckCurves {
                    volume: c(&[(0.0, 1.0, Linear)]),
                    ..Default::default()
                },
            )
        }
        Technique::EchoOut => (
            DeckCurves {
                volume: c(&[(0.0, 1.0, Linear), (4.0, 0.0, Linear)]),
                echo: c(&[(0.0, 1.0, Hold)]),
                ..Default::default()
            },
            DeckCurves {
                volume: c(&[(0.0, 1.0, Linear)]),
                ..Default::default()
            },
        ),
    }
}

/// The technique a stored id names (`Technique::id`).
pub fn technique_from_id(id: &str) -> Option<Technique> {
    [Technique::LongBlend, Technique::BreakdownBlend, Technique::DropSwap, Technique::DoubleDrop, Technique::EchoOut]
        .into_iter()
        .find(|t| t.id() == id)
}

/// Curves back to what the transition's technique makes of its length and
/// key beat; start, cue-in, tempo and `edited` stay as they are.
pub fn reset_curves(t: &mut MixTransition) {
    let tech = technique_from_id(&t.technique).unwrap_or(Technique::LongBlend);
    let (a, b) = curves_for(tech, t.bars, t.key_beat);
    t.a = a;
    t.b = b;
}

/// Tempo mode by the 8-BPM rule (spec 6.2): B follows the set tempo when it
/// is close enough, else plays at its own.
pub fn tempo_mode(set_bpm: f64, b_bpm: f64) -> TempoMode {
    if set_bpm > 0.0 && b_bpm > 0.0 && (set_bpm - b_bpm).abs() > HOLD_MAX_BPM_DIFF {
        TempoMode::Native
    } else {
        TempoMode::Hold
    }
}

fn round(beat: f64) -> f64 {
    (beat * 1000.0).round() / 1000.0
}

/// A planner transition as a mix transition: times turned into beats of
/// each track, curves from the technique. When B is too far from the set
/// tempo to be matched, it plays at its own and the hand-over becomes an
/// echo out (no two beats that cannot line up).
pub fn from_plan(t: &Transition, a: &BeatMap, b: &BeatMap, set_bpm: f64, b_bpm: f64) -> MixTransition {
    let mode = tempo_mode(set_bpm, b_bpm);
    let technique = if mode == TempoMode::Native { Technique::EchoOut } else { t.technique };
    let mut start = round(a.beat_at(t.start_at_ms as f64));
    let key = t.a_marks.get(1).map(|m| round(a.beat_at(m.time_ms as f64)) - start);
    if technique != t.technique {
        // Echo out where the planned hand-over would have finished, not
        // where it would have started: A plays as long as planned.
        let planned = MixTransition { a: curves_for(t.technique, t.bars, key).0, bars: t.bars, ..Default::default() };
        start = round(start + (planned.length_beats() - 4.0).max(0.0));
    }
    let (ca, cb) = curves_for(technique, t.bars, key);
    MixTransition {
        technique: technique.id().to_string(),
        start_at_beat: start,
        cue_in_beat: round(b.beat_at(t.cue_in_ms as f64)),
        bars: t.bars,
        key_beat: key,
        tempo_mode: mode,
        a: ca,
        b: cb,
        edited: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use analysis::set_planner::Mark;

    fn state(c: &DeckCurves, beat: f64) -> (f32, f32, f32) {
        let s = c.at(beat);
        (s.volume, s.low, s.echo)
    }

    #[test]
    fn long_blend_swaps_bass_halfway() {
        let (a, b) = curves_for(Technique::LongBlend, 32, None);
        assert_eq!(state(&a, 0.0), (1.0, 0.0, 0.0));
        assert_eq!(state(&b, 0.0), (0.0, KILL_DB, 0.0));
        assert_eq!(state(&a, 64.0), (1.0, KILL_DB, 0.0));
        assert_eq!(state(&b, 64.0), (1.0, 0.0, 0.0));
        assert_eq!(state(&a, 96.0).0, 0.5);
        assert_eq!(state(&a, 128.0).0, 0.0);
    }

    #[test]
    fn breakdown_blend() {
        let (a, b) = curves_for(Technique::BreakdownBlend, 16, None);
        assert_eq!(state(&b, 0.0).0, 0.0);
        assert_eq!(state(&b, 16.0).0, 0.5);
        assert_eq!(state(&b, 32.0).0, 1.0);
        assert_eq!(state(&a, 32.0).0, 1.0);
        assert_eq!(state(&a, 64.0).0, 0.0);
        assert_eq!(state(&b, 63.0).1, KILL_DB);
        assert_eq!(state(&b, 64.0).1, 0.0);
    }

    #[test]
    fn drop_swap_lands_on_the_drop() {
        let (a, b) = curves_for(Technique::DropSwap, 16, Some(32.0));
        assert_eq!(state(&a, 31.9).0, 1.0);
        assert_eq!(state(&a, 32.0).0, 0.0);
        assert_eq!(state(&b, 0.0), (0.7, KILL_DB, 0.0));
        assert_eq!(state(&b, 32.0), (1.0, 0.0, 0.0));
    }

    #[test]
    fn double_drop_keeps_both() {
        let (a, b) = curves_for(Technique::DoubleDrop, 16, Some(32.0));
        assert_eq!(state(&a, 31.0), (1.0, 0.0, 0.0));
        assert_eq!(state(&a, 32.0), (1.0, KILL_DB, 0.0));
        assert_eq!(state(&a, 72.0).0, 0.5);
        assert_eq!(state(&a, 80.0).0, 0.0);
        assert_eq!(state(&b, 40.0).0, 1.0);
    }

    #[test]
    fn echo_out() {
        let (a, b) = curves_for(Technique::EchoOut, 16, None);
        assert_eq!(state(&a, 0.0), (1.0, 0.0, 1.0));
        assert_eq!(state(&a, 2.0).0, 0.5);
        assert_eq!(state(&a, 4.0).0, 0.0);
        assert_eq!(state(&b, 0.0).0, 1.0);
    }

    fn plan(technique: Technique, start_ms: u32, drop_ms: u32) -> Transition {
        Transition {
            from: 1,
            to: 2,
            key_relation: "same",
            key_ok: true,
            pitch_percent: 0.0,
            tempo_ok: true,
            bars: 32,
            start_at_ms: start_ms,
            cue_in_ms: 1000,
            energy_step: 0.0,
            technique,
            a_marks: vec![
                Mark { time_ms: start_ms, label: "x".into() },
                Mark { time_ms: drop_ms, label: "Drop".into() },
            ],
            b_marks: vec![],
            tips: vec![],
            cost: 0.0,
        }
    }

    #[test]
    fn ids_round_trip() {
        for t in [Technique::LongBlend, Technique::BreakdownBlend, Technique::DropSwap, Technique::DoubleDrop, Technique::EchoOut] {
            assert_eq!(technique_from_id(t.id()), Some(t));
        }
        assert_eq!(technique_from_id("x"), None);
    }

    #[test]
    fn reset_keeps_placement_and_edit_mark() {
        let a = BeatMap::constant(120.0, 0.0, 600_000.0);
        let mut t = from_plan(&plan(Technique::DropSwap, 120_000, 136_000), &a, &a, 124.0, 124.0);
        assert_eq!(t.key_beat, Some(32.0));
        t.technique = "long-blend".into();
        t.bars = 8;
        t.start_at_beat = 300.0;
        t.edited = true;
        t.a.volume.0[0].beat = 3.0; // hand-moved
        reset_curves(&mut t);
        assert_eq!(t.length_beats(), 32.0);
        assert_eq!((t.start_at_beat, t.edited), (300.0, true));
    }

    #[test]
    fn old_bodies_have_no_key_beat() {
        let t: MixTransition = serde_json::from_str(r#"{"technique":"long-blend","startAtBeat":1.0,"cueInBeat":0.0,"bars":16,"tempoMode":"hold","a":{},"b":{},"edited":false}"#).unwrap();
        assert_eq!(t.key_beat, None);
    }

    #[test]
    fn from_plan_in_beats_with_the_8_bpm_rule() {
        let a = BeatMap::constant(120.0, 0.0, 600_000.0);
        let b = BeatMap::constant(120.0, 0.0, 600_000.0);
        let t = from_plan(&plan(Technique::DropSwap, 120_000, 136_000), &a, &b, 124.0, 128.0);
        assert_eq!(t.tempo_mode, TempoMode::Hold);
        assert_eq!(t.technique, "drop-swap");
        assert_eq!(t.start_at_beat, 240.0);
        assert_eq!(t.cue_in_beat, 2.0);
        assert_eq!(t.length_beats(), 32.0); // up to A's drop
        let t = from_plan(&plan(Technique::LongBlend, 120_000, 0), &a, &b, 124.0, 134.0);
        assert_eq!(t.tempo_mode, TempoMode::Native);
        assert_eq!(t.technique, "echo-out");
        // The 128-beat blend from beat 240 would end at 368: echo out over its last 4 beats.
        assert_eq!(t.start_at_beat, 364.0);
        let t = from_plan(&plan(Technique::LongBlend, 120_000, 0), &a, &b, 124.0, 126.0);
        assert_eq!(t.length_beats(), 128.0);
    }
}
