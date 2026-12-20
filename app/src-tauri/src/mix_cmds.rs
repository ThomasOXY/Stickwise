//! Set Mix commands: build a set's mix from the library (stored transitions,
//! else generated from the planner's) and play it through the mix engine.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;

use analysis::set_planner::{Curve, Level, Params, Transition, plan_in_order};
use mix_engine::doc::{DeckCurves, Issue, MixDoc, MixTrack, MixTransition, TempoMode, validate};
use mix_engine::player::{Player, PlayerEvent};
use mix_engine::technique::{from_plan, tempo_mode};
use mix_engine::timeline::{Timeline, beat_map};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{CmdResult, blocking, read_anlz};
use crate::library_cmds::{edited_beats, lib, plan_track};

/// The set being listened to: its id, the doc the player has, the player.
pub struct Playing {
    pub set_id: i64,
    pub doc: MixDoc,
    pub player: Player,
}

#[derive(Default)]
pub struct MixState(pub Mutex<Option<Playing>>);

/// Whether the Set Mix player is playing (background analysis waits).
static PLAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
use std::sync::atomic::Ordering as AtomicOrdering;

pub fn is_playing() -> bool {
    PLAYING.load(AtomicOrdering::Relaxed)
}

/// Sets whose loudness is being measured right now.
static MEASURING: Mutex<Vec<i64>> = Mutex::new(Vec::new());

/// Meta key with the tracks a set's plan left out (they stay in the
/// playlist, at its end, but are not mixed).
pub fn left_out_key(set_id: i64) -> String {
    format!("setmix:leftout:{set_id}")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentDto {
    pub track: usize,
    pub set_start: f64,
    pub set_end: f64,
    /// Track position (seconds) at `set_start`.
    pub track_start: f64,
    /// Playback speed over the segment (> 1 faster).
    pub ratio: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineDto {
    pub segments: Vec<SegmentDto>,
    pub transitions: Vec<(f64, f64)>,
    pub total: f64,
    /// The set tempo while each track plays.
    pub set_bpm: Vec<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixLoadDto {
    pub doc: MixDoc,
    pub timeline: TimelineDto,
    pub issues: Vec<Issue>,
    /// Titles of tracks whose file is gone; the set plays without them.
    pub missing: Vec<String>,
}

/// A set ready to play, and the generated transitions to store.
pub struct Assembled {
    pub doc: MixDoc,
    pub issues: Vec<Issue>,
    pub new: Vec<(i64, i64, String)>,
}

/// Put the set together: for each neighbouring pair the stored transition,
/// else the planner's turned into curves (spec 6.1/6.2). `planned[k]` is the
/// planner's transition from `tracks[k]` to `tracks[k + 1]`. With
/// `regenerate`, only hand-edited stored transitions are kept.
pub fn assemble(
    tracks: Vec<MixTrack>,
    planned: &[Transition],
    stored: &dyn Fn(i64, i64) -> Option<(String, bool)>,
    regenerate: bool,
) -> Assembled {
    let mut transitions = Vec::new();
    let mut new = Vec::new();
    let mut set_bpm = tracks.first().map_or(0.0, |t| t.bpm);
    for k in 0..tracks.len().saturating_sub(1) {
        let (a, b) = (&tracks[k], &tracks[k + 1]);
        // A stored transition the DJ did not edit must still follow the
        // 8-BPM rule for the tempo the set has now (the order may have changed).
        let kept = stored(a.id, b.id)
            .filter(|(_, edited)| *edited || !regenerate)
            .and_then(|(body, edited)| Some((serde_json::from_str::<MixTransition>(&body).ok()?, edited)))
            .filter(|(t, edited)| *edited || t.tempo_mode == tempo_mode(set_bpm, b.bpm))
            .map(|(t, _)| t);
        let t = match kept {
            Some(t) => t,
            None => {
                let Some(p) = planned.get(k) else { break };
                let t = from_plan(p, &beat_map(a), &beat_map(b), set_bpm, b.bpm);
                new.push((a.id, b.id, serde_json::to_string(&t).unwrap_or_default()));
                t
            }
        };
        if t.tempo_mode == TempoMode::Native && b.bpm > 0.0 {
            set_bpm = b.bpm;
        }
        transitions.push(t);
    }
    let mut doc = MixDoc { tracks, transitions };
    let issues = validate(&mut doc);
    Assembled { doc, issues, new }
}

fn timeline_dto(doc: &MixDoc) -> TimelineDto {
    let tl = Timeline::build(doc);
    TimelineDto {
        segments: tl
            .segments
            .iter()
            .map(|s| SegmentDto { track: s.track, set_start: s.set_start, set_end: s.set_end, track_start: s.track_start, ratio: s.ratio })
            .collect(),
        transitions: tl.transitions.clone(),
        total: tl.total,
        set_bpm: tl.set_bpm.clone(),
    }
}

/// Put one edited transition into the set and check the result (a start
/// inside the previous transition is moved after it).
pub fn apply_edit(doc: &MixDoc, index: usize, t: MixTransition) -> (MixDoc, Vec<Issue>) {
    let mut doc = doc.clone();
    if let Some(slot) = doc.transitions.get_mut(index) {
        *slot = t;
    }
    let issues = validate(&mut doc);
    (doc, issues)
}

/// Meta key for something measured from a track's file (`lufs`, `dur`), per file version.
fn file_key(what: &str, t: &library::Track) -> String {
    let mtime = std::fs::metadata(&t.path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    format!("{what}:{}:{mtime}", t.id)
}

fn lufs_key(t: &library::Track) -> String {
    file_key("lufs", t)
}

/// The exact length measured with the loudness, else the library's (whole seconds).
fn exact_duration(app: &AppHandle, t: &library::Track) -> f64 {
    lib(app, |l| l.meta(&file_key("dur", t)))
        .ok()
        .flatten()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|d| *d > 0.0)
        .unwrap_or(if t.duration > 0.0 { t.duration } else { probe_duration(&t.path) })
}

/// Beats of a track: the DJ's grid, else the analysis.
fn track_beats(app: &AppHandle, t: &library::Track) -> Vec<(u32, u16)> {
    if let Some(b) = edited_beats(app, t) {
        return b;
    }
    if t.anlz.is_empty() {
        return Vec::new();
    }
    read_anlz(Path::new(&t.anlz))
        .and_then(|d| d.beat_grid())
        .and_then(|g| g.ok())
        .map(|g| g.beats.iter().map(|b| (b.time_ms, b.beat_number)).collect())
        .unwrap_or_default()
}

/// The set's mix from the library; stores newly generated transitions and
/// forgets those of pairs that are no longer neighbours.
fn build(app: &AppHandle, set_id: i64, params: Params, regenerate: bool) -> CmdResult<(MixDoc, Vec<Issue>, Vec<String>)> {
    let (lists, tracks) = lib(app, |l| Ok((l.playlists()?, l.tracks()?)))?;
    let set = lists.iter().find(|p| p.id == set_id).ok_or_else(|| i18n::t!("app.mix.noSet"))?;
    let by_id: std::collections::HashMap<i64, &library::Track> = tracks.iter().map(|t| (t.id, t)).collect();
    let left_out: HashSet<i64> = lib(app, |l| l.meta(&left_out_key(set_id)))?
        .and_then(|v| serde_json::from_str::<Vec<i64>>(&v).ok())
        .unwrap_or_default()
        .into_iter()
        .collect();
    let mut seen = left_out;
    let mut missing = Vec::new();
    let mut present = Vec::new();
    for id in &set.track_ids {
        let Some(t) = by_id.get(id) else { continue };
        if !seen.insert(*id) {
            continue;
        }
        if Path::new(&t.path).is_file() {
            present.push(*t);
        } else {
            missing.push(if t.title.is_empty() { t.path.clone() } else { t.title.clone() });
        }
    }
    if present.len() < 2 {
        return Err(i18n::t!("app.library.setTooSmall"));
    }
    let pool: Vec<_> = present.iter().map(|t| plan_track(app, t)).collect();
    let plan = plan_in_order(&pool, &params);
    let gains: Vec<f32> = present
        .iter()
        .map(|t| {
            lib(app, |l| l.meta(&lufs_key(t)))
                .ok()
                .flatten()
                .and_then(|v| v.parse::<f32>().ok())
                .map_or(0.0, mix_engine::loudness::gain_for)
        })
        .collect();
    let mtracks: Vec<MixTrack> = present
        .iter()
        .zip(gains)
        .map(|(t, gain_db)| MixTrack {
            id: t.id,
            title: t.title.clone(),
            artist: t.artist.clone(),
            path: t.path.clone(),
            bpm: t.bpm,
            beats: track_beats(app, t),
            duration: exact_duration(app, t),
            gain_db,
            start_beat: 0.0,
        })
        .collect();
    let stored = |from: i64, to: i64| lib(app, |l| l.set_transition(set_id, from, to)).ok().flatten();
    let a = assemble(mtracks, &plan.transitions, &stored, regenerate);
    let pairs: Vec<(i64, i64)> = a.doc.tracks.windows(2).map(|w| (w[0].id, w[1].id)).collect();
    lib(app, |l| {
        for (from, to, body) in &a.new {
            l.save_set_transition(set_id, *from, *to, body, false)?;
        }
        l.prune_set_transitions(set_id, &pairs)?;
        Ok(())
    })?;
    measure_levels(app.clone(), set_id, present.iter().map(|t| (*t).clone()).collect());
    Ok((a.doc, a.issues, missing))
}

/// Length of a file the library has no duration for.
fn probe_duration(path: &str) -> f64 {
    mix_engine::decode::Source::open(Path::new(path))
        .ok()
        .and_then(|s| Some(s.frames()? as f64 / s.sample_rate() as f64))
        .unwrap_or(0.0)
}

/// Measure the loudness of tracks not measured yet, in the background (one
/// run per set at a time). A file that can't be measured is remembered as
/// such (plays at 0 dB). When any track was measured, the UI is told to load
/// the mix again, which then plays level-matched.
fn measure_levels(app: AppHandle, set_id: i64, tracks: Vec<library::Track>) {
    let todo: Vec<_> = tracks
        .into_iter()
        .filter(|t| {
            let have = |k: String| lib(&app, |l| l.meta(&k)).ok().flatten().is_some();
            !have(lufs_key(t)) || !have(file_key("dur", t))
        })
        .collect();
    if todo.is_empty() {
        return;
    }
    {
        let Ok(mut busy) = MEASURING.lock() else { return };
        if busy.contains(&set_id) {
            return;
        }
        busy.push(set_id);
    }
    std::thread::spawn(move || {
        let mut measured = false;
        for t in &todo {
            let (lufs, dur) = match mix_engine::loudness::measure(Path::new(&t.path)) {
                Ok((lufs, secs)) => {
                    measured = true;
                    (format!("{lufs:.2}"), format!("{secs:.4}"))
                }
                Err(_) => ("err".to_string(), "0".to_string()),
            };
            let _ = lib(&app, |l| {
                l.set_meta(&lufs_key(t), &lufs)?;
                l.set_meta(&file_key("dur", t), &dur)
            });
        }
        if let Ok(mut busy) = MEASURING.lock() {
            busy.retain(|&id| id != set_id);
        }
        if measured {
            let _ = app.emit("mix:levels", set_id);
        }
    });
}

/// Planner settings for generating transitions (the planner's names).
fn params(level: Option<&str>, curve: Option<&str>) -> Params {
    Params {
        minutes: 0.0,
        level: match level {
            Some("beginner") => Level::Beginner,
            Some("pro") => Level::Pro,
            _ => Level::Advanced,
        },
        curve: match curve {
            Some("warmup") => Curve::WarmUp,
            Some("closing") => Curve::Closing,
            Some("journey") => Curve::Journey,
            _ => Curve::PeakTime,
        },
    }
}

/// The set's mix. `regenerate` (after the DJ applied a new plan) replaces
/// the transitions they did not edit with ones from `level` / `curve`.
#[tauri::command]
pub async fn mix_load(
    app: AppHandle,
    set_id: i64,
    level: Option<String>,
    curve: Option<String>,
    regenerate: Option<bool>,
) -> CmdResult<MixLoadDto> {
    blocking(move || {
        let p = params(level.as_deref(), curve.as_deref());
        let (doc, issues, missing) = build(&app, set_id, p, regenerate.unwrap_or(false))?;
        refresh_player(&app, set_id, &doc)?;
        Ok(MixLoadDto { timeline: timeline_dto(&doc), doc, issues, missing })
    })
    .await
}

/// Give the running player of a set its new doc (when it changed).
fn refresh_player(app: &AppHandle, set_id: i64, doc: &MixDoc) -> CmdResult<()> {
    let state = app.state::<MixState>();
    if let Some(p) = state.0.lock().map_err(crate::commands::err)?.as_mut()
        && p.set_id == set_id
        && p.doc != *doc
    {
        p.player.update_doc(doc.clone());
        p.doc = doc.clone();
    }
    Ok(())
}

/// Store the DJ's version of transition `index`, the one from track
/// `from_id` to `to_id` (refused if the set has changed under the editor),
/// as checked (a clipped start is stored clipped), and return the set as it
/// now plays.
#[tauri::command]
pub async fn mix_save_transition(
    app: AppHandle,
    set_id: i64,
    index: usize,
    from_id: i64,
    to_id: i64,
    transition: MixTransition,
) -> CmdResult<MixLoadDto> {
    blocking(move || {
        let (doc, _, missing) = build(&app, set_id, params(None, None), false)?;
        let pair = (doc.tracks.get(index).map(|t| t.id), doc.tracks.get(index + 1).map(|t| t.id));
        if pair != (Some(from_id), Some(to_id)) {
            return Err(i18n::t!("app.mix.badIndex"));
        }
        let (doc, issues) = apply_edit(&doc, index, transition);
        let body = serde_json::to_string(&doc.transitions[index]).map_err(crate::commands::err)?;
        lib(&app, |l| l.save_set_transition(set_id, from_id, to_id, &body, doc.transitions[index].edited))?;
        refresh_player(&app, set_id, &doc)?;
        Ok(MixLoadDto { timeline: timeline_dto(&doc), doc, issues, missing })
    })
    .await
}

/// A technique's default curves (A, B) for a length and key beat.
#[tauri::command]
pub fn mix_curves_for(technique: String, bars: u32, key_beat: Option<f64>) -> (DeckCurves, DeckCurves) {
    let t = mix_engine::technique::technique_from_id(&technique).unwrap_or(analysis::set_planner::Technique::LongBlend);
    mix_engine::technique::curves_for(t, bars, key_beat)
}

/// Loop a region of the playing set (seconds), or stop looping.
#[tauri::command]
pub async fn mix_loop(app: AppHandle, start: Option<f64>, end: Option<f64>) -> CmdResult<()> {
    if let Some(p) = app.state::<MixState>().0.lock().map_err(crate::commands::err)?.as_ref() {
        p.player.set_loop(start.zip(end));
    }
    Ok(())
}

/// Files of an export to `path` (the extension follows `format`):
/// (audio, WAV rendered first, text tracklist, CUE sheet).
pub fn export_paths(path: &Path, format: &str) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let ext = if format == "m4a" { "m4a" } else { "wav" };
    let audio = path.with_extension(ext);
    let wav = if ext == "wav" { audio.clone() } else { path.with_extension("render.wav") };
    (audio.clone(), wav, audio.with_extension("txt"), audio.with_extension("cue"))
}

/// AAC 256 kb/s M4A from a WAV with macOS afconvert; stops on `cancel`.
fn to_m4a(wav: &Path, out: &Path, cancel: &std::sync::atomic::AtomicBool) -> Result<(), String> {
    use std::process::{Command, Stdio};
    use std::sync::atomic::Ordering;
    let mut child = Command::new("/usr/bin/afconvert")
        // -s 0: constant bit rate, really 256 kb/s (the default strategy goes far lower).
        .args(["-f", "m4af", "-d", "aac@44100", "-b", "256000", "-s", "0"])
        .arg(wav)
        .arg(out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(i18n::t!("app.mix.exportStopped"));
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return if status.success() && out.metadata().is_ok_and(|m| m.len() > 0) {
                Ok(())
            } else {
                Err(i18n::t!("app.mix.exportFailed", error = "afconvert"))
            };
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Export the set's mix to `path` as `wav` or `m4a` (set seconds `range`,
/// else the whole set), with a tracklist next to it. Runs as a job; returns its id.
#[tauri::command]
pub async fn mix_export(
    app: AppHandle,
    jobs: tauri::State<'_, crate::jobs::Jobs>,
    set_id: i64,
    path: String,
    format: String,
    range: Option<(f64, f64)>,
) -> CmdResult<u32> {
    use std::sync::atomic::Ordering;
    let (doc, _, missing) = {
        let app = app.clone();
        blocking(move || build(&app, set_id, params(None, None), false)).await?
    };
    let (id, cancel) = jobs.start();
    let set_name = lib(&app, |l| l.playlists())?.into_iter().find(|p| p.id == set_id).map(|p| p.name).unwrap_or_default();
    std::thread::spawn(move || {
        let (audio, wav, txt, cue) = export_paths(Path::new(&path), &format);
        let label = i18n::t!("app.mix.exportLabel", name = set_name.clone());
        let mut ev = crate::dto::JobEvent {
            id,
            label,
            state: "running",
            dest: audio.display().to_string(),
            fraction: Some(0.0),
            ..Default::default()
        };
        crate::library_cmds::emit_job(&app, &ev);
        let m4a = format == "m4a";
        let timeline = Timeline::build(&doc);
        let cues = mix_engine::export::tracklist(&doc, &timeline, range);
        let mut last = std::time::Instant::now();
        let result = mix_engine::export::export_wav(doc, range, &wav, |f| {
            if last.elapsed().as_millis() > 150 {
                last = std::time::Instant::now();
                ev.fraction = Some(if m4a { f * 0.9 } else { f });
                crate::library_cmds::emit_job(&app, &ev);
            }
            !cancel.load(Ordering::Relaxed)
        })
        .map_err(|e| match e {
            mix_engine::EngineError::Stopped => i18n::t!("app.mix.exportStopped"),
            e => i18n::t!("app.mix.exportFailed", error = e.to_string()),
        })
        .and_then(|report| {
            if m4a {
                ev.fraction = Some(0.9);
                ev.phase = "convert".into();
                crate::library_cmds::emit_job(&app, &ev);
                let part = mix_engine::export::partial_path(&audio);
                let done = to_m4a(&wav, &part, &cancel).and_then(|()| std::fs::rename(&part, &audio).map_err(|e| e.to_string()));
                let _ = std::fs::remove_file(&wav);
                let _ = std::fs::remove_file(&part);
                done?;
            }
            let file = audio.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            std::fs::write(&txt, mix_engine::export::tracklist_txt(&cues)).map_err(|e| e.to_string())?;
            std::fs::write(&cue, mix_engine::export::tracklist_cue(&cues, &file, &set_name)).map_err(|e| e.to_string())?;
            Ok(report)
        });
        match result {
            Ok(report) => {
                ev.state = "done";
                ev.fraction = Some(1.0);
                let silent: Vec<String> = missing.iter().cloned().chain(report.failed.into_iter().map(|f| f.1)).collect();
                ev.message = if silent.is_empty() { String::new() } else { i18n::t!("app.mix.exportSilent", list = silent.join(", ")) };
            }
            Err(e) => {
                ev.state = if cancel.load(Ordering::Relaxed) { "cancelled" } else { "error" };
                ev.message = e;
            }
        }
        crate::library_cmds::emit_job(&app, &ev);
        app.state::<crate::jobs::Jobs>().finish(id);
    });
    Ok(id)
}

fn emitter(app: AppHandle) -> impl Fn(PlayerEvent) + Send + 'static {
    move |e| match e {
        PlayerEvent::Position { secs } => {
            let _ = app.emit("mix:position", secs);
        }
        PlayerEvent::Ended => {
            PLAYING.store(false, AtomicOrdering::Relaxed);
            let _ = app.emit("mix:ended", ());
        }
        PlayerEvent::Error(message) => {
            let _ = app.emit("mix:error", message);
        }
        PlayerEvent::Underrun { count } => eprintln!("set mix: {count} underruns"),
    }
}

#[tauri::command]
pub async fn mix_play(app: AppHandle, set_id: i64, from_secs: f64) -> CmdResult<()> {
    blocking(move || {
        let state = app.state::<MixState>();
        let ready = matches!(state.0.lock().map_err(crate::commands::err)?.as_ref(), Some(p) if p.set_id == set_id);
        if !ready {
            // Build and open the device without holding the lock: pause / seek
            // / stop stay responsive meanwhile.
            let (doc, _, _) = build(&app, set_id, params(None, None), false)?;
            let player = Player::start(doc.clone(), emitter(app.clone())).map_err(|e| e.to_string())?;
            let old = state.0.lock().map_err(crate::commands::err)?.replace(Playing { set_id, doc, player });
            drop(old); // stops the previous set's player, outside the lock
        }
        if let Some(p) = state.0.lock().map_err(crate::commands::err)?.as_ref() {
            p.player.seek(from_secs);
            p.player.play();
            PLAYING.store(true, AtomicOrdering::Relaxed);
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn mix_pause(app: AppHandle) -> CmdResult<()> {
    if let Some(p) = app.state::<MixState>().0.lock().map_err(crate::commands::err)?.as_ref() {
        p.player.pause();
    }
    PLAYING.store(false, AtomicOrdering::Relaxed);
    Ok(())
}

#[tauri::command]
pub async fn mix_seek(app: AppHandle, secs: f64) -> CmdResult<()> {
    if let Some(p) = app.state::<MixState>().0.lock().map_err(crate::commands::err)?.as_ref() {
        p.player.seek(secs);
    }
    Ok(())
}

#[tauri::command]
pub async fn mix_stop(app: AppHandle) -> CmdResult<()> {
    let old = app.state::<MixState>().0.lock().map_err(crate::commands::err)?.take();
    PLAYING.store(false, AtomicOrdering::Relaxed);
    blocking(move || {
        drop(old);
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use analysis::set_planner::{Mark, Technique};

    fn track(id: i64, bpm: f64) -> MixTrack {
        let period = 60_000.0 / bpm;
        MixTrack {
            id,
            title: format!("T{id}"),
            path: format!("/m/{id}.wav"),
            bpm,
            beats: (0..600).map(|k| ((k as f64 * period) as u32, (k % 4 + 1) as u16)).collect(),
            duration: 300.0,
            ..Default::default()
        }
    }

    fn planned(technique: Technique) -> Transition {
        Transition {
            from: 0,
            to: 0,
            key_relation: "same",
            key_ok: true,
            pitch_percent: 0.0,
            tempo_ok: true,
            bars: 16,
            start_at_ms: 200_000,
            cue_in_ms: 0,
            energy_step: 0.0,
            technique,
            a_marks: vec![Mark { time_ms: 200_000, label: "x".into() }],
            b_marks: vec![],
            tips: vec![],
            cost: 0.0,
        }
    }

    #[test]
    fn keeps_stored_and_generates_the_rest() {
        let mut edited = planned(Technique::LongBlend);
        edited.bars = 8;
        let mine = MixTransition { technique: "echo-out".into(), start_at_beat: 300.0, edited: true, ..Default::default() };
        let body = serde_json::to_string(&mine).unwrap();
        let stored = move |from: i64, to: i64| (from == 1 && to == 2).then(|| (body.clone(), true));
        let a = assemble(
            vec![track(1, 124.0), track(2, 125.0), track(3, 140.0)],
            &[planned(Technique::LongBlend), planned(Technique::LongBlend)],
            &stored,
            false,
        );
        assert_eq!(a.doc.transitions.len(), 2);
        assert_eq!(a.doc.transitions[0], mine);
        // 124 → 140 is more than 8 BPM: own tempo, echo out.
        assert_eq!(a.doc.transitions[1].tempo_mode, TempoMode::Native);
        assert_eq!(a.new.len(), 1);
        assert_eq!((a.new[0].0, a.new[0].1), (2, 3));
    }

    #[test]
    fn a_broken_stored_body_is_regenerated() {
        let stored = |_: i64, _: i64| Some(("not json".to_string(), true));
        let a = assemble(vec![track(1, 124.0), track(2, 124.0)], &[planned(Technique::LongBlend)], &stored, false);
        assert_eq!(a.doc.transitions[0].technique, "long-blend");
        assert_eq!(a.new.len(), 1);
    }

    #[test]
    fn a_stored_hold_that_breaks_the_8_bpm_rule_is_regenerated() {
        // Stored when the set ran at 133; now the set runs at 124 and C is 134.
        let held = serde_json::to_string(&MixTransition {
            technique: "long-blend".into(),
            tempo_mode: TempoMode::Hold,
            ..Default::default()
        })
        .unwrap();
        let stored = move |from: i64, _: i64| (from == 2).then(|| (held.clone(), false));
        let tracks = vec![track(1, 124.0), track(2, 130.0), track(3, 134.0)];
        let p = [planned(Technique::LongBlend), planned(Technique::LongBlend)];
        let a = assemble(tracks, &p, &stored, false);
        assert_eq!(a.doc.transitions[1].tempo_mode, TempoMode::Native);
        assert_eq!(a.new.len(), 2);
    }

    #[test]
    fn an_edit_starting_inside_the_previous_transition_is_moved() {
        let stored = |_: i64, _: i64| None;
        let p = [planned(Technique::LongBlend), planned(Technique::LongBlend)];
        let a = assemble(vec![track(1, 124.0), track(2, 124.0), track(3, 124.0)], &p, &stored, false);
        let mut t = a.doc.transitions[1].clone();
        t.start_at_beat = 2.0; // inside the 64-beat blend that brings track 2 in
        t.edited = true;
        let (doc, issues) = apply_edit(&a.doc, 1, t);
        assert!(issues.iter().any(|i| matches!(i, Issue::Overlap { transition: 1, .. })));
        assert!(doc.transitions[1].start_at_beat >= doc.transitions[0].cue_in_beat + doc.transitions[0].length_beats());
    }

    #[test]
    fn export_files_sit_side_by_side() {
        let (a, w, t, c) = export_paths(Path::new("/m/ADRI"), "m4a");
        assert_eq!(a, Path::new("/m/ADRI.m4a"));
        assert_eq!(w, Path::new("/m/ADRI.render.wav"));
        assert_eq!((t, c), (Path::new("/m/ADRI.txt").into(), Path::new("/m/ADRI.cue").into()));
        let (a, w, _, _) = export_paths(Path::new("/m/ADRI.wav"), "wav");
        assert_eq!((a.clone(), w), (Path::new("/m/ADRI.wav").into(), a));
    }

    #[test]
    fn regenerating_keeps_only_edited() {
        let old = serde_json::to_string(&MixTransition { technique: "echo-out".into(), ..Default::default() }).unwrap();
        let stored = move |from: i64, _: i64| Some((old.clone(), from == 1));
        let tracks = vec![track(1, 124.0), track(2, 124.0), track(3, 124.0)];
        let p = [planned(Technique::LongBlend), planned(Technique::LongBlend)];
        let a = assemble(tracks, &p, &stored, true);
        assert_eq!(a.doc.transitions[0].technique, "echo-out"); // edited: kept
        assert_eq!(a.doc.transitions[1].technique, "long-blend"); // regenerated
        assert_eq!(a.new.len(), 1);
    }
}
