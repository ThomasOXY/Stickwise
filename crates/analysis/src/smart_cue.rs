//! Smart Cue: find the structural points DJs put cues on — where the mix
//! can start, drops, breakdowns, build-ups, outro and where to mix out.
//!
//! Dance music is built from 4- and 8-bar phrases and its sections are told
//! apart mostly by the low end: the kick and bass are in for a drop and out
//! for a breakdown. So the track is cut into bars using the beat grid, each
//! bar gets its average band energy from the waveform, bars are grouped into
//! 4-bar blocks aligned to the 8-bar phrase grid, and every change between
//! "bass in" and "bass out" becomes a candidate point.

/// What a suggested cue marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// First downbeat: where to start the mix.
    MixIn,
    /// Bass and kick come (back) in.
    Drop,
    /// Bass and kick drop out.
    Break,
    /// Energy rises before a drop.
    Build,
    /// A new section with more energy (vocal, lead, percussion comes in).
    Up,
    /// A new section with less energy.
    Down,
    /// A DJ cue point with no clear energy change (often a vocal entry).
    Cue,
    /// Last section winds down.
    Outro,
    /// Last full phrase point before the music ends.
    MixOut,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::MixIn => "Mix in",
            Kind::Drop => "Drop",
            Kind::Break => "Breakdown",
            Kind::Build => "Build",
            Kind::Up => "Up",
            Kind::Down => "Down",
            Kind::Cue => "Cue",
            Kind::Outro => "Outro",
            Kind::MixOut => "Mix out",
        }
    }

    /// rekordbox hot cue colour code used for this kind.
    pub fn color_code(self) -> u8 {
        match self {
            Kind::MixIn => 0x16,  // green
            Kind::Drop => 0x2a,   // red
            Kind::Break => 0x01,  // blue
            Kind::Build => 0x22,  // orange
            Kind::Up => 0x1a,     // yellow-green
            Kind::Down => 0x09,   // cyan
            Kind::Cue => 0x31,    // magenta
            Kind::Outro => 0x3c,  // purple
            Kind::MixOut => 0x2d, // pink
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub kind: Kind,
    /// Placed by the CUE-DETR model (trained on professional DJs' cues)
    /// rather than by the energy analysis alone.
    pub ai: bool,
    pub time_ms: u32,
    /// Bar number from the first downbeat, starting at 1.
    pub bar: usize,
    /// e.g. "Drop 2".
    pub label: String,
    /// 0..1, how clear the change in the music is.
    pub confidence: f32,
}

/// One waveform column: low, mid and high band energy.
#[derive(Debug, Clone, Copy, Default)]
pub struct Bands {
    pub low: f32,
    pub mid: f32,
    pub high: f32,
}

pub struct Input<'a> {
    /// Beat grid: (time in ms, position in the bar, 1 = downbeat).
    pub beats: &'a [(u32, u16)],
    /// Waveform columns.
    pub columns: &'a [Bands],
    /// Columns per second (150 for rekordbox scroll waveforms).
    pub rate: f32,
    pub bpm: f32,
}

/// Decode rekordbox 3-band scroll data (PWV7: mid, high, low per column).
pub fn bands_from_three_band(data: &[u8]) -> Vec<Bands> {
    data.chunks_exact(3)
        .map(|c| Bands {
            low: c[2] as f32,
            mid: c[0] as f32,
            high: c[1] as f32,
        })
        .collect()
}

/// Decode a colour scroll waveform (PWV5) into rough bands: red ≈ low,
/// green ≈ mid, blue ≈ high, scaled by height.
pub fn bands_from_color(data: &[u8]) -> Vec<Bands> {
    data.chunks_exact(2)
        .map(|c| {
            let w = u16::from_be_bytes([c[0], c[1]]);
            let h = ((w >> 2) & 31) as f32;
            Bands {
                low: h * ((w >> 13) & 7) as f32,
                mid: h * ((w >> 10) & 7) as f32,
                high: h * ((w >> 7) & 7) as f32,
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
struct Bar {
    start_ms: u32,
    low: f32,
    mid: f32,
    high: f32,
}

fn bars(input: &Input) -> Vec<Bar> {
    let mut starts: Vec<u32> = input
        .beats
        .iter()
        .filter(|b| b.1 == 1)
        .map(|b| b.0)
        .collect();
    if starts.len() < 4 {
        // No usable bar information: every 4th beat, or from the tempo.
        starts = if input.beats.len() >= 16 {
            input.beats.iter().step_by(4).map(|b| b.0).collect()
        } else {
            let bar_ms = 4.0 * 60000.0 / input.bpm.max(1.0);
            let len_ms = input.columns.len() as f32 / input.rate * 1000.0;
            (0..(len_ms / bar_ms) as usize)
                .map(|i| (i as f32 * bar_ms) as u32)
                .collect()
        };
    }
    let col = |ms: u32| ((ms as f32 / 1000.0) * input.rate) as usize;
    let mut out = Vec::with_capacity(starts.len());
    for (i, &s) in starts.iter().enumerate() {
        let end = starts
            .get(i + 1)
            .copied()
            .unwrap_or(s + starts.get(1).map_or(2000, |b| b - starts[0]));
        let (a, b) = (col(s), col(end).min(input.columns.len()));
        if a >= b {
            continue;
        }
        let n = (b - a) as f32;
        let (mut low, mut mid, mut high) = (0.0, 0.0, 0.0);
        for c in &input.columns[a..b] {
            low += c.low;
            mid += c.mid;
            high += c.high;
        }
        out.push(Bar {
            start_ms: s,
            low: low / n,
            mid: mid / n,
            high: high / n,
        });
    }
    out
}

fn percentile(values: &mut [f32], p: f32) -> f32 {
    if values.is_empty() {
        return 1.0;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    values[((values.len() - 1) as f32 * p) as usize].max(1e-6)
}

const BLOCK: usize = 4;
const PHRASE: usize = 8;

/// Find the structural points of a track.
pub fn analyze(input: &Input) -> Vec<Suggestion> {
    let bars = bars(input);
    if bars.len() < 16 {
        return bars
            .first()
            .map(|b| {
                vec![Suggestion {
                    ai: false,
                    kind: Kind::MixIn,
                    time_ms: b.start_ms,
                    bar: 1,
                    label: "Mix in".into(),
                    confidence: 1.0,
                }]
            })
            .unwrap_or_default();
    }
    let norm = |f: fn(&Bar) -> f32| {
        let r = percentile(&mut bars.iter().map(f).collect::<Vec<_>>(), 0.9);
        bars.iter().map(|b| f(b) / r).collect::<Vec<f32>>()
    };
    let low = norm(|b| b.low);
    let mid = norm(|b| b.mid);
    let high = norm(|b| b.high);
    let total: Vec<f32> = (0..bars.len())
        .map(|i| (low[i] + mid[i] + high[i]) / 3.0)
        .collect();
    let n = bars.len();
    let mean = |v: &[f32], a: usize, b: usize| {
        let (a, b) = (a.min(n), b.min(n));
        if b <= a {
            0.0
        } else {
            v[a..b].iter().sum::<f32>() / (b - a) as f32
        }
    };

    // How much the music changes at bar `b`: band differences of the 4 bars
    // after against the 4 before, the low end weighted most.
    let novelty = |b: usize| -> (f32, f32, f32) {
        let w = BLOCK;
        let d = |v: &[f32]| mean(v, b, b + w) - mean(v, b.saturating_sub(w), b);
        let (dl, dm, dh) = (d(&low), d(&mid), d(&high));
        (
            dl.abs() + 0.6 * dm.abs() + 0.4 * dh.abs(),
            dl,
            (dl + dm + dh) / 3.0,
        )
    };

    // Align to the 8-bar phrase grid where changes are strongest.
    let offset = (0..PHRASE)
        .max_by(|&x, &y| {
            let score = |o: usize| {
                let mut s: f32 = (o..n)
                    .step_by(PHRASE)
                    .filter(|&b| b > 0)
                    .map(|b| novelty(b).0)
                    .sum();
                if o == 0 {
                    s *= 1.05;
                }
                s
            };
            score(x).partial_cmp(&score(y)).unwrap()
        })
        .unwrap_or(0);
    let on_phrase = |b: usize| b >= offset && (b - offset).is_multiple_of(PHRASE);

    // Candidates every 4 bars on that grid; phrase starts count a bit more.
    let first = offset % BLOCK;
    let mut cands: Vec<(usize, f32, f32, f32)> = (first.max(BLOCK.min(first + BLOCK))
        ..n.saturating_sub(2))
        .step_by(BLOCK)
        .filter(|&b| b >= 2)
        .map(|b| {
            let (nov, dl, dt) = novelty(b);
            (b, if on_phrase(b) { nov * 1.2 } else { nov }, dl, dt)
        })
        .collect();
    if first > 0 {
        let (nov, dl, dt) = novelty(first);
        cands.insert(0, (first, nov, dl, dt));
    }
    let mut sorted: Vec<f32> = cands.iter().map(|c| c.1).collect();
    let threshold = (0.5 * percentile(&mut sorted, 0.9)).max(0.16);

    // Keep the strongest change within each 8-bar neighbourhood.
    let mut kept: Vec<(usize, f32, f32, f32)> = Vec::new();
    for c in cands.iter().filter(|c| c.1 >= threshold) {
        let rivals = cands
            .iter()
            .filter(|o| o.0 != c.0 && o.0.abs_diff(c.0) < PHRASE && o.1 > c.1)
            .count();
        if rivals == 0 {
            kept.push(*c);
        }
    }

    let end_bar = {
        let mut e = n;
        while e > 1 && total[e - 1] < 0.12 {
            e -= 1;
        }
        e
    };
    let outro_from = (end_bar as f32 * 0.72) as usize;
    let bass_on = |a: usize, b: usize| mean(&low, a, b) > 0.55;

    let mut out = vec![Suggestion {
        ai: false,
        kind: Kind::MixIn,
        time_ms: bars[0].start_ms,
        bar: 1,
        label: "Mix in".into(),
        confidence: 1.0,
    }];
    let (mut drops, mut breaks) = (0, 0);
    for &(b, nov, _dl, dt) in &kept {
        if b >= end_bar {
            continue;
        }
        let before = bass_on(b.saturating_sub(BLOCK), b);
        let after = bass_on(b, b + BLOCK);
        let confidence = (nov / (2.0 * threshold)).min(1.0);
        let (kind, label) = match (before, after) {
            (false, true) => {
                drops += 1;
                (Kind::Drop, format!("Drop {drops}"))
            }
            (true, false) if b >= outro_from && !bass_on(b, end_bar) => {
                (Kind::Outro, "Outro".into())
            }
            // A real breakdown keeps the low end out for a whole phrase.
            (true, false) if mean(&low, b, b + PHRASE) <= 0.45 => {
                breaks += 1;
                (Kind::Break, format!("Breakdown {breaks}"))
            }
            _ if dt > 0.0 => (Kind::Up, "Up".into()),
            _ => (Kind::Down, "Down".into()),
        };
        out.push(Suggestion {
            ai: false,
            kind,
            time_ms: bars[b].start_ms,
            bar: b + 1,
            label,
            confidence,
        });
    }

    // Build-ups: the phrase before a drop when it climbs without the low end.
    let drops_at: Vec<(usize, String)> = out
        .iter()
        .filter(|s| s.kind == Kind::Drop)
        .map(|s| (s.bar - 1, s.label.replace("Drop", "Build")))
        .collect();
    for (d, label) in drops_at {
        if d < PHRASE {
            continue;
        }
        let b = d - PHRASE;
        let rise = mean(&total, b + BLOCK, d) - mean(&total, b, b + BLOCK);
        if rise > 0.05 && !bass_on(b, d) && !out.iter().any(|s| s.bar.abs_diff(b + 1) < BLOCK) {
            out.push(Suggestion {
                ai: false,
                kind: Kind::Build,
                time_ms: bars[b].start_ms,
                bar: b + 1,
                label,
                confidence: (rise / 0.2).clamp(0.3, 1.0),
            });
        }
    }

    let mix_out = place_mix_out(&out, &total, end_bar, &on_phrase);
    if let Some(m) = mix_out.filter(|&m| m > 0) {
        out.retain(|s| !(s.bar.abs_diff(m + 1) < BLOCK && matches!(s.kind, Kind::Up | Kind::Down)));
        out.push(Suggestion {
            ai: false,
            kind: Kind::MixOut,
            time_ms: bars[m].start_ms,
            bar: m + 1,
            label: "Mix out".into(),
            confidence: 0.8,
        });
    }
    out.sort_by_key(|s| s.time_ms);
    out
}

/// Where to mix out (0-based bar): where the outro starts, otherwise 32
/// bars before the music ends on the phrase grid — but never inside the
/// last drop. When the music calms down after it (a fifth below the drop
/// for a phrase), mix out there; when the drop runs to the end (short
/// edits), 16 bars before the end, so the drop plays out and a blend ends
/// with the track. `bar_energy` is the level of each bar (any scale).
pub fn place_mix_out(points: &[Suggestion], bar_energy: &[f32], end_bar: usize, on_phrase: &dyn Fn(usize) -> bool) -> Option<usize> {
    let mean = |a: usize, b: usize| {
        let (a, b) = (a.min(bar_energy.len()), b.min(bar_energy.len()));
        if b <= a { 0.0 } else { bar_energy[a..b].iter().sum::<f32>() / (b - a) as f32 }
    };
    let last_drop = points.iter().filter(|s| s.kind == Kind::Drop).map(|s| s.bar - 1).max().unwrap_or(0);
    let drop_level = mean(last_drop, last_drop + PHRASE);
    let calm = points
        .iter()
        .filter(|s| matches!(s.kind, Kind::Down | Kind::Break))
        .map(|s| s.bar - 1)
        .filter(|&b| b >= last_drop + PHRASE && b + PHRASE <= end_bar)
        .filter(|&b| mean(b, b + PHRASE) < 0.8 * drop_level)
        .min();
    match points.iter().find(|s| s.kind == Kind::Outro) {
        Some(o) => Some(o.bar - 1),
        None if end_bar > 24 => {
            let mut m = end_bar.saturating_sub(32).max(last_drop + PHRASE).min(end_bar - PHRASE);
            while m > 0 && !on_phrase(m) {
                m -= 1;
            }
            if last_drop > 0 {
                match calm {
                    Some(c) if m < c => m = c,
                    Some(_) => {}
                    None => {
                        m = end_bar.saturating_sub(16).max(last_drop + PHRASE);
                        while m > last_drop + PHRASE && !on_phrase(m) {
                            m -= 1;
                        }
                    }
                }
            }
            Some(m)
        }
        None => None,
    }
}

/// Name of a CUE-DETR cache file: FNV-1a of source, path and size.
pub fn ai_cache_key(source: &str, file_path: &str, size: u64) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in format!("{source}|{file_path}|{size}").bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// A cue candidate from CUE-DETR.
#[derive(Debug, Clone, Copy)]
pub struct AiCandidate {
    pub time_ms: u32,
    /// 0..1.
    pub score: f32,
}

/// Default CUE-DETR score threshold. On a DJ's own 213 hot cues 0.75 gave
/// the best balance of covered cues and extra points (`rbx smart-cue
/// --eval --detr`); the reference script uses 0.9.
pub const AI_THRESHOLD: f32 = 0.75;

/// Combine CUE-DETR's positions with the energy analysis: the model decides
/// *where* a DJ would put cues, the energy analysis says *what* they are.
/// Points are snapped to the nearest downbeat and named after a structural
/// change within a bar (Drop, Breakdown, Mix out …) or the energy direction.
pub fn with_ai(
    input: &Input,
    structure: &[Suggestion],
    ai: &[AiCandidate],
    threshold: f32,
) -> Vec<Suggestion> {
    let bar_ms = (4.0 * 60000.0 / input.bpm.max(1.0)) as u32;
    let downbeats: Vec<u32> = input
        .beats
        .iter()
        .filter(|b| b.1 == 1)
        .map(|b| b.0)
        .collect();
    let snap = |t: u32| -> u32 {
        downbeats
            .iter()
            .copied()
            .min_by_key(|d| d.abs_diff(t))
            .filter(|d| d.abs_diff(t) <= bar_ms / 2)
            .unwrap_or(t)
    };
    let bar_of = |t: u32| downbeats.iter().take_while(|&&d| d <= t + 5).count().max(1);
    // Mean of all bands over [a, b) ms.
    let energy = |a: u32, b: u32| -> f32 {
        let col = |ms: u32| ((ms as f32 / 1000.0) * input.rate) as usize;
        let (a, b) = (
            col(a).min(input.columns.len()),
            col(b).min(input.columns.len()),
        );
        if b <= a {
            return 0.0;
        }
        input.columns[a..b]
            .iter()
            .map(|c| c.low + c.mid + c.high)
            .sum::<f32>()
            / (b - a) as f32
    };
    let low = |a: u32, b: u32| -> f32 {
        let col = |ms: u32| ((ms as f32 / 1000.0) * input.rate) as usize;
        let (a, b) = (
            col(a).min(input.columns.len()),
            col(b).min(input.columns.len()),
        );
        if b <= a {
            return 0.0;
        }
        input.columns[a..b].iter().map(|c| c.low).sum::<f32>() / (b - a) as f32
    };

    let mut strong: Vec<AiCandidate> = ai
        .iter()
        .copied()
        .filter(|c| c.score >= threshold)
        .collect();
    strong.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
    let mut picked: Vec<AiCandidate> = Vec::new();
    for c in strong {
        let t = snap(c.time_ms);
        if !picked.iter().any(|p| p.time_ms.abs_diff(t) < bar_ms) {
            picked.push(AiCandidate {
                time_ms: t,
                score: c.score,
            });
        }
    }
    if picked.is_empty() {
        return structure.to_vec();
    }
    // The model often marks two neighbouring bars for one change (the last
    // bar of a phrase and the phrase start). One change is one cue point:
    // the pick on the structural point's bar when there is one, else the
    // stronger. A lone pick stays where the model put it: moving it onto
    // the structure's bar missed more of a DJ's own cues.
    let gap = bar_ms * 3 / 2;
    let on_point = |t: u32| structure.iter().find(|s| s.time_ms.abs_diff(t) < bar_ms / 2).map(|s| s.time_ms);
    picked.sort_by(|a, b| {
        let on = |c: &AiCandidate| on_point(c.time_ms).is_some();
        on(b).cmp(&on(a)).then(b.score.total_cmp(&a.score))
    });
    let mut kept: Vec<AiCandidate> = Vec::new();
    for c in picked {
        // Two different structural points may well be neighbours.
        let same_change = |k: &AiCandidate| {
            k.time_ms.abs_diff(c.time_ms) < gap && !matches!((on_point(k.time_ms), on_point(c.time_ms)), (Some(a), Some(b)) if a != b)
        };
        if !kept.iter().any(same_change) {
            kept.push(c);
        }
    }
    let mut picked = kept;
    picked.sort_by_key(|c| c.time_ms);

    let window = 4 * bar_ms;
    let mut out: Vec<Suggestion> = Vec::new();
    let first = downbeats.first().copied().unwrap_or(0);
    for (i, c) in picked.iter().enumerate() {
        let near = structure
            .iter()
            .filter(|s| s.time_ms.abs_diff(c.time_ms) <= gap)
            .min_by_key(|s| s.time_ms.abs_diff(c.time_ms));
        let (kind, label) = match near {
            Some(s) => (s.kind, s.label.clone()),
            None if i == 0 && c.time_ms <= first + 2 * bar_ms => {
                (Kind::MixIn, "Mix in".to_string())
            }
            None => {
                let before = energy(c.time_ms.saturating_sub(window), c.time_ms);
                let after = energy(c.time_ms, c.time_ms + window);
                let (lb, la) = (
                    low(c.time_ms.saturating_sub(window), c.time_ms),
                    low(c.time_ms, c.time_ms + window),
                );
                if la > lb * 1.6 && la > 30.0 {
                    (Kind::Drop, "Drop".into())
                } else if lb > la * 1.6 && lb > 30.0 {
                    (Kind::Break, "Breakdown".into())
                } else if after > before * 1.12 {
                    (Kind::Up, "Up".into())
                } else if before > after * 1.12 {
                    (Kind::Down, "Down".into())
                } else {
                    (Kind::Cue, "Cue".into())
                }
            }
        };
        out.push(Suggestion {
            ai: true,
            kind,
            time_ms: c.time_ms,
            bar: bar_of(c.time_ms),
            label,
            confidence: c.score,
        });
    }
    // Keep the start and the mix-out point even if the model skipped them.
    for s in structure
        .iter()
        .filter(|s| matches!(s.kind, Kind::MixIn | Kind::MixOut))
    {
        if !out
            .iter()
            .any(|o| o.time_ms.abs_diff(s.time_ms) < 2 * bar_ms)
        {
            out.push(s.clone());
        }
    }
    // Structural points the model did not pick stay available, unticked.
    for s in structure {
        let taken = |o: &Suggestion| {
            let d = o.time_ms.abs_diff(s.time_ms);
            d < bar_ms / 2 || (d < gap && on_point(o.time_ms).is_none())
        };
        if !out.iter().any(taken) {
            out.push(s.clone());
        }
    }
    out.sort_by_key(|s| s.time_ms);
    // Number drops and breakdowns in time order.
    let (mut d, mut b) = (0, 0);
    for s in &mut out {
        match s.kind {
            Kind::Drop => {
                d += 1;
                s.label = format!("Drop {d}");
            }
            Kind::Break => {
                b += 1;
                s.label = format!("Breakdown {b}");
            }
            _ => {}
        }
    }
    out
}

/// The hot cue layout DJs expect on pads A–H, in time order:
/// Mix in, then each Breakdown → Drop pair, then Mix out. Build, Up, Down
/// and Outro stay as suggestions the DJ can add by hand. At most three
/// drops (with their breakdowns) are kept, the clearest first.
pub fn hot_cue_plan(s: &[Suggestion]) -> Vec<Suggestion> {
    if s.iter().any(|x| x.ai) {
        // The model's points are where DJs put cues: take them (plus the
        // start and the mix-out point), strongest first if more than 8.
        let mut picked: Vec<Suggestion> = s
            .iter()
            .filter(|x| x.ai || matches!(x.kind, Kind::MixIn | Kind::MixOut))
            .cloned()
            .collect();
        while picked.len() > 8 {
            let (i, _) = picked
                .iter()
                .enumerate()
                .filter(|(_, x)| !matches!(x.kind, Kind::MixIn | Kind::MixOut))
                .min_by(|a, b| a.1.confidence.partial_cmp(&b.1.confidence).unwrap())
                .unwrap();
            picked.remove(i);
        }
        return picked;
    }
    let mut drops: Vec<&Suggestion> = s.iter().filter(|x| x.kind == Kind::Drop).collect();
    drops.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap());
    drops.truncate(3);
    let mut picked: Vec<Suggestion> = Vec::new();
    if let Some(m) = s.iter().find(|x| x.kind == Kind::MixIn) {
        picked.push(m.clone());
    }
    for d in &drops {
        // The breakdown leading into this drop.
        if let Some(b) = s
            .iter()
            .filter(|x| x.kind == Kind::Break && x.time_ms < d.time_ms)
            .max_by_key(|x| x.time_ms)
            && !picked.iter().any(|p| p.time_ms == b.time_ms)
        {
            picked.push(b.clone());
        }
        picked.push((*d).clone());
    }
    if let Some(m) = s.iter().find(|x| x.kind == Kind::MixOut) {
        picked.push(m.clone());
    }
    picked.sort_by_key(|x| x.time_ms);
    picked.dedup_by_key(|x| x.time_ms);
    picked.truncate(8);
    // Renumber so the pads read Drop 1, Drop 2 … in order.
    let (mut d, mut b) = (0, 0);
    for p in &mut picked {
        match p.kind {
            Kind::Drop => {
                d += 1;
                p.label = format!("Drop {d}");
            }
            Kind::Break => {
                b += 1;
                p.label = format!("Breakdown {b}");
            }
            _ => {}
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 128 BPM, 4/4, sections given as (bars, bass on?).
    fn track(sections: &[(usize, bool)]) -> (Vec<(u32, u16)>, Vec<Bands>) {
        let beat_ms = 60000.0 / 128.0;
        let total_bars: usize = sections.iter().map(|s| s.0).sum();
        let beats: Vec<(u32, u16)> = (0..total_bars * 4)
            .map(|i| ((i as f32 * beat_ms) as u32, (i % 4 + 1) as u16))
            .collect();
        let mut cols = Vec::new();
        for &(n, on) in sections {
            let len = (n as f32 * 4.0 * beat_ms / 1000.0 * 150.0) as usize;
            for _ in 0..len {
                cols.push(Bands {
                    low: if on { 200.0 } else { 15.0 },
                    mid: 90.0,
                    high: 60.0,
                });
            }
        }
        (beats, cols)
    }

    #[test]
    fn finds_drops_breaks_and_outro() {
        let (beats, cols) = track(&[
            (16, false),
            (32, true),
            (16, false),
            (32, true),
            (16, false),
        ]);
        let s = analyze(&Input {
            beats: &beats,
            columns: &cols,
            rate: 150.0,
            bpm: 128.0,
        });
        let kinds: Vec<(Kind, usize)> = s.iter().map(|x| (x.kind, x.bar)).collect();
        assert!(kinds.contains(&(Kind::MixIn, 1)), "{kinds:?}");
        assert!(kinds.contains(&(Kind::Drop, 17)), "{kinds:?}");
        assert!(kinds.contains(&(Kind::Break, 49)), "{kinds:?}");
        assert!(kinds.contains(&(Kind::Drop, 65)), "{kinds:?}");
        assert!(kinds.contains(&(Kind::Outro, 97)), "{kinds:?}");
        let plan = hot_cue_plan(&s);
        assert!(plan.len() <= 8);
    }

    /// 128 BPM, sections given as (bars, low, mid, high).
    fn track_levels(sections: &[(usize, f32, f32, f32)]) -> (Vec<(u32, u16)>, Vec<Bands>) {
        let beat_ms = 60000.0 / 128.0;
        let total_bars: usize = sections.iter().map(|s| s.0).sum();
        let beats = (0..total_bars * 4).map(|i| ((i as f32 * beat_ms) as u32, (i % 4 + 1) as u16)).collect();
        let mut cols = Vec::new();
        for &(n, low, mid, high) in sections {
            let len = (n as f32 * 4.0 * beat_ms / 1000.0 * 150.0) as usize;
            cols.extend(std::iter::repeat_n(Bands { low, mid, high }, len));
        }
        (beats, cols)
    }

    #[test]
    fn mix_out_waits_for_the_last_drop_to_end() {
        // A short edit: intro, groove, break, the main drop (bars 41–68),
        // then a calmer last part with the bass still on — no outro.
        let (beats, cols) = track_levels(&[
            (16, 15.0, 90.0, 60.0),
            (16, 200.0, 90.0, 60.0),
            (8, 15.0, 90.0, 60.0),
            (28, 200.0, 150.0, 130.0),
            (16, 160.0, 45.0, 25.0),
        ]);
        let s = analyze(&Input { beats: &beats, columns: &cols, rate: 150.0, bpm: 128.0 });
        let kinds: Vec<(Kind, usize)> = s.iter().map(|x| (x.kind, x.bar)).collect();
        assert!(kinds.contains(&(Kind::Drop, 41)), "{kinds:?}");
        let out = s.iter().find(|x| x.kind == Kind::MixOut).expect("mix out").bar;
        assert_eq!(out, 69, "mix out where the drop ends, not inside it: {kinds:?}");
    }

    #[test]
    fn mix_out_lets_a_drop_that_runs_to_the_end_play_out() {
        // The main drop (bar 41) goes on to the end of the edit at bar 80.
        let (beats, cols) = track_levels(&[
            (16, 15.0, 90.0, 60.0),
            (16, 200.0, 90.0, 60.0),
            (8, 15.0, 90.0, 60.0),
            (40, 200.0, 150.0, 130.0),
        ]);
        let s = analyze(&Input { beats: &beats, columns: &cols, rate: 150.0, bpm: 128.0 });
        let out = s.iter().find(|x| x.kind == Kind::MixOut).expect("mix out").bar;
        assert_eq!(out, 65, "16 bars before the end: {s:?}");
    }

    #[test]
    fn ai_cache_key_is_stable() {
        assert_eq!(ai_cache_key("library", "/a/b.mp3", 123), "fa78da7225ad6815");
    }

    fn point(kind: Kind, bar: usize) -> Suggestion {
        Suggestion { kind, ai: false, time_ms: 0, bar, label: String::new(), confidence: 1.0 }
    }

    #[test]
    fn place_mix_out_rules() {
        let phrase = |b: usize| b % 8 == 0;
        // Outro wins.
        let p = [point(Kind::Drop, 41), point(Kind::Outro, 73)];
        assert_eq!(place_mix_out(&p, &[1.0; 84], 84, &phrase), Some(72));
        // Calm part after the last drop (0-based bar 68).
        let mut energy = vec![1.0; 84];
        energy[68..].fill(0.4);
        let p = [point(Kind::Drop, 41), point(Kind::Down, 69)];
        assert_eq!(place_mix_out(&p, &energy, 84, &phrase), Some(68));
        // The drop runs to the end: 16 bars before it, on a phrase.
        let p = [point(Kind::Drop, 41)];
        assert_eq!(place_mix_out(&p, &[1.0; 80], 80, &phrase), Some(64));
        // Too short for a mix out.
        assert_eq!(place_mix_out(&[], &[1.0; 20], 20, &phrase), None);
    }

    /// AI picks (bar, score) merged with structural points (kind, bar) on a
    /// steady 128 BPM track of 96 bars.
    fn merged(ai: &[(usize, f32)], structure: &[(Kind, usize)]) -> Vec<Suggestion> {
        let (beats, cols) = track(&[(96, true)]);
        let bar_ms = |bar: usize| beats[(bar - 1) * 4].0;
        let input = Input { beats: &beats, columns: &cols, rate: 150.0, bpm: 128.0 };
        let structure: Vec<Suggestion> = structure.iter().map(|&(k, bar)| Suggestion { time_ms: bar_ms(bar), ..point(k, bar) }).collect();
        let ai: Vec<AiCandidate> = ai.iter().map(|&(bar, score)| AiCandidate { time_ms: bar_ms(bar) + 20, score }).collect();
        with_ai(&input, &structure, &ai, AI_THRESHOLD)
    }

    #[test]
    fn one_drop_is_not_two_cue_points() {
        // CUE-DETR marks the last bar of the phrase (stronger) and the drop.
        let s = merged(&[(44, 0.99), (45, 0.90)], &[(Kind::MixIn, 1), (Kind::Drop, 45)]);
        let drops: Vec<(usize, &str)> = s.iter().filter(|x| x.kind == Kind::Drop).map(|x| (x.bar, x.label.as_str())).collect();
        assert_eq!(drops, vec![(45, "Drop 1")], "{s:?}");
        assert!(s.iter().any(|x| x.bar == 45 && x.ai));
        assert!(!s.iter().any(|x| x.bar == 44), "{s:?}");
    }

    #[test]
    fn a_pick_one_bar_off_does_not_leave_the_structural_point_beside_it() {
        let s = merged(&[(44, 0.99)], &[(Kind::MixIn, 1), (Kind::Drop, 45)]);
        assert_eq!(s.iter().filter(|x| x.kind == Kind::Drop).count(), 1, "{s:?}");
    }

    #[test]
    fn neighbouring_picks_without_structure_keep_the_stronger() {
        let s = merged(&[(20, 0.80), (21, 0.95), (30, 0.9)], &[(Kind::MixIn, 1)]);
        let bars: Vec<usize> = s.iter().map(|x| x.bar).collect();
        assert_eq!(bars, vec![1, 21, 30], "{s:?}");
        // Two real changes a bar apart both stay.
        let s = merged(&[(1, 0.9), (2, 0.9)], &[(Kind::MixIn, 1), (Kind::Drop, 2)]);
        assert_eq!(s.iter().map(|x| (x.kind, x.bar)).collect::<Vec<_>>(), vec![(Kind::MixIn, 1), (Kind::Drop, 2)]);
    }

    #[test]
    fn short_blips_are_ignored() {
        // A 4-bar bass dropout inside a drop is not a breakdown.
        let (beats, cols) = track(&[(16, false), (24, true), (4, false), (36, true), (16, false)]);
        let s = analyze(&Input {
            beats: &beats,
            columns: &cols,
            rate: 150.0,
            bpm: 128.0,
        });
        assert_eq!(
            s.iter().filter(|x| x.kind == Kind::Break).count(),
            0,
            "{s:?}"
        );
    }
}
