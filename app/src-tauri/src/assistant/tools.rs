//! Stickwise's tools for the assistant: read the library, analyse and
//! propose sets, and change playlists — changes only after the DJ confirms.
//!
//! Outputs are compact JSON for the model. They never carry file paths or
//! comments (private notes); comments are only searched inside the app.

use std::collections::{HashMap, HashSet};

use analysis::set_planner::{self, Curve, Level, Params, PlanTrack};
use library::{Library, Playlist, Track};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Results a search returns at most.
pub const MAX_LIMIT: usize = 200;
const DEFAULT_LIMIT: usize = 50;

/// What the DJ has on screen, sent with every message.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ViewContext {
    /// Open playlist or set.
    pub playlist_id: Option<i64>,
    pub selected_track_ids: Vec<i64>,
    /// The set open in the Mix studio, and its selected transition (0-based).
    pub studio_set_id: Option<i64>,
    pub studio_transition: Option<usize>,
}

/// A change to the library the DJ has to confirm.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum WriteAction {
    Create { name: String, track_ids: Vec<i64>, as_set: bool, parent: i64 },
    Add { playlist: i64, track_ids: Vec<i64>, position: Option<usize> },
    Remove { playlist: i64, track_ids: Vec<i64> },
    Reorder { playlist: i64, track_ids: Vec<i64> },
}

pub enum ToolOutcome {
    Done(String),
    NeedsConfirm(WriteAction),
    Error(String),
}

/// Tools work on a copy of the library: the planner's view of a track
/// locks the library itself, so it must not be held while a tool runs.
pub struct ToolCtx<'a> {
    pub data: &'a Snapshot,
    /// The planner's view of a track (energy from the waveform, structure).
    pub plan_track: &'a dyn Fn(&Track) -> PlanTrack,
    pub view: &'a ViewContext,
}

/// Energy the assistant uses: the DJ's tag, else the computed one.
pub fn energy_of(t: &Track) -> Option<f64> {
    if t.energy_tag > 0 {
        Some(t.energy_tag as f64)
    } else if t.energy_calc > 0.0 {
        Some(t.energy_calc)
    } else {
        None
    }
}

/// A key as Camelot when it can be read, else as stored.
fn key_of(t: &Track) -> String {
    match set_planner::camelot(&t.key) {
        Some((n, major)) => format!("{n}{}", if major { "B" } else { "A" }),
        None => t.key.clone(),
    }
}

/// A track as the model sees it.
fn track_json(t: &Track) -> Value {
    json!({
        "id": t.id,
        "title": t.title,
        "artist": t.artist,
        "key": key_of(t),
        "bpm": (t.bpm * 10.0).round() / 10.0,
        "energy": energy_of(t).map(|e| (e * 10.0).round() / 10.0),
        "genre": t.genre,
        "label": t.label,
        "rating": t.rating,
        "seconds": t.duration.round() as i64,
    })
}

fn kind_of(p: &Playlist) -> &'static str {
    if p.is_folder { "folder" } else if p.is_set { "set" } else { "playlist" }
}

fn str_list(v: &Value, key: &str) -> Vec<String> {
    v.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn id_list(v: &Value, key: &str) -> Vec<i64> {
    v.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default()
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

/// The MCP `tools/list` entries.
pub fn tool_list() -> Value {
    let ids = json!({"type": "array", "items": {"type": "integer"}});
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({"name": name, "description": description, "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false}})
    };
    json!([
        tool("stickwise_search_tracks", "Search the DJ's library. All filters are optional and combine (AND). Keys are Camelot (8A, 9B) or names (Am, F#). Returns at most `limit` tracks (default 50, max 200) and the total count.", json!({
            "text": {"type": "string", "description": "Words in title, artist, label or genre"},
            "bpm_min": {"type": "number"}, "bpm_max": {"type": "number"},
            "keys": {"type": "array", "items": {"type": "string"}},
            "compatible_with_key": {"type": "string", "description": "Keys that mix with this one on the Camelot wheel"},
            "relations": {"type": "array", "items": {"type": "string", "enum": ["same", "+1", "-1", "relative", "+2"]}, "description": "Which neighbours of compatible_with_key; default same, +1, -1, relative"},
            "genres": {"type": "array", "items": {"type": "string"}},
            "labels": {"type": "array", "items": {"type": "string"}},
            "energy_min": {"type": "number"}, "energy_max": {"type": "number"},
            "rating_min": {"type": "integer", "minimum": 0, "maximum": 5},
            "in_playlist": {"type": "integer"}, "not_in_playlist": {"type": "integer"},
            "exclude_ids": ids,
            "sort": {"type": "string", "enum": ["bpm", "energy", "key", "title", "added"]},
            "limit": {"type": "integer", "minimum": 1, "maximum": MAX_LIMIT}
        }), &[]),
        tool("stickwise_get_tracks", "Details of tracks by id.", json!({"ids": ids}), &["ids"]),
        tool("stickwise_camelot_neighbours", "Keys next to a key on the Camelot wheel.", json!({"key": {"type": "string"}, "relations": {"type": "array", "items": {"type": "string", "enum": ["same", "+1", "-1", "relative", "+2"]}}}), &["key"]),
        tool("stickwise_list_playlists", "All playlists, sets and folders with their ids and track counts.", json!({}), &[]),
        tool("stickwise_get_playlist", "The tracks of a playlist or set, in order.", json!({"id": {"type": "integer"}}), &["id"]),
        tool("stickwise_current_view", "What the DJ has open right now: playlist or set, selected tracks, the set and transition in the Mix studio.", json!({}), &[]),
        tool("stickwise_analyze_set", "Check a set as played in the given order: key relation, tempo change and energy step of every transition, the technique the planner would use, and problems.", json!({"track_ids": ids, "playlist_id": {"type": "integer"}}), &[]),
        tool("stickwise_suggest_order", "Let Stickwise's planner order tracks along an energy curve, choosing transitions by key, tempo and energy.", json!({"track_ids": ids, "playlist_id": {"type": "integer"}, "curve": {"type": "string", "enum": ["warmup", "peak", "journey", "closing"]}, "minutes": {"type": "number", "description": "Target length; 0 = use every track"}}), &[]),
        tool("stickwise_create_playlist", "Create a set (default) or playlist with these tracks in this order. The DJ confirms in the app before it is created.", json!({"name": {"type": "string"}, "track_ids": ids, "as_set": {"type": "boolean"}, "parent_folder": {"type": "integer"}}), &["name", "track_ids"]),
        tool("stickwise_add_tracks", "Add tracks to a playlist or set (at `position`, default the end). The DJ confirms first.", json!({"playlist_id": {"type": "integer"}, "track_ids": ids, "position": {"type": "integer", "minimum": 0}}), &["playlist_id", "track_ids"]),
        tool("stickwise_remove_tracks", "Remove tracks from a playlist or set. The DJ confirms first.", json!({"playlist_id": {"type": "integer"}, "track_ids": ids}), &["playlist_id", "track_ids"]),
        tool("stickwise_reorder", "Put a playlist or set in a new order (all of its tracks, each once). The DJ confirms first.", json!({"playlist_id": {"type": "integer"}, "track_ids": ids}), &["playlist_id", "track_ids"]),
    ])
}

/// Tracks and playlists read from the library at one moment.
pub struct Snapshot {
    tracks: Vec<Track>,
    by_id: HashMap<i64, usize>,
    playlists: Vec<Playlist>,
}

impl Snapshot {
    pub fn load(lib: &Library) -> Result<Snapshot, String> {
        let tracks = lib.tracks().map_err(|e| e.to_string())?;
        let by_id = tracks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        let playlists = lib.playlists().map_err(|e| e.to_string())?;
        Ok(Snapshot { tracks, by_id, playlists })
    }
    fn track(&self, id: i64) -> Option<&Track> {
        self.by_id.get(&id).map(|&i| &self.tracks[i])
    }
    pub fn playlist_ref(&self, id: i64) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }
    fn playlist(&self, id: i64) -> Result<&Playlist, String> {
        self.playlists.iter().find(|p| p.id == id).ok_or_else(|| format!("no playlist or set with id {id}"))
    }
    fn list(&self, id: i64) -> Result<&Playlist, String> {
        let p = self.playlist(id)?;
        if p.is_folder { Err(format!("{id} is a folder, not a playlist or set")) } else { Ok(p) }
    }
    /// The ids that exist, and those that do not.
    fn known(&self, ids: &[i64]) -> (Vec<i64>, Vec<i64>) {
        ids.iter().partition(|id| self.by_id.contains_key(id))
    }
}

/// Run one tool. Reading tools answer at once; writing tools come back as
/// `NeedsConfirm` and change nothing until the action is applied.
pub fn run_tool(name: &str, args: &Value, ctx: &ToolCtx) -> ToolOutcome {
    let ix = ctx.data;
    let done = |v: Value| ToolOutcome::Done(v.to_string());
    let result: Result<ToolOutcome, String> = (|| match name {
        "stickwise_search_tracks" => Ok(done(search(ix, args)?)),
        "stickwise_get_tracks" => {
            let (found, missing) = ix.known(&id_list(args, "ids"));
            Ok(done(json!({"tracks": found.iter().filter_map(|id| ix.track(*id)).map(track_json).collect::<Vec<_>>(), "missing_ids": missing})))
        }
        "stickwise_camelot_neighbours" => {
            let key = args.get("key").and_then(Value::as_str).unwrap_or("");
            let rel = str_list(args, "relations");
            let rel: Vec<&str> = if rel.is_empty() { vec!["same", "+1", "-1", "relative", "+2"] } else { rel.iter().map(String::as_str).collect() };
            let keys = set_planner::camelot_neighbours(key, &rel);
            if keys.is_empty() { Err(format!("cannot read the key {key:?}")) } else { Ok(done(json!({"key": key, "neighbours": keys}))) }
        }
        "stickwise_list_playlists" => Ok(done(json!(ix.playlists.iter().map(|p| json!({"id": p.id, "name": p.name, "kind": kind_of(p), "parent": p.parent_id, "tracks": p.track_ids.len()})).collect::<Vec<_>>()))),
        "stickwise_get_playlist" => {
            let p = ix.playlist(args.get("id").and_then(Value::as_i64).unwrap_or(-1))?;
            Ok(done(json!({"id": p.id, "name": p.name, "kind": kind_of(p), "tracks": p.track_ids.iter().filter_map(|id| ix.track(*id)).map(track_json).collect::<Vec<_>>()})))
        }
        "stickwise_current_view" => {
            let v = ctx.view;
            let name = |id: Option<i64>| id.and_then(|id| ix.playlist(id).ok()).map(|p| json!({"id": p.id, "name": p.name, "kind": kind_of(p)}));
            Ok(done(json!({
                "open": name(v.playlist_id),
                "selected_tracks": v.selected_track_ids.iter().filter_map(|id| ix.track(*id)).map(track_json).collect::<Vec<_>>(),
                "studio_set": name(v.studio_set_id),
                "studio_transition": v.studio_transition.map(|t| t + 1),
            })))
        }
        "stickwise_analyze_set" => Ok(done(analyze(&ix, args, ctx)?)),
        "stickwise_suggest_order" => Ok(done(suggest(&ix, args, ctx)?)),
        "stickwise_create_playlist" => {
            let name = args.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if name.is_empty() || name.chars().count() > 100 {
                return Err("the name must have 1 to 100 characters".into());
            }
            let ids = id_list(args, "track_ids");
            let (_, missing) = ix.known(&ids);
            if ids.is_empty() || !missing.is_empty() {
                return Err(format!("unknown or no track ids: {missing:?}"));
            }
            once_each(&ids)?;
            let parent = args.get("parent_folder").and_then(Value::as_i64).unwrap_or(0);
            if parent != 0 && !ix.playlist(parent)?.is_folder {
                return Err(format!("{parent} is not a folder"));
            }
            Ok(ToolOutcome::NeedsConfirm(WriteAction::Create { name, track_ids: ids, as_set: args.get("as_set").and_then(Value::as_bool).unwrap_or(true), parent }))
        }
        "stickwise_add_tracks" | "stickwise_remove_tracks" | "stickwise_reorder" => {
            let p = ix.list(args.get("playlist_id").and_then(Value::as_i64).unwrap_or(-1))?;
            let ids = id_list(args, "track_ids");
            let (_, missing) = ix.known(&ids);
            if ids.is_empty() || !missing.is_empty() {
                return Err(format!("unknown or no track ids: {missing:?}"));
            }
            match name {
                "stickwise_add_tracks" => {
                    once_each(&ids)?;
                    let there: Vec<i64> = ids.iter().copied().filter(|id| p.track_ids.contains(id)).collect();
                    if !there.is_empty() {
                        return Err(format!("already in {}: {there:?}", p.name));
                    }
                    Ok(ToolOutcome::NeedsConfirm(WriteAction::Add { playlist: p.id, track_ids: ids, position: args.get("position").and_then(Value::as_u64).map(|n| n as usize) }))
                }
                "stickwise_remove_tracks" => {
                    once_each(&ids)?;
                    let absent: Vec<i64> = ids.iter().copied().filter(|id| !p.track_ids.contains(id)).collect();
                    if !absent.is_empty() {
                        return Err(format!("not in {}: {absent:?}", p.name));
                    }
                    Ok(ToolOutcome::NeedsConfirm(WriteAction::Remove { playlist: p.id, track_ids: ids }))
                }
                _ => {
                    if !same_tracks(&ids, &p.track_ids) {
                        return Err(format!("the new order must list every track of {} exactly once ({} tracks)", p.name, p.track_ids.len()));
                    }
                    Ok(ToolOutcome::NeedsConfirm(WriteAction::Reorder { playlist: p.id, track_ids: ids }))
                }
            }
        }
        other => Err(format!("unknown tool {other}")),
    })();
    result.unwrap_or_else(ToolOutcome::Error)
}

/// The same tracks, as many times each, in any order.
fn same_tracks(a: &[i64], b: &[i64]) -> bool {
    let (mut a, mut b) = (a.to_vec(), b.to_vec());
    a.sort_unstable();
    b.sort_unstable();
    a == b
}

fn once_each(ids: &[i64]) -> Result<(), String> {
    let mut seen = HashSet::new();
    let twice: Vec<i64> = ids.iter().copied().filter(|id| !seen.insert(*id)).collect();
    if twice.is_empty() { Ok(()) } else { Err(format!("track ids listed more than once: {twice:?}")) }
}

fn search(ix: &Snapshot, args: &Value) -> Result<Value, String> {
    let text = args.get("text").and_then(Value::as_str).unwrap_or("").to_lowercase();
    // A filter that cannot be read is an error, not a search of everything.
    let mut keys = HashSet::new();
    for k in str_list(args, "keys") {
        keys.insert(set_planner::camelot_neighbours(&k, &["same"]).pop().ok_or_else(|| format!("cannot read the key {k:?}"))?);
    }
    if let Some(k) = args.get("compatible_with_key").and_then(Value::as_str) {
        let rel = str_list(args, "relations");
        let rel: Vec<&str> = if rel.is_empty() { vec!["same", "+1", "-1", "relative"] } else { rel.iter().map(String::as_str).collect() };
        let near = set_planner::camelot_neighbours(k, &rel);
        if near.is_empty() {
            return Err(format!("cannot read the key {k:?}"));
        }
        keys.extend(near);
    }
    let lower = |v: Vec<String>| v.into_iter().map(|s| s.to_lowercase()).collect::<Vec<_>>();
    let genres = lower(str_list(args, "genres"));
    let labels = lower(str_list(args, "labels"));
    let (bmin, bmax) = (num(args, "bpm_min"), num(args, "bpm_max"));
    let (emin, emax) = (num(args, "energy_min"), num(args, "energy_max"));
    let rating = args.get("rating_min").and_then(Value::as_u64).unwrap_or(0) as u8;
    let member = |key: &str| -> Result<Option<HashSet<i64>>, String> {
        match args.get(key).and_then(Value::as_i64) {
            Some(id) => Ok(Some(ix.playlist(id)?.track_ids.iter().copied().collect())),
            None => Ok(None),
        }
    };
    let (inside, outside) = (member("in_playlist")?, member("not_in_playlist")?);
    let exclude: HashSet<i64> = id_list(args, "exclude_ids").into_iter().collect();
    let energy_filter = emin.is_some() || emax.is_some();
    let mut unknown_energy = 0;
    let mut hits: Vec<&Track> = ix
        .tracks
        .iter()
        .filter(|t| {
            // Not the comment: the DJ's notes stay out of reach, even by probing.
            let hay = format!("{} {} {} {}", t.title, t.artist, t.label, t.genre).to_lowercase();
            (text.is_empty() || text.split_whitespace().all(|w| hay.contains(w)))
                && bmin.is_none_or(|b| t.bpm >= b)
                && bmax.is_none_or(|b| t.bpm <= b && t.bpm > 0.0)
                && (keys.is_empty() || keys.contains(&key_of(t)))
                && (genres.is_empty() || genres.iter().any(|g| t.genre.to_lowercase().contains(g)))
                && (labels.is_empty() || labels.iter().any(|l| t.label.to_lowercase().contains(l)))
                && t.rating >= rating
                && inside.as_ref().is_none_or(|s| s.contains(&t.id))
                && outside.as_ref().is_none_or(|s| !s.contains(&t.id))
                && !exclude.contains(&t.id)
        })
        .filter(|t| {
            if !energy_filter {
                return true;
            }
            match energy_of(t) {
                Some(e) => emin.is_none_or(|m| e >= m) && emax.is_none_or(|m| e <= m),
                None => {
                    unknown_energy += 1;
                    false
                }
            }
        })
        .collect();
    match args.get("sort").and_then(Value::as_str).unwrap_or("bpm") {
        "energy" => hits.sort_by(|a, b| energy_of(b).unwrap_or(0.0).total_cmp(&energy_of(a).unwrap_or(0.0))),
        "key" => hits.sort_by_key(|t| set_planner::camelot(&t.key).map_or((99, false), |k| k)),
        "title" => hits.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
        "added" => hits.sort_by(|a, b| b.date_added.cmp(&a.date_added)),
        _ => hits.sort_by(|a, b| a.bpm.total_cmp(&b.bpm)),
    }
    let limit = args.get("limit").and_then(Value::as_u64).map_or(DEFAULT_LIMIT, |n| (n as usize).clamp(1, MAX_LIMIT));
    let total = hits.len();
    let mut out = json!({
        "total": total,
        "returned": total.min(limit),
        "more": total.saturating_sub(limit),
        "tracks": hits.iter().take(limit).map(|t| track_json(t)).collect::<Vec<_>>(),
    });
    if unknown_energy > 0 {
        out["energy_unknown"] = json!(unknown_energy);
    }
    Ok(out)
}

/// Tracks of `track_ids` or `playlist_id`, in order.
fn set_tracks<'a>(ix: &'a Snapshot, args: &Value) -> Result<Vec<&'a Track>, String> {
    let ids = match args.get("playlist_id").and_then(Value::as_i64) {
        Some(id) => ix.list(id)?.track_ids.clone(),
        None => id_list(args, "track_ids"),
    };
    let (_, missing) = ix.known(&ids);
    if !missing.is_empty() {
        return Err(format!("unknown track ids: {missing:?}"));
    }
    let tracks: Vec<&Track> = ids.iter().filter_map(|id| ix.track(*id)).collect();
    if tracks.len() < 2 {
        return Err("a set needs at least two tracks".into());
    }
    Ok(tracks)
}

fn pool(tracks: &[&Track], ctx: &ToolCtx) -> Vec<PlanTrack> {
    tracks
        .iter()
        .map(|t| {
            let mut p = (ctx.plan_track)(t);
            if let Some(e) = energy_of(t) {
                p.energy = e;
            }
            p
        })
        .collect()
}

fn transitions_json(ix: &Snapshot, plan: &set_planner::SetPlan) -> Vec<Value> {
    plan.transitions
        .iter()
        .map(|tr| {
            let title = |id: i64| ix.track(id).map_or(String::new(), |t| t.title.clone());
            json!({
                "from": tr.from, "from_title": title(tr.from),
                "to": tr.to, "to_title": title(tr.to),
                "key_relation": tr.key_relation, "key_ok": tr.key_ok,
                "bpm_change_percent": (tr.pitch_percent * 10.0).round() / 10.0, "tempo_ok": tr.tempo_ok,
                "energy_step": (tr.energy_step * 10.0).round() / 10.0,
                "technique": tr.technique.id(),
                "tips": tr.tips,
            })
        })
        .collect()
}

fn analyze(ix: &Snapshot, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
    let tracks = set_tracks(ix, args)?;
    let plan = set_planner::plan_in_order(&pool(&tracks, ctx), &Params { minutes: 0.0, level: Level::Advanced, curve: Curve::PeakTime });
    let problems: Vec<String> = plan
        .transitions
        .iter()
        .enumerate()
        .filter_map(|(i, tr)| {
            let mut p = Vec::new();
            if !tr.key_ok {
                p.push(format!("keys clash ({})", tr.key_relation));
            }
            if !tr.tempo_ok {
                p.push(format!("tempo jump {:+.1} %", tr.pitch_percent));
            }
            if tr.energy_step.abs() >= 3.0 {
                p.push(format!("energy step {:+.1}", tr.energy_step));
            }
            (!p.is_empty()).then(|| format!("transition {}: {}", i + 1, p.join(", ")))
        })
        .collect();
    Ok(json!({
        "tracks": tracks.len(),
        "minutes": (tracks.iter().map(|t| t.duration).sum::<f64>() / 60.0).round(),
        "transitions": transitions_json(ix, &plan),
        "problems": problems,
    }))
}

fn suggest(ix: &Snapshot, args: &Value, ctx: &ToolCtx) -> Result<Value, String> {
    let tracks = set_tracks(ix, args)?;
    let curve = match args.get("curve").and_then(Value::as_str) {
        Some("warmup") => Curve::WarmUp,
        Some("journey") => Curve::Journey,
        Some("closing") => Curve::Closing,
        _ => Curve::PeakTime,
    };
    let minutes = num(args, "minutes").unwrap_or(0.0).max(0.0);
    let plan = set_planner::plan(&pool(&tracks, ctx), &Params { minutes, level: Level::Advanced, curve });
    Ok(json!({
        "order": plan.order,
        "left_out": plan.left_out,
        "minutes": (plan.total_seconds / 60.0).round(),
        "transitions": transitions_json(ix, &plan),
    }))
}

/// What the DJ sees before confirming a change.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub action: WriteAction,
    /// The playlist's name (for a new one, its name).
    pub name: String,
    /// The tracks as they will be (create, add, reorder) or that go (remove).
    pub tracks: Vec<Value>,
}

impl WriteAction {
    pub fn preview(&self, ix: &Snapshot) -> Result<Preview, String> {
        let rows = |ids: &[i64]| ids.iter().filter_map(|id| ix.track(*id)).map(track_json).collect::<Vec<_>>();
        let (name, tracks) = match self {
            WriteAction::Create { name, track_ids, .. } => (name.clone(), rows(track_ids)),
            WriteAction::Add { playlist, track_ids, position } => {
                let p = ix.list(*playlist)?;
                let mut all = p.track_ids.clone();
                let at = position.unwrap_or(all.len()).min(all.len());
                all.splice(at..at, track_ids.iter().copied());
                (p.name.clone(), rows(&all))
            }
            WriteAction::Remove { playlist, track_ids } => (ix.list(*playlist)?.name.clone(), rows(track_ids)),
            WriteAction::Reorder { playlist, track_ids } => (ix.list(*playlist)?.name.clone(), rows(track_ids)),
        };
        Ok(Preview { action: self.clone(), name, tracks })
    }

    /// Make the change; returns what to tell the model.
    pub fn apply(&self, lib: &mut Library) -> Result<String, String> {
        let err = |e: library::Error| e.to_string();
        match self {
            WriteAction::Create { name, track_ids, as_set, parent } => {
                let id = lib.create_playlist(*parent, name, false, *as_set).map_err(err)?;
                lib.set_playlist_tracks(id, track_ids).map_err(err)?;
                Ok(format!("created {} \"{name}\" with id {id} and {} tracks", if *as_set { "set" } else { "playlist" }, track_ids.len()))
            }
            WriteAction::Add { playlist, track_ids, position } => {
                let ix = Snapshot::load(lib)?;
                let mut all = ix.list(*playlist)?.track_ids.clone();
                // Added by hand while the DJ was deciding: not twice.
                let new: Vec<i64> = track_ids.iter().copied().filter(|id| !all.contains(id)).collect();
                let at = position.unwrap_or(all.len()).min(all.len());
                all.splice(at..at, new);
                lib.set_playlist_tracks(*playlist, &all).map_err(err)?;
                Ok(format!("added {} tracks; it now has {}", track_ids.len(), all.len()))
            }
            WriteAction::Remove { playlist, track_ids } => {
                let ix = Snapshot::load(lib)?;
                let gone: HashSet<i64> = track_ids.iter().copied().collect();
                let all: Vec<i64> = ix.list(*playlist)?.track_ids.iter().copied().filter(|id| !gone.contains(id)).collect();
                lib.set_playlist_tracks(*playlist, &all).map_err(err)?;
                Ok(format!("removed {} tracks; it now has {}", track_ids.len(), all.len()))
            }
            WriteAction::Reorder { playlist, track_ids } => {
                // The playlist may have changed while the card waited: never
                // drop or bring back tracks by writing the old list.
                let ix = Snapshot::load(lib)?;
                if !same_tracks(track_ids, &ix.list(*playlist)?.track_ids) {
                    return Err("the playlist changed in the meantime; nothing was changed — read it again and propose a new order".into());
                }
                lib.set_playlist_tracks(*playlist, track_ids).map_err(err)?;
                Ok(format!("reordered {} tracks", track_ids.len()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> Library {
        let mut lib = Library::in_memory().unwrap();
        let rows = [
            ("Sandstorm", "Darude", "Em", 128.0, 8, "Trance", "/m/a.mp3", "secret note"),
            ("Calabria", "Enur", "8A", 126.0, 0, "Afro House", "/m/b.mp3", ""),
            ("Closer", "Ne-Yo", "Am", 129.0, 6, "House", "/m/c.mp3", ""),
            ("Red Light", "Sophie", "G", 140.0, 7, "Tech House", "/m/d.mp3", ""),
        ];
        let files = rows
            .iter()
            .map(|(title, artist, key, bpm, energy, genre, path, comment)| library::folders::NewTrack {
                path: path.to_string(),
                title: title.to_string(),
                artist: artist.to_string(),
                key: key.to_string(),
                bpm: *bpm,
                energy_tag: *energy,
                genre: genre.to_string(),
                comment: comment.to_string(),
                duration: 300.0,
                ..Default::default()
            })
            .collect();
        let r = lib.add_scan(&library::Scan { files, ..Default::default() }, 0).unwrap();
        assert_eq!(r.loose, vec![1, 2, 3, 4]);
        lib
    }

    fn plan(t: &Track) -> PlanTrack {
        PlanTrack { id: t.id, bpm: t.bpm, camelot: set_planner::camelot(&t.key), energy: 5.0, duration: t.duration, mix_out_ms: 240_000, mix_in_ms: 0, ..Default::default() }
    }

    fn run(lib: &Library, name: &str, args: Value) -> ToolOutcome {
        let view = ViewContext::default();
        let data = Snapshot::load(lib).unwrap();
        run_tool(name, &args, &ToolCtx { data: &data, plan_track: &plan, view: &view })
    }

    fn done(o: ToolOutcome) -> Value {
        match o {
            ToolOutcome::Done(s) => serde_json::from_str(&s).unwrap(),
            ToolOutcome::Error(e) => panic!("error: {e}"),
            ToolOutcome::NeedsConfirm(a) => panic!("confirm: {a:?}"),
        }
    }

    #[test]
    fn search_by_key_bpm_and_energy() {
        let l = lib();
        let r = done(run(&l, "stickwise_search_tracks", json!({"compatible_with_key": "8A", "bpm_min": 125, "bpm_max": 130})));
        let titles: Vec<&str> = r["tracks"].as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap()).collect();
        assert_eq!(titles, vec!["Calabria", "Sandstorm", "Closer"]); // 8A, Em = 9A, Am = 8A; sorted by BPM
        let r = done(run(&l, "stickwise_search_tracks", json!({"energy_min": 7})));
        assert_eq!(r["total"], 2);
        assert_eq!(r["energy_unknown"], 1);
        // Never paths or comments, and comments are not searched either.
        let r = done(run(&l, "stickwise_search_tracks", json!({"text": "secret"})));
        assert_eq!(r["total"], 0);
        let r = done(run(&l, "stickwise_search_tracks", json!({})));
        let s = r.to_string();
        assert!(!s.contains("/m/") && !s.contains("secret note"));
        // Filters that cannot be read are errors.
        assert!(matches!(run(&l, "stickwise_search_tracks", json!({"compatible_with_key": "Hm?"})), ToolOutcome::Error(_)));
        assert!(matches!(run(&l, "stickwise_search_tracks", json!({"keys": ["zz"]})), ToolOutcome::Error(_)));
        assert!(matches!(run(&l, "stickwise_search_tracks", json!({"in_playlist": 999})), ToolOutcome::Error(_)));
    }

    #[test]
    fn search_caps_results() {
        let l = lib();
        let r = done(run(&l, "stickwise_search_tracks", json!({"limit": 1})));
        assert_eq!((r["returned"].as_u64(), r["more"].as_u64()), (Some(1), Some(3)));
        let r = done(run(&l, "stickwise_search_tracks", json!({"limit": 100000})));
        assert_eq!(r["returned"], 4);
    }

    #[test]
    fn unknown_ids_are_errors_and_writes_wait_for_confirmation() {
        let mut l = lib();
        assert!(matches!(run(&l, "stickwise_get_playlist", json!({"id": 99})), ToolOutcome::Error(_)));
        assert!(matches!(run(&l, "stickwise_create_playlist", json!({"name": "X", "track_ids": [1, 77]})), ToolOutcome::Error(_)));
        let ToolOutcome::NeedsConfirm(action) = run(&l, "stickwise_create_playlist", json!({"name": "Peak 1", "track_ids": [2, 1, 3]})) else { panic!() };
        assert!(l.playlists().unwrap().is_empty(), "nothing written before confirming");
        let preview = action.preview(&Snapshot::load(&l).unwrap()).unwrap();
        assert_eq!(preview.tracks.len(), 3);
        action.apply(&mut l).unwrap();
        let p = &l.playlists().unwrap()[0];
        assert_eq!((p.name.as_str(), p.is_set, p.track_ids.clone()), ("Peak 1", true, vec![2, 1, 3]));
        // Reorder must be a permutation.
        assert!(matches!(run(&l, "stickwise_reorder", json!({"playlist_id": p.id, "track_ids": [1, 2]})), ToolOutcome::Error(_)));
        // No duplicates, nothing added twice.
        assert!(matches!(run(&l, "stickwise_create_playlist", json!({"name": "D", "track_ids": [1, 1]})), ToolOutcome::Error(_)));
        assert!(matches!(run(&l, "stickwise_add_tracks", json!({"playlist_id": p.id, "track_ids": [1]})), ToolOutcome::Error(_)));
        // A reorder approved after the DJ changed the set changes nothing.
        let pid = p.id;
        let ToolOutcome::NeedsConfirm(reorder) = run(&l, "stickwise_reorder", json!({"playlist_id": pid, "track_ids": [3, 2, 1]})) else { panic!() };
        l.set_playlist_tracks(pid, &[2, 1, 3, 4]).unwrap();
        assert!(reorder.apply(&mut l).is_err());
        assert_eq!(l.playlists().unwrap()[0].track_ids, vec![2, 1, 3, 4]);
    }

    #[test]
    fn analyses_a_set() {
        let l = lib();
        let r = done(run(&l, "stickwise_analyze_set", json!({"track_ids": [2, 3, 4]})));
        let tr = r["transitions"].as_array().unwrap();
        assert_eq!(tr.len(), 2);
        assert_eq!(tr[0]["key_relation"], "same"); // 8A -> Am (8A)
        assert!(r["problems"].as_array().unwrap().iter().any(|p| p.as_str().unwrap().contains("transition 2")));
    }
}
