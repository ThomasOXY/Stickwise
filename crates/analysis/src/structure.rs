//! Song structure from features measured on the decoded audio, one set per
//! beat of the grid: bar-exact drops, breakdowns, build-ups, outro and the
//! mix points, as the same [`Suggestion`]s Smart Cue gives from waveforms.

use crate::smart_cue::{Kind, Suggestion, place_mix_out};

/// Bars in a phrase.
const PHRASE: usize = 8;
/// Bars on each side when comparing before/after a bar.
const SIDE: usize = 4;
/// Normalized low level above which the bass/kick counts as present.
const BASS_ON: f32 = 0.5;

/// One bar: its first beat and the mean of its beats.
struct Bar {
    start_ms: u32,
    low: f32,
    mid: f32,
    high: f32,
    flux: f32,
    rms: f32,
}

fn bars_of(beats: &[BeatFeatures]) -> Vec<Bar> {
    let starts: Vec<usize> = beats.iter().enumerate().filter(|(_, b)| b.beat_number == 1).map(|(i, _)| i).collect();
    starts
        .iter()
        .enumerate()
        .map(|(k, &a)| {
            let end = starts.get(k + 1).copied().unwrap_or(beats.len().min(a + 4));
            let v = &beats[a..end.max(a + 1).min(beats.len())];
            let m = |f: fn(&BeatFeatures) -> f32| v.iter().map(f).sum::<f32>() / v.len().max(1) as f32;
            Bar { start_ms: beats[a].time_ms, low: m(|b| b.low), mid: m(|b| b.mid), high: m(|b| b.high), flux: m(|b| b.flux), rms: m(|b| b.rms) }
        })
        .collect()
}

fn p90(v: &[f32]) -> f32 {
    let mut s: Vec<f32> = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    s.get((s.len() as f32 * 0.9) as usize).copied().filter(|x| *x > 0.0).unwrap_or(1.0)
}

fn mean(v: &[f32], a: usize, b: usize) -> f32 {
    let (a, b) = (a.min(v.len()), b.min(v.len()));
    if b <= a { 0.0 } else { v[a..b].iter().sum::<f32>() / (b - a) as f32 }
}

/// Structure of a track from its per-beat features: a point on the bar
/// where each change starts. Fewer than 24 bars: only Mix in.
pub fn analyze(beats: &[BeatFeatures], _bpm: f32) -> Vec<Suggestion> {
    let bars = bars_of(beats);
    let n = bars.len();
    let point = |kind: Kind, b: usize, label: &str, confidence: f32| Suggestion {
        kind,
        ai: false,
        time_ms: bars[b].start_ms,
        bar: b + 1,
        label: label.to_string(),
        confidence: confidence.clamp(0.0, 1.0),
    };
    if n == 0 {
        return Vec::new();
    }
    let mut out = vec![point(Kind::MixIn, 0, "Mix in", 1.0)];
    if n < 24 {
        return out;
    }
    let norm = |f: fn(&Bar) -> f32| {
        let v: Vec<f32> = bars.iter().map(f).collect();
        let r = p90(&v);
        v.into_iter().map(|x| x / r).collect::<Vec<f32>>()
    };
    let (low, mid, high, flux, rms) = (norm(|b| b.low), norm(|b| b.mid), norm(|b| b.high), norm(|b| b.flux), norm(|b| b.rms));
    let total: Vec<f32> = (0..n).map(|i| (low[i] + mid[i] + high[i]) / 3.0).collect();
    let end_bar = {
        let mut e = n;
        while e > 1 && rms[e - 1] < 0.12 {
            e -= 1;
        }
        e
    };
    let on: Vec<bool> = low.iter().map(|&l| l > BASS_ON).collect();

    // Runs of bass on / off, in bars.
    let mut runs: Vec<(bool, usize, usize)> = Vec::new(); // (on, from, to)
    for (i, &o) in on.iter().enumerate().take(end_bar) {
        match runs.last_mut() {
            Some(r) if r.0 == o => r.2 = i + 1,
            _ => runs.push((o, i, i + 1)),
        }
    }
    let (mut drops, mut breaks) = (0, 0);
    let outro_from = (end_bar as f32 * 0.72) as usize;
    let mut structural: Vec<usize> = Vec::new();
    for (k, r) in runs.iter().enumerate() {
        let len = r.2 - r.1;
        if r.0 && k > 0 && len >= SIDE {
            // The low end comes back (after an intro, a dip or a breakdown).
            let prev = runs[k - 1];
            if prev.2 - prev.1 >= SIDE || prev.1 == 0 {
                drops += 1;
                let contrast = mean(&low, r.1, r.1 + SIDE) - mean(&low, prev.1.max(r.1.saturating_sub(SIDE)), r.1);
                out.push(point(Kind::Drop, r.1, &format!("Drop {drops}"), contrast));
                structural.push(r.1);
                // A climbing phrase without the low end just before: a build-up.
                if prev.2 - prev.1 >= PHRASE {
                    let b = r.1 - PHRASE;
                    let rise = |v: &[f32]| mean(v, b + SIDE, r.1) - mean(v, b, b + SIDE);
                    if rise(&flux) + rise(&high) > 0.15 {
                        out.push(point(Kind::Build, b, &format!("Build {drops}"), (rise(&flux) + rise(&high)) / 0.4));
                        structural.push(b);
                    }
                }
            }
        } else if !r.0 && k > 0 && r.1 > 0 {
            if r.1 >= outro_from && r.2 >= end_bar {
                out.push(point(Kind::Outro, r.1, "Outro", 0.8));
                structural.push(r.1);
            } else if len >= PHRASE {
                // A build-up starting right here replaces the breakdown.
                if !out.iter().any(|x| x.kind == Kind::Build && x.bar == r.1 + 1) && !(r.2 - PHRASE == r.1 && build_follows(&flux, &high, r.1, r.2)) {
                    breaks += 1;
                    out.push(point(Kind::Break, r.1, &format!("Breakdown {breaks}"), 0.9));
                    structural.push(r.1);
                }
            }
        }
    }

    // Other changes (vocal, lead, energy): the strongest change within each
    // neighbourhood, away from the structural points.
    let novelty = |b: usize| {
        let d = |v: &[f32]| mean(v, b, b + SIDE) - mean(v, b.saturating_sub(SIDE), b);
        (d(&low).abs() + 0.6 * d(&mid).abs() + 0.4 * d(&high).abs() + 0.4 * d(&flux).abs(), d(&total))
    };
    let nov: Vec<(f32, f32)> = (0..n).map(|b| if b < 2 || b >= end_bar { (0.0, 0.0) } else { novelty(b) }).collect();
    let threshold = (0.5 * p90(&nov.iter().map(|x| x.0).collect::<Vec<_>>())).max(0.12);
    for b in 2..end_bar {
        let (v, dt) = nov[b];
        let peak = (b.saturating_sub(SIDE)..(b + SIDE).min(n)).all(|o| o == b || nov[o].0 < v || (nov[o].0 == v && o > b));
        if v >= threshold && peak && !structural.iter().any(|&s| s.abs_diff(b) < 2) {
            let kind = if dt > 0.0 { Kind::Up } else { Kind::Down };
            out.push(point(kind, b, if dt > 0.0 { "Up" } else { "Down" }, v / (2.0 * threshold)));
        }
    }

    // DJs mark the phrase start: a change that begins in the last bar of a
    // phrase (a bass cut, a fill) moves to the next bar. Phrases count from
    // the first downbeat.
    for x in out.iter_mut().filter(|x| !matches!(x.kind, Kind::MixIn | Kind::MixOut)) {
        let b = x.bar - 1;
        if (b + 1).is_multiple_of(PHRASE) && b + 1 < n {
            x.bar = b + 2;
            x.time_ms = bars[b + 1].start_ms;
        }
    }

    // Phrases count from the first drop.
    let first = out.iter().find(|x| x.kind == Kind::Drop).map(|x| x.bar - 1).unwrap_or(0) % PHRASE;
    let on_phrase = move |b: usize| b >= first && (b - first).is_multiple_of(PHRASE);
    if let Some(m) = place_mix_out(&out, &total, end_bar, &on_phrase).filter(|&m| m > 0 && m < n) {
        out.retain(|s| !(s.bar.abs_diff(m + 1) < SIDE && matches!(s.kind, Kind::Up | Kind::Down)));
        out.push(point(Kind::MixOut, m, "Mix out", 0.8));
    }
    out.sort_by_key(|s| s.time_ms);
    out
}

/// Whether [from, to) climbs like a build-up (flux and highs rise).
fn build_follows(flux: &[f32], high: &[f32], from: usize, to: usize) -> bool {
    let mid = (from + to) / 2;
    (mean(flux, mid, to) - mean(flux, from, mid)) + (mean(high, mid, to) - mean(high, from, mid)) > 0.15
}

/// Beats (1..=3) bar 1 should move forward so that the bars' accents and
/// section changes fall on beat 1, with a confidence 0..1; `None` when the
/// grid fits, the evidence is weak, or the tempo changes (beat spacing
/// varying by more than 2 %).
pub fn downbeat_shift(beats: &[BeatFeatures]) -> Option<(u8, f32)> {
    if beats.len() < 64 {
        return None;
    }
    let mut gaps: Vec<u32> = beats.windows(2).map(|w| w[1].time_ms.saturating_sub(w[0].time_ms)).collect();
    gaps.sort_unstable();
    let median = gaps[gaps.len() / 2] as f32;
    if gaps.iter().any(|&g| (g as f32 - median).abs() > 0.02 * median + 2.0) {
        return None;
    }
    let first = beats.iter().position(|b| b.beat_number == 1)?;
    let phase = |i: usize| (i + 4 - first % 4) % 4;
    // Section changes at beat level: low end over the next 8 beats against the last 8.
    let w = 8;
    let low: Vec<f32> = beats.iter().map(|b| b.low).collect();
    let change: Vec<f32> = (0..low.len()).map(|i| if i < w || i + w > low.len() { 0.0 } else { (mean(&low, i, i + w) - mean(&low, i - w, i)).abs() }).collect();
    let peak = change.iter().cloned().fold(0.0, f32::max);
    if peak <= 0.0 {
        return None;
    }
    let mut accent = [0f32; 4];
    let mut changes = [0f32; 4];
    for i in 0..beats.len() {
        accent[phase(i)] += low[i];
        // Only clear local peaks count as changes.
        let local = (i.saturating_sub(2)..(i + 3).min(change.len())).all(|o| change[o] <= change[i]);
        if local && change[i] > 0.5 * peak {
            changes[phase(i)] += 1.0;
        }
    }
    let total_changes: f32 = changes.iter().sum();
    let score = |p: usize| accent[p] / accent.iter().sum::<f32>().max(1e-6) + if total_changes > 0.0 { changes[p] / total_changes } else { 0.0 };
    let best = (0..4).max_by(|&a, &b| score(a).total_cmp(&score(b)))?;
    if best == 0 || total_changes < 3.0 {
        return None;
    }
    let confidence = changes[best] / total_changes;
    (confidence >= 0.7 && score(best) > 1.2 * score(0)).then_some((best as u8, confidence))
}

/// What the audio does during one beat of the grid.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BeatFeatures {
    pub time_ms: u32,
    /// 1..=4 as in the grid.
    pub beat_number: u16,
    /// RMS of the bands (below 200 Hz, 200–2500 Hz, above 2500 Hz).
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    /// How much mid and high rise from frame to frame (onsets).
    pub flux: f32,
    /// Mean peak level.
    pub rms: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smart_cue::Kind;

    const BEAT_MS: f64 = 60000.0 / 128.0;

    /// Bars as (count, low, mid, high, flux); four equal beats each.
    fn track(bars: &[(usize, f32, f32, f32, f32)]) -> Vec<BeatFeatures> {
        let mut out = Vec::new();
        for &(n, low, mid, high, flux) in bars {
            for _ in 0..n * 4 {
                let i = out.len();
                out.push(BeatFeatures { time_ms: (i as f64 * BEAT_MS) as u32, beat_number: (i % 4 + 1) as u16, low, mid, high, flux, rms: (low + mid + high) / 3.0 });
            }
        }
        out
    }

    fn kinds(s: &[crate::smart_cue::Suggestion]) -> Vec<(Kind, usize)> {
        s.iter().map(|x| (x.kind, x.bar)).collect()
    }

    const OFF: (f32, f32, f32, f32) = (0.1, 0.5, 0.4, 0.3);
    const ON: (f32, f32, f32, f32) = (1.0, 0.6, 0.5, 0.4);
    fn b(n: usize, v: (f32, f32, f32, f32)) -> (usize, f32, f32, f32, f32) {
        (n, v.0, v.1, v.2, v.3)
    }

    #[test]
    fn drop_lands_on_its_bar() {
        let s = analyze(&track(&[b(5, OFF), b(35, ON)]), 128.0);
        assert!(kinds(&s).contains(&(Kind::Drop, 6)), "{:?}", kinds(&s));
    }

    #[test]
    fn break_needs_a_phrase() {
        let s = analyze(&track(&[b(8, OFF), b(24, ON), b(4, OFF), b(28, ON)]), 128.0);
        assert!(!s.iter().any(|x| x.kind == Kind::Break), "{:?}", kinds(&s));
        let s = analyze(&track(&[b(8, OFF), b(24, ON), b(16, OFF), b(24, ON)]), 128.0);
        assert!(kinds(&s).contains(&(Kind::Break, 33)), "{:?}", kinds(&s));
    }

    #[test]
    fn build_before_drop() {
        let mut t = track(&[b(24, ON)]);
        for k in 0..8 {
            // Bars 25–32: no low end, climbing.
            let r = k as f32 / 7.0;
            t.extend(track(&[(1, 0.1, 0.4 + 0.4 * r, 0.3 + 0.6 * r, 0.2 + 0.8 * r)]).into_iter().map(|mut x| {
                x.time_ms += ((24 + k) as f64 * 4.0 * BEAT_MS) as u32;
                x
            }));
        }
        t.extend(track(&[b(32, ON)]).into_iter().map(|mut x| {
            x.time_ms += (32.0 * 4.0 * BEAT_MS) as u32;
            x
        }));
        let s = analyze(&t, 128.0);
        assert!(kinds(&s).contains(&(Kind::Build, 25)), "{:?}", kinds(&s));
        assert!(kinds(&s).contains(&(Kind::Drop, 33)), "{:?}", kinds(&s));
        assert!(!kinds(&s).contains(&(Kind::Break, 25)), "{:?}", kinds(&s));
    }

    #[test]
    fn mix_out_after_last_drop() {
        let s = analyze(
            &track(&[(16, 0.1, 0.6, 0.4, 0.3), (16, 1.0, 0.6, 0.4, 0.3), (8, 0.1, 0.6, 0.4, 0.3), (28, 1.0, 1.0, 0.9, 0.6), (16, 0.8, 0.3, 0.15, 0.2)]),
            128.0,
        );
        assert!(kinds(&s).contains(&(Kind::Drop, 41)), "{:?}", kinds(&s));
        assert_eq!(s.iter().find(|x| x.kind == Kind::MixOut).map(|x| x.bar), Some(69), "{:?}", kinds(&s));
    }

    #[test]
    fn a_change_one_bar_before_a_phrase_lands_on_the_phrase() {
        // The bass cuts in bar 40, the last bar of a phrase; the breakdown
        // (as a DJ marks it) starts with the next phrase at 41.
        let s = analyze(&track(&[b(8, OFF), b(31, ON), b(17, OFF), b(24, ON)]), 128.0);
        assert!(kinds(&s).contains(&(Kind::Break, 41)), "{:?}", kinds(&s));
        // A drop in bar 6 is nowhere near a phrase start: it stays.
        let s = analyze(&track(&[b(5, OFF), b(35, ON)]), 128.0);
        assert!(kinds(&s).contains(&(Kind::Drop, 6)), "{:?}", kinds(&s));
    }

    #[test]
    fn short_track_only_mix_in() {
        let s = analyze(&track(&[b(10, OFF), b(10, ON)]), 128.0);
        assert_eq!(kinds(&s), vec![(Kind::MixIn, 1)]);
    }

    /// Bars whose low end is strongest on `accent` (1..=4) and whose
    /// sections change on that beat too.
    fn phased(accent: usize) -> Vec<BeatFeatures> {
        let mut t = Vec::new();
        for bar in 0..64 {
            let section_on = (bar / 8) % 2 == 1;
            for beat in 0..4 {
                let i = bar * 4 + beat;
                // The section switches on beat `accent` of the bar.
                let on = if beat + 1 >= accent { section_on } else { (bar.max(1) - 1) / 8 % 2 == 1 };
                let low = if on { 1.0 } else { 0.2 } * if beat + 1 == accent { 1.0 } else { 0.6 };
                t.push(BeatFeatures { time_ms: (i as f64 * BEAT_MS) as u32, beat_number: (beat + 1) as u16, low, mid: 0.5, high: 0.4, flux: 0.3, rms: 0.5 });
            }
        }
        t
    }

    #[test]
    fn downbeat_shift_found() {
        let (n, c) = downbeat_shift(&phased(2)).expect("a shift");
        assert_eq!(n, 1);
        assert!(c >= 0.7, "{c}");
    }

    #[test]
    fn downbeat_shift_none_when_right() {
        assert_eq!(downbeat_shift(&phased(1)), None);
    }

    #[test]
    fn downbeat_shift_none_for_tempo_changes() {
        let mut t = phased(2);
        let half = t.len() / 2;
        for (k, x) in t.iter_mut().enumerate().skip(half) {
            // 5 % slower from the middle on.
            x.time_ms += ((k - half) as f64 * BEAT_MS * 0.05) as u32;
        }
        assert_eq!(downbeat_shift(&t), None);
    }
}
