//! Track structure from the decoded audio, cached per track and computed
//! in the background, so Smart Cue, the Set Planner and Set Mix place their
//! cue points on the right bar.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use analysis::smart_cue::{AI_THRESHOLD, AiCandidate, Input, Kind, Suggestion, bands_from_color, bands_from_three_band, with_ai};
use pioneer_formats::anlz::tag;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{read_anlz, sibling};
use crate::library_cmds::{edited_beats, lib};
use crate::sidecar::Sidecar;

/// Changes when the analysis changes: older files are computed again.
pub const STRUCTURE_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionRecord {
    pub kind: String,
    pub time_ms: u32,
    pub bar: usize,
    pub label: String,
    pub confidence: f32,
}

const KINDS: [(Kind, &str); 9] = [
    (Kind::MixIn, "mix-in"),
    (Kind::Drop, "drop"),
    (Kind::Break, "break"),
    (Kind::Build, "build"),
    (Kind::Up, "up"),
    (Kind::Down, "down"),
    (Kind::Cue, "cue"),
    (Kind::Outro, "outro"),
    (Kind::MixOut, "mix-out"),
];

impl From<&Suggestion> for SuggestionRecord {
    fn from(s: &Suggestion) -> Self {
        let kind = KINDS.iter().find(|k| k.0 == s.kind).map_or("cue", |k| k.1).to_string();
        SuggestionRecord { kind, time_ms: s.time_ms, bar: s.bar, label: s.label.clone(), confidence: s.confidence }
    }
}

impl SuggestionRecord {
    pub fn to_suggestion(&self) -> Option<Suggestion> {
        let kind = KINDS.iter().find(|k| k.1 == self.kind)?.0;
        Some(Suggestion { kind, ai: false, time_ms: self.time_ms, bar: self.bar, label: self.label.clone(), confidence: self.confidence })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructureFile {
    pub version: u32,
    pub key: String,
    pub suggestions: Vec<SuggestionRecord>,
    /// Beats bar 1 probably sits too early (a suggestion for the DJ).
    pub downbeat_shift: Option<u8>,
    /// rekordbox's grid does not fit this file (another version of the track).
    pub mismatch: bool,
}

/// Cache key: the file (path, size, modified), the analysis version and the grid.
pub fn structure_key(t: &library::Track, beats: &[(u32, u16)]) -> String {
    let meta = std::fs::metadata(&t.path).ok();
    let size = meta.as_ref().map_or(0, |m| m.len());
    let mtime = meta.and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let (first, last) = (beats.first().copied().unwrap_or_default(), beats.last().copied().unwrap_or_default());
    analysis::smart_cue::ai_cache_key(
        "structure",
        &format!("{}|{mtime}|{STRUCTURE_VERSION}|{}|{}:{}|{}:{}", t.path, beats.len(), first.0, first.1, last.0, last.1),
        size,
    )
}

/// Analyse one track's audio on `beats` (`anlz_last_beat`: where rekordbox's
/// grid ends, to tell a grid of another version of the file).
pub fn analyse(t: &library::Track, beats: &[(u32, u16)], anlz_last_beat: Option<u32>) -> Result<StructureFile, String> {
    let audio = analyzer::decode::decode(Path::new(&t.path)).map_err(|e| e.to_string())?;
    let duration = audio.duration();
    let feats = analyzer::features::beat_features(&audio.samples, audio.rate, beats);
    drop(audio);
    let suggestions = analysis::structure::analyze(&feats, t.bpm as f32).iter().map(SuggestionRecord::from).collect();
    Ok(StructureFile {
        version: STRUCTURE_VERSION,
        key: structure_key(t, beats),
        suggestions,
        downbeat_shift: analysis::structure::downbeat_shift(&feats).map(|s| s.0),
        mismatch: anlz_last_beat.is_some_and(|l| (l as f64 / 1000.0 - duration).abs() > 8.0),
    })
}

pub fn store(dir: &Path, f: &StructureFile) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{}.json", f.key)), serde_json::to_vec(f).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// The stored analysis of `t`, if it is for this file, grid and version.
pub fn cached(dir: &Path, t: &library::Track, beats: &[(u32, u16)]) -> Option<StructureFile> {
    let key = structure_key(t, beats);
    let f: StructureFile = serde_json::from_slice(&std::fs::read(dir.join(format!("{key}.json"))).ok()?).ok()?;
    (f.version == STRUCTURE_VERSION && f.key == key).then_some(f)
}

// ---------- in the app ----------

pub(crate) fn cache_dir(app: &AppHandle) -> PathBuf {
    app.path().app_data_dir().unwrap_or_default().join("structure")
}

/// The grid the cue points follow (the DJ's edit, else the analysis), and
/// where the analysis file's own grid ends.
pub(crate) fn track_beats(app: &AppHandle, t: &library::Track) -> (Vec<(u32, u16)>, Option<u32>) {
    let anlz: Vec<(u32, u16)> = if t.anlz.is_empty() {
        Vec::new()
    } else {
        read_anlz(Path::new(&t.anlz))
            .and_then(|f| f.beat_grid().and_then(|g| g.ok()))
            .map(|g| g.beats.iter().map(|b| (b.time_ms, b.beat_number)).collect())
            .unwrap_or_default()
    };
    let last = anlz.last().map(|b| b.0);
    (edited_beats(app, t).unwrap_or(anlz), last)
}

fn waveform_columns(dat: &Path) -> Option<Vec<analysis::smart_cue::Bands>> {
    read_anlz(&sibling(dat, "2EX"))
        .and_then(|f| f.section(tag::WAVE_3BAND_SCROLL).map(|s| bands_from_three_band(&s.body)))
        .or_else(|| read_anlz(&sibling(dat, "EXT")).and_then(|f| f.section(tag::WAVE_COLOR_SCROLL).map(|s| bands_from_color(&s.body))))
}

/// CUE-DETR decides where a DJ would put cues; the audio structure says
/// what they are (points snapped to the downbeat).
pub fn merge_ai(beats: &[(u32, u16)], columns: &[analysis::smart_cue::Bands], bpm: f32, structure: &[Suggestion], ai: &[AiCandidate]) -> Vec<Suggestion> {
    let input = Input { beats, columns, rate: 150.0, bpm };
    with_ai(&input, structure, ai, AI_THRESHOLD)
}

/// Cue points of a library track: the audio structure when it has been
/// computed (with CUE-DETR's positions when there are some), else today's
/// waveform analysis — and the track goes into the queue.
pub(crate) fn library_suggestions(app: &AppHandle, t: &library::Track) -> Option<Vec<Suggestion>> {
    let (beats, _) = track_beats(app, t);
    let ai_key = analysis::smart_cue::ai_cache_key("library", &t.path, std::fs::metadata(&t.path).map(|m| m.len()).unwrap_or(0));
    if !beats.is_empty()
        && let Some(f) = cached(&cache_dir(app), t, &beats)
    {
        let structure: Vec<Suggestion> = f.suggestions.iter().filter_map(SuggestionRecord::to_suggestion).collect();
        let ai = app.state::<Sidecar>().cached(&ai_key);
        let columns = (!t.anlz.is_empty()).then(|| waveform_columns(Path::new(&t.anlz))).flatten();
        return Some(match (ai, columns) {
            (Some(ai), Some(columns)) => {
                let cands: Vec<AiCandidate> = ai.candidates.iter().map(|c| AiCandidate { time_ms: (c.time * 1000.0) as u32, score: c.score as f32 }).collect();
                merge_ai(&beats, &columns, t.bpm as f32, &structure, &cands)
            }
            _ => structure,
        });
    }
    if !beats.is_empty() && Path::new(&t.path).is_file() {
        enqueue(app, &[t.id], false);
    }
    if t.anlz.is_empty() {
        return None;
    }
    crate::commands::suggestions_for(app, Path::new(&t.anlz), t.bpm as f32, &ai_key, edited_beats(app, t).as_deref())
}

/// The stored analysis of a library track (for the downbeat suggestion).
pub(crate) fn stored(app: &AppHandle, t: &library::Track) -> Option<StructureFile> {
    let (beats, _) = track_beats(app, t);
    cached(&cache_dir(app), t, &beats)
}

struct Job {
    id: u32,
    todo: VecDeque<i64>,
    ids: HashSet<i64>,
    ai: HashSet<i64>,
    done: usize,
    event: crate::dto::JobEvent,
}

/// The one background queue of structure analyses.
#[derive(Default)]
pub struct StructureQueue(Mutex<Option<Job>>);

/// Queue tracks (with CUE-DETR too when `ai` and it is installed); returns the job id.
pub(crate) fn enqueue(app: &AppHandle, ids: &[i64], ai: bool) -> u32 {
    let queue = app.state::<StructureQueue>();
    let mut q = queue.0.lock().unwrap();
    if let Some(job) = q.as_mut() {
        for &id in ids {
            if job.ids.insert(id) {
                job.todo.push_back(id);
                job.event.files_total += 1;
            }
            if ai {
                job.ai.insert(id);
            }
        }
        return job.id;
    }
    let (id, cancel) = app.state::<crate::jobs::Jobs>().start();
    let mut seen = HashSet::new();
    let todo: VecDeque<i64> = ids.iter().copied().filter(|i| seen.insert(*i)).collect();
    let event = crate::dto::JobEvent {
        id,
        label: i18n::t!("app.structure.label"),
        state: "running",
        files_total: todo.len(),
        bytes_total: todo.len() as u64,
        phase: "structure".into(),
        ..Default::default()
    };
    *q = Some(Job { id, ids: seen, ai: if ai { ids.iter().copied().collect() } else { HashSet::new() }, todo, done: 0, event });
    drop(q);
    let app = app.clone();
    std::thread::Builder::new().name("structure".into()).spawn(move || worker(app, cancel)).ok();
    id
}

fn worker(app: AppHandle, cancel: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    use std::sync::atomic::Ordering;
    let dir = cache_dir(&app);
    let mut errors: Vec<String> = Vec::new();
    let mut want_ai: Vec<library::Track> = Vec::new();
    loop {
        // Never under the Set Mix player: it would stutter.
        while crate::mix_cmds::is_playing() && !cancel.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(500));
        }
        let next = {
            let queue = app.state::<StructureQueue>();
            let mut q = queue.0.lock().unwrap();
            let job = q.as_mut().unwrap();
            if cancel.load(Ordering::Relaxed) {
                None
            } else {
                job.todo.pop_front().map(|id| (id, job.ai.contains(&id), job.event.clone()))
            }
        };
        let Some((id, ai, mut ev)) = next else { break };
        if let Ok(Some(t)) = lib(&app, |l| l.track(id)) {
            ev.current = t.title.clone();
            crate::library_cmds::emit_job(&app, &ev);
            let (beats, last) = track_beats(&app, &t);
            if !beats.is_empty() && cached(&dir, &t, &beats).is_none() {
                match analyse(&t, &beats, last).and_then(|f| store(&dir, &f)) {
                    Ok(()) => {
                        let _ = app.emit("structure-changed", vec![id]);
                    }
                    Err(e) => errors.push(format!("{}: {e}", t.title)),
                }
            }
            if ai {
                want_ai.push(t);
            }
        }
        let queue = app.state::<StructureQueue>();
        let mut q = queue.0.lock().unwrap();
        let job = q.as_mut().unwrap();
        job.done += 1;
        job.event.files_done = job.done;
        job.event.bytes_done = job.done as u64;
        job.event.fraction = Some(job.done as f64 / job.event.files_total.max(1) as f64);
        crate::library_cmds::emit_job(&app, &job.event);
    }
    // CUE-DETR for the tracks that asked for it and have no result yet.
    let sc = app.state::<Sidecar>();
    let ai_jobs: Vec<(String, PathBuf)> = want_ai
        .iter()
        .map(|t| (analysis::smart_cue::ai_cache_key("library", &t.path, std::fs::metadata(&t.path).map(|m| m.len()).unwrap_or(0)), PathBuf::from(&t.path)))
        .filter(|(k, p)| p.is_file() && sc.cached(k).is_none())
        .collect();
    if !ai_jobs.is_empty() && sc.installed() && !cancel.load(Ordering::Relaxed) {
        let base = app.state::<StructureQueue>().0.lock().unwrap().as_ref().map(|j| j.event.clone());
        if let Some(mut ev) = base {
            let r = sc.run(&ai_jobs, &cancel, |done, name| {
                ev.current = i18n::t!("app.structure.ai", name = name.to_string());
                ev.fraction = Some(done as f64 / ai_jobs.len().max(1) as f64);
                crate::library_cmds::emit_job(&app, &ev);
            });
            if let Err(e) = r {
                errors.push(e);
            }
            let _ = app.emit("structure-changed", want_ai.iter().map(|t| t.id).collect::<Vec<_>>());
        }
    }
    let job = {
        let queue = app.state::<StructureQueue>();
        let mut q = queue.0.lock().unwrap();
        // Tracks queued while CUE-DETR ran: go on with them.
        if q.as_ref().is_some_and(|j| !j.todo.is_empty()) && !cancel.load(Ordering::Relaxed) {
            drop(q);
            return worker(app, cancel);
        }
        q.take()
    };
    if let Some(job) = job {
        app.state::<crate::jobs::Jobs>().finish(job.id);
        let mut ev = job.event;
        ev.state = if cancel.load(Ordering::Relaxed) { "cancelled" } else { "done" };
        ev.current = String::new();
        ev.fraction = Some(1.0);
        ev.message = if errors.is_empty() { String::new() } else { i18n::t!("app.structure.failed", count = errors.len(), list = errors.join(", ")) };
        crate::library_cmds::emit_job(&app, &ev);
    }
}

/// Analyse the structure of these tracks in the background; returns the job id.
#[tauri::command]
pub async fn structure_analyze(app: AppHandle, track_ids: Vec<i64>, ai: bool) -> Result<u32, String> {
    Ok(enqueue(&app, &track_ids, ai))
}

/// Tracks of `ids` still waiting in the queue (for "Apply plan").
#[tauri::command]
pub async fn structure_pending(app: AppHandle, ids: Vec<i64>) -> Result<Vec<i64>, String> {
    let q = app.state::<StructureQueue>();
    let q = q.0.lock().map_err(|e| e.to_string())?;
    Ok(match q.as_ref() {
        Some(job) => ids.into_iter().filter(|id| job.todo.contains(id)).collect(),
        None => Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A silent mono 16-bit WAV of `secs` seconds.
    fn wav(path: &std::path::Path, secs: f32) {
        let samples = (44_100.0 * secs) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + samples * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&44_100u32.to_le_bytes());
        b.extend_from_slice(&(44_100u32 * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(samples * 2).to_le_bytes());
        b.resize(b.len() + samples as usize * 2, 0);
        std::fs::write(path, b).unwrap();
    }

    fn grid(secs: f32) -> Vec<(u32, u16)> {
        let beat = 60_000.0 / 128.0;
        (0..(secs * 1000.0 / beat) as usize).map(|i| ((i as f32 * beat) as u32, (i % 4 + 1) as u16)).collect()
    }

    fn track(path: &std::path::Path) -> library::Track {
        library::Track { id: 7, path: path.display().to_string(), bpm: 128.0, duration: 30.0, ..Default::default() }
    }

    #[test]
    fn key_changes_with_grid_and_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.wav");
        wav(&p, 30.0);
        let t = track(&p);
        let g = grid(30.0);
        assert_eq!(structure_key(&t, &g), structure_key(&t, &g));
        let mut moved = g.clone();
        moved[0].0 += 10;
        assert_ne!(structure_key(&t, &g), structure_key(&t, &moved));
        let before = structure_key(&t, &g);
        wav(&p, 31.0); // the file changes (size)
        assert_ne!(structure_key(&t, &g), before);
    }

    #[test]
    fn analyses_a_wav() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.wav");
        wav(&p, 30.0);
        let t = track(&p);
        let g = grid(30.0);
        let f = analyse(&t, &g, None).unwrap();
        assert_eq!(f.suggestions[0].kind, "mix-in");
        assert!(!f.mismatch);
        let cache = dir.path().join("structure");
        store(&cache, &f).unwrap();
        assert_eq!(cached(&cache, &t, &g), Some(f));
    }

    #[test]
    fn missing_file_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let t = track(&dir.path().join("gone.wav"));
        assert!(analyse(&t, &grid(30.0), None).is_err());
        assert!(!dir.path().join("structure").exists());
    }

    #[test]
    fn old_grid_result_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.wav");
        wav(&p, 30.0);
        let t = track(&p);
        let g = grid(30.0);
        let cache = dir.path().join("structure");
        store(&cache, &analyse(&t, &g, None).unwrap()).unwrap();
        let mut edited = g.clone();
        for b in &mut edited {
            b.0 += 100;
        }
        assert_eq!(cached(&cache, &t, &edited), None);
    }

    #[test]
    fn a_grid_from_another_version_is_a_mismatch() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.wav");
        wav(&p, 30.0);
        // rekordbox's grid runs to 45 s on a 30 s file.
        let f = analyse(&track(&p), &grid(30.0), Some(45_000)).unwrap();
        assert!(f.mismatch);
    }

    #[test]
    fn merge_takes_labels_from_audio_structure() {
        use analysis::smart_cue::{Bands, Kind, Suggestion};
        let beats = grid(120.0);
        let bar33 = beats.iter().filter(|b| b.1 == 1).nth(32).unwrap().0;
        let columns = vec![Bands { low: 100.0, mid: 50.0, high: 30.0 }; 150 * 120];
        let structure = vec![
            Suggestion { kind: Kind::MixIn, ai: false, time_ms: 0, bar: 1, label: "Mix in".into(), confidence: 1.0 },
            Suggestion { kind: Kind::Drop, ai: false, time_ms: bar33, bar: 33, label: "Drop 1".into(), confidence: 1.0 },
        ];
        let ai = [analysis::smart_cue::AiCandidate { time_ms: bar33 + 200, score: 0.95 }];
        let merged = merge_ai(&beats, &columns, 128.0, &structure, &ai);
        let drop = merged.iter().find(|x| x.kind == Kind::Drop).expect("a drop");
        assert_eq!(drop.time_ms, bar33, "{merged:?}");
        assert!(drop.ai, "{merged:?}");
    }

    #[test]
    fn records_round_trip_to_suggestions() {
        use analysis::smart_cue::{Kind, Suggestion};
        let s = Suggestion { kind: Kind::Drop, ai: false, time_ms: 1000, bar: 9, label: "Drop 1".into(), confidence: 0.5 };
        assert_eq!(SuggestionRecord::from(&s).to_suggestion(), Some(s));
    }
}
