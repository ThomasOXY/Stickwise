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
    let stored = (!beats.is_empty()).then(|| cached(&cache_dir(app), t, &beats)).flatten();
    if let Some(structure) = stored.as_ref().and_then(claims) {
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
    if stored.is_none() && !beats.is_empty() && Path::new(&t.path).is_file() {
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
    /// Tracks in `todo` (one may also be `current` again: its grid changed).
    queued: HashSet<i64>,
    ai: HashSet<i64>,
    current: Option<i64>,
    /// Tracks CUE-DETR is working on now.
    ai_running: HashSet<i64>,
    done: usize,
    event: crate::dto::JobEvent,
}

impl Job {
    fn new(id: u32, event: crate::dto::JobEvent) -> Job {
        Job { id, todo: VecDeque::new(), queued: HashSet::new(), ai: HashSet::new(), current: None, ai_running: HashSet::new(), done: 0, event }
    }

    /// Queue a track unless it already waits; true if queued.
    fn push(&mut self, id: i64, ai: bool) -> bool {
        if ai {
            self.ai.insert(id);
        }
        if !self.queued.insert(id) {
            return false;
        }
        self.todo.push_back(id);
        self.event.files_total += 1;
        self.event.bytes_total += 1;
        true
    }

    fn pop(&mut self) -> Option<(i64, bool)> {
        let id = self.todo.pop_front()?;
        self.queued.remove(&id);
        self.current = Some(id);
        Some((id, self.ai.contains(&id)))
    }

    fn finish_current(&mut self) {
        self.current = None;
        self.done += 1;
        self.event.files_done = self.done;
        self.event.bytes_done = self.done as u64;
        self.event.fraction = Some(self.done as f64 / self.event.files_total.max(1) as f64);
    }

    /// Of `ids`, the tracks not analysed yet: waiting, being analysed, or with CUE-DETR.
    fn pending(&self, ids: &[i64]) -> Vec<i64> {
        ids.iter().copied().filter(|id| self.queued.contains(id) || self.current == Some(*id) || self.ai_running.contains(id)).collect()
    }
}

/// What a stored analysis says: nothing when it found no more than Mix in
/// (short tracks, grids without downbeats) — then the waveform analysis counts.
pub fn claims(f: &StructureFile) -> Option<Vec<Suggestion>> {
    let s: Vec<Suggestion> = f.suggestions.iter().filter_map(SuggestionRecord::to_suggestion).collect();
    (s.len() > 1).then_some(s)
}

/// Run `f`, turning a panic (a decoder choking on a broken file) into an error.
pub fn guarded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|p| {
        let msg = p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_else(|| "panic".into());
        Err(msg)
    })
}

/// The one background queue of structure analyses.
#[derive(Default)]
pub struct StructureQueue(Mutex<Option<Job>>);

/// Files CUE-DETR failed on in this session: not tried again until restart.
static AI_FAILED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Queue tracks (with CUE-DETR too when `ai` and it is installed); returns the job id.
pub(crate) fn enqueue(app: &AppHandle, ids: &[i64], ai: bool) -> u32 {
    let queue = app.state::<StructureQueue>();
    let mut q = queue.0.lock().unwrap();
    if let Some(job) = q.as_mut() {
        for &id in ids {
            job.push(id, ai);
        }
        return job.id;
    }
    let (id, cancel) = app.state::<crate::jobs::Jobs>().start();
    let event = crate::dto::JobEvent { id, label: i18n::t!("app.structure.label"), state: "running", phase: "structure".into(), ..Default::default() };
    let mut job = Job::new(id, event);
    for &t in ids {
        job.push(t, ai);
    }
    *q = Some(job);
    drop(q);
    let app = app.clone();
    std::thread::Builder::new().name("structure".into()).spawn(move || worker(app, cancel)).ok();
    id
}

fn wait_while_playing(cancel: &std::sync::atomic::AtomicBool) {
    // Never under the Set Mix player: it would stutter.
    while crate::mix_cmds::is_playing() && !cancel.load(std::sync::atomic::Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn worker(app: AppHandle, cancel: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    use std::sync::atomic::Ordering;
    let dir = cache_dir(&app);
    let mut errors: Vec<String> = Vec::new();
    loop {
        let mut want_ai: Vec<library::Track> = Vec::new();
        loop {
            wait_while_playing(&cancel);
            let next = {
                let queue = app.state::<StructureQueue>();
                let mut q = queue.0.lock().unwrap();
                let job = q.as_mut().unwrap();
                if cancel.load(Ordering::Relaxed) { None } else { job.pop().map(|(id, ai)| (id, ai, job.event.clone())) }
            };
            let Some((id, ai, mut ev)) = next else { break };
            if let Ok(Some(t)) = lib(&app, |l| l.track(id)) {
                ev.current = t.title.clone();
                crate::library_cmds::emit_job(&app, &ev);
                let (beats, last) = track_beats(&app, &t);
                if !beats.is_empty() && cached(&dir, &t, &beats).is_none() {
                    match guarded(|| analyse(&t, &beats, last)).and_then(|f| store(&dir, &f)) {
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
            job.finish_current();
            crate::library_cmds::emit_job(&app, &job.event);
        }
        // CUE-DETR for the tracks that asked for it and have no result yet.
        let sc = app.state::<Sidecar>();
        let failed = AI_FAILED.lock().unwrap().clone();
        let ai_tracks: Vec<(i64, String, PathBuf)> = want_ai
            .iter()
            .map(|t| (t.id, analysis::smart_cue::ai_cache_key("library", &t.path, std::fs::metadata(&t.path).map(|m| m.len()).unwrap_or(0)), PathBuf::from(&t.path)))
            .filter(|(_, k, p)| p.is_file() && sc.cached(k).is_none() && !failed.contains(&p.display().to_string()))
            .collect();
        if !ai_tracks.is_empty() && sc.installed() && !cancel.load(Ordering::Relaxed) {
            wait_while_playing(&cancel);
            let base = {
                let queue = app.state::<StructureQueue>();
                let mut q = queue.0.lock().unwrap();
                q.as_mut().map(|j| {
                    j.ai_running.extend(ai_tracks.iter().map(|x| x.0));
                    j.event.clone()
                })
            };
            if let Some(mut ev) = base {
                let jobs: Vec<(String, PathBuf)> = ai_tracks.iter().map(|x| (x.1.clone(), x.2.clone())).collect();
                match sc.run(&jobs, &cancel, |done, name| {
                    ev.current = i18n::t!("app.structure.ai", name = name.to_string());
                    ev.fraction = Some(done as f64 / jobs.len().max(1) as f64);
                    crate::library_cmds::emit_job(&app, &ev);
                }) {
                    Ok((_, errs)) => errors.extend(errs),
                    Err(e) => errors.push(e),
                }
                // Those still without a result failed: not again this session.
                let mut f = AI_FAILED.lock().unwrap();
                for (_, k, p) in &ai_tracks {
                    if sc.cached(k).is_none() {
                        f.push(p.display().to_string());
                    }
                }
                drop(f);
                if let Some(j) = app.state::<StructureQueue>().0.lock().unwrap().as_mut() {
                    j.ai_running.clear();
                }
                let _ = app.emit("structure-changed", ai_tracks.iter().map(|x| x.0).collect::<Vec<_>>());
            }
        }
        let queue = app.state::<StructureQueue>();
        let mut q = queue.0.lock().unwrap();
        // Tracks queued meanwhile: go on with them.
        if q.as_ref().is_some_and(|j| !j.todo.is_empty()) && !cancel.load(Ordering::Relaxed) {
            continue;
        }
        if let Some(job) = q.take() {
            drop(q);
            app.state::<crate::jobs::Jobs>().finish(job.id);
            let mut ev = job.event;
            ev.state = if cancel.load(Ordering::Relaxed) { "cancelled" } else { "done" };
            ev.current = String::new();
            ev.fraction = Some(1.0);
            ev.message = if errors.is_empty() { String::new() } else { i18n::t!("app.structure.failed", count = errors.len(), list = errors.join(", ")) };
            crate::library_cmds::emit_job(&app, &ev);
        }
        break;
    }
}

/// Analyse the structure of these tracks in the background; returns the job id.
#[tauri::command]
pub async fn structure_analyze(app: AppHandle, track_ids: Vec<i64>, ai: bool) -> Result<u32, String> {
    Ok(enqueue(&app, &track_ids, ai))
}

/// Tracks of `ids` not analysed yet (for "Apply plan").
#[tauri::command]
pub async fn structure_pending(app: AppHandle, ids: Vec<i64>) -> Result<Vec<i64>, String> {
    let q = app.state::<StructureQueue>();
    let q = q.0.lock().map_err(|e| e.to_string())?;
    Ok(q.as_ref().map(|job| job.pending(&ids)).unwrap_or_default())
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

    fn job() -> Job {
        Job::new(1, crate::dto::JobEvent::default())
    }

    #[test]
    fn a_track_can_be_queued_again_once_taken() {
        let mut j = job();
        assert!(j.push(5, false));
        assert!(!j.push(5, false), "not twice while waiting");
        assert_eq!(j.pop(), Some((5, false)));
        // Its grid changed while it was being analysed: queue it again.
        assert!(j.push(5, true));
        assert_eq!(j.pop(), Some((5, true)));
    }

    #[test]
    fn pending_counts_the_current_track_and_cue_detr() {
        let mut j = job();
        j.push(1, true);
        j.push(2, true);
        assert_eq!(j.pop(), Some((1, true)));
        assert_eq!(j.pending(&[1, 2, 3]), vec![1, 2]);
        j.finish_current();
        j.ai_running.insert(1);
        assert_eq!(j.pending(&[1, 2, 3]), vec![1, 2]);
        j.ai_running.clear();
        assert_eq!(j.pending(&[1, 3]), Vec::<i64>::new());
    }

    #[test]
    fn a_structure_with_nothing_but_mix_in_claims_nothing() {
        let f = StructureFile {
            version: STRUCTURE_VERSION,
            key: "k".into(),
            suggestions: vec![SuggestionRecord { kind: "mix-in".into(), time_ms: 0, bar: 1, label: "Mix in".into(), confidence: 1.0 }],
            downbeat_shift: None,
            mismatch: false,
        };
        assert_eq!(claims(&f), None, "short tracks fall back to the waveform analysis");
        let mut more = f.clone();
        more.suggestions.push(SuggestionRecord { kind: "drop".into(), time_ms: 9000, bar: 5, label: "Drop 1".into(), confidence: 1.0 });
        assert_eq!(claims(&more).map(|s| s.len()), Some(2));
    }

    #[test]
    fn a_panic_while_analysing_is_an_error() {
        let r: Result<u8, String> = guarded(|| panic!("broken file"));
        assert!(r.unwrap_err().contains("broken file"));
        assert_eq!(guarded(|| Ok::<u8, String>(3)), Ok(3));
    }

    #[test]
    fn records_round_trip_to_suggestions() {
        use analysis::smart_cue::{Kind, Suggestion};
        let s = Suggestion { kind: Kind::Drop, ai: false, time_ms: 1000, bar: 9, label: "Drop 1".into(), confidence: 0.5 };
        assert_eq!(SuggestionRecord::from(&s).to_suggestion(), Some(s));
    }
}
