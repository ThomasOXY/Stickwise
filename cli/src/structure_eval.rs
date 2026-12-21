//! `rbx structure-eval`: how well each way of finding a track's structure
//! lands on the DJ's own hot cues in a Stickwise library.
//!
//! Variants: W (Smart Cue on the ANLZ waveform), A (structure from the
//! decoded audio), and each merged with CUE-DETR results (`--detr`, JSON
//! lines from `sidecar/cue_detr.py`). Run it on a **copy** of the library
//! file: opening it migrates the schema.

use std::collections::HashMap;
use std::path::Path;

use analysis::smart_cue::{AI_THRESHOLD, AiCandidate, Input, Kind, Suggestion, analyze, bands_from_color, bands_from_three_band, with_ai};
use anyhow::Result;
use pioneer_formats::anlz::{AnlzFile, tag};

#[derive(Default, Clone, Copy)]
struct Score {
    tracks: usize,
    cues: usize,
    hit_bar: usize,
    hit_beat: usize,
    sugg: usize,
    sugg_on_cue: usize,
    mix_out_in_drop: usize,
}

impl Score {
    fn add(&mut self, s: &[Suggestion], user: &[u32], bar_ms: u32) {
        let beat_ms = bar_ms / 4;
        self.tracks += 1;
        self.cues += user.len();
        self.hit_bar += user.iter().filter(|&&u| s.iter().any(|x| x.time_ms.abs_diff(u) <= bar_ms)).count();
        self.hit_beat += user.iter().filter(|&&u| s.iter().any(|x| x.time_ms.abs_diff(u) <= beat_ms / 2)).count();
        self.sugg += s.len();
        self.sugg_on_cue += s.iter().filter(|x| user.iter().any(|&u| x.time_ms.abs_diff(u) <= bar_ms)).count();
        if mix_out_in_drop(s) {
            self.mix_out_in_drop += 1;
        }
    }

    fn line(&self, name: &str) -> String {
        let pct = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
        format!(
            "{name:<6} {:>3} tracks  cues ±1 bar {:>5.1} %  ±1 beat {:>5.1} %  suggestions on a cue {:>5.1} % ({} of {})  mix out in a drop: {}",
            self.tracks,
            pct(self.hit_bar, self.cues),
            pct(self.hit_beat, self.cues),
            pct(self.sugg_on_cue, self.sugg),
            self.sugg_on_cue,
            self.sugg,
            self.mix_out_in_drop
        )
    }
}

/// Mix out within 16 bars after a drop with no breakdown, outro or calmer
/// part between them (by the variant's own points).
fn mix_out_in_drop(s: &[Suggestion]) -> bool {
    let Some(m) = s.iter().find(|x| x.kind == Kind::MixOut) else { return false };
    let before = s.iter().filter(|x| x.bar < m.bar && !matches!(x.kind, Kind::Up | Kind::MixIn | Kind::Cue)).max_by_key(|x| x.bar);
    before.is_some_and(|x| x.kind == Kind::Drop && m.bar - x.bar < 16)
}

fn read(path: &Path) -> Option<AnlzFile> {
    AnlzFile::parse(&std::fs::read(path).ok()?).ok()
}

pub fn run(db: &Path, split: &str, detr: Option<&Path>, only: Option<i64>) -> Result<()> {
    let lib = library::Library::open(db)?;
    let mut ai: HashMap<String, Vec<AiCandidate>> = HashMap::new();
    if let Some(p) = detr {
        for line in std::fs::read_to_string(p)?.lines() {
            let v: serde_json::Value = serde_json::from_str(line)?;
            if let (Some(path), Some(c)) = (v["path"].as_str(), v["candidates"].as_array()) {
                ai.insert(
                    path.to_string(),
                    c.iter().map(|x| AiCandidate { time_ms: (x["time"].as_f64().unwrap_or(0.0) * 1000.0) as u32, score: x["score"].as_f64().unwrap_or(0.0) as f32 }).collect(),
                );
            }
        }
    }
    let (mut w, mut a, mut wa, mut aa) = (Score::default(), Score::default(), Score::default(), Score::default());
    // DJ cues on a downbeat at all (±½ beat): what any bar-start point can reach at most.
    let (mut on_downbeat, mut on_beat, mut all_cues) = (0, 0, 0);
    for t in lib.tracks()? {
        if only.is_some_and(|id| id != t.id) || (split == "even" && t.id % 2 != 0) || (split == "odd" && t.id % 2 == 0) {
            continue;
        }
        let user: Vec<u32> = lib.cues(t.id)?.iter().filter(|c| c.slot > 0 && c.comment.is_empty()).map(|c| c.time_ms).collect();
        if user.is_empty() || t.anlz.is_empty() {
            continue;
        }
        let dat_path = Path::new(&t.anlz);
        let Some(dat) = read(dat_path) else { continue };
        let columns = match (read(&dat_path.with_extension("2EX")), read(&dat_path.with_extension("EXT"))) {
            (Some(f), _) if f.section(tag::WAVE_3BAND_SCROLL).is_some() => bands_from_three_band(&f.section(tag::WAVE_3BAND_SCROLL).unwrap().body),
            (_, Some(f)) if f.section(tag::WAVE_COLOR_SCROLL).is_some() => bands_from_color(&f.section(tag::WAVE_COLOR_SCROLL).unwrap().body),
            _ => continue,
        };
        let beats: Vec<(u32, u16)> = match lib.grid(t.id)? {
            Some((bpm, anchor_ms)) => analysis::grid::Grid { bpm, anchor_ms }.beats(t.duration * 1000.0),
            None => dat.beat_grid().and_then(|g| g.ok()).map(|g| g.beats.iter().map(|b| (b.time_ms, b.beat_number)).collect()).unwrap_or_default(),
        };
        if beats.is_empty() {
            continue;
        }
        let input = Input { beats: &beats, columns: &columns, rate: 150.0, bpm: t.bpm as f32 };
        let bar_ms = (4.0 * 60000.0 / t.bpm.max(1.0)) as u32;
        all_cues += user.len();
        on_downbeat += user.iter().filter(|&&u| beats.iter().any(|b| b.1 == 1 && b.0.abs_diff(u) <= bar_ms / 8)).count();
        on_beat += user.iter().filter(|&&u| beats.iter().any(|b| b.0.abs_diff(u) <= bar_ms / 8)).count();
        let ws = analyze(&input);
        let audio = match analyzer::decode::decode(Path::new(&t.path)) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("#{} {}: {e}", t.id, t.title);
                continue;
            }
        };
        let feats = analyzer::features::beat_features(&audio.samples, audio.rate, &beats);
        drop(audio);
        let as_ = analysis::structure::analyze(&feats, t.bpm as f32);
        if std::env::var_os("RBX_OFFSETS").is_some() {
            // Signed offset (beats) of the nearest point to each DJ cue within a bar.
            for (name, pts) in [("W", &ws), ("A", &as_)] {
                for &u in &user {
                    if let Some(x) = pts.iter().min_by_key(|x| x.time_ms.abs_diff(u)).filter(|x| x.time_ms.abs_diff(u) <= bar_ms) {
                        let off = (x.time_ms as f64 - u as f64) / (bar_ms as f64 / 4.0);
                        eprintln!("OFF {name} {:+.0} {:?}", off, x.kind);
                    }
                }
            }
        }
        w.add(&ws, &user, bar_ms);
        a.add(&as_, &user, bar_ms);
        if let Some(c) = ai.get(&t.path) {
            wa.add(&with_ai(&input, &ws, c, AI_THRESHOLD), &user, bar_ms);
            aa.add(&with_ai(&input, &as_, c, AI_THRESHOLD), &user, bar_ms);
        }
        if only.is_some() {
            let show = |name: &str, s: &[Suggestion]| {
                println!("  {name}: {}", s.iter().map(|x| format!("{:?}@{}", x.kind, x.bar)).collect::<Vec<_>>().join(" "));
            };
            println!("#{} {} — {:.0} BPM", t.id, t.title, t.bpm);
            show("W", &ws);
            show("A", &as_);
            if let Some(c) = ai.get(&t.path) {
                show("A+AI", &with_ai(&input, &as_, c, AI_THRESHOLD));
            }
            let first = beats.iter().find(|b| b.1 == 1).map(|b| b.0).unwrap_or(0);
            let mut u = user.clone();
            u.sort();
            println!("  DJ: {}", u.iter().map(|&m| format!("{:.1}", (m as f64 - first as f64) / bar_ms as f64 + 1.0)).collect::<Vec<_>>().join(" "));
        }
    }
    println!("split {split}");
    println!(
        "DJ cues on a downbeat (±½ beat): {on_downbeat}/{all_cues} ({:.1} %), on any beat: {on_beat}/{all_cues} ({:.1} %)",
        100.0 * on_downbeat as f64 / all_cues.max(1) as f64,
        100.0 * on_beat as f64 / all_cues.max(1) as f64
    );
    println!("{}", w.line("W"));
    println!("{}", a.line("A"));
    if wa.tracks > 0 {
        println!("{}", wa.line("W+AI"));
        println!("{}", aa.line("A+AI"));
    }
    Ok(())
}
