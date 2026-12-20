//! The whole set as audio: one renderer for listening and for export, so
//! both sound the same.
//!
//! Per deck: stretch → level gain → isolator → filter → fader → echo (after
//! the fader, so an echo out keeps ringing). The decks are summed and go
//! through the limiter. Curves are read every block at the outgoing
//! track's beat.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

use crate::EngineError;
use crate::beats::BeatMap;
use crate::deck::Deck;
use crate::doc::{DeckState, MixDoc};
use crate::dsp::echo::Echo;
use crate::dsp::filter::DjFilter;
use crate::dsp::isolator::Isolator;
use crate::dsp::limiter::Limiter;
use crate::dsp::db_to_gain;
use crate::timeline::{Timeline, beat_map};

/// Where a transition's outgoing curves start: its start, or its earliest
/// curve point before it.
fn earliest_beat(t: &crate::doc::MixTransition) -> f64 {
    t.earliest_beat()
}

/// A seek starts this much earlier and throws it away, so filters, echo and
/// stretcher are warm and the seek sounds like playing through.
pub const PREROLL_SECS: f64 = 2.0;
/// Decks are opened this long before they come in.
const OPEN_AHEAD_SECS: f64 = 3.0;
/// Curves are read once per block.
const BLOCK: usize = 64;

/// One playing segment's deck and effects.
struct Chain {
    segment: usize,
    deck: Option<Deck>,
    iso: Isolator,
    filter: DjFilter,
    echo: Echo,
    volume: f32,
    /// The deck was positioned for this set frame (opened ahead of time).
    started: bool,
    /// Its deck is being opened on the helper thread.
    waiting: bool,
    /// It came in before its deck was ready (counted once).
    late: bool,
}

/// A deck to open on the helper thread, positioned at `at` (track seconds).
struct OpenReq {
    generation: u64,
    segment: usize,
    track: usize,
    path: String,
    rate: u32,
    at: f64,
    ratio: f64,
}

struct OpenDone {
    generation: u64,
    segment: usize,
    track: usize,
    result: Result<Deck, EngineError>,
}

/// The helper thread that opens decks while the set plays.
struct Opener {
    tx: mpsc::Sender<OpenReq>,
    rx: mpsc::Receiver<OpenDone>,
    /// The renderer's generation: requests from an older one are skipped unopened.
    current: Arc<AtomicU64>,
}

impl Opener {
    fn start() -> Opener {
        let (tx, req_rx) = mpsc::channel::<OpenReq>();
        let (done_tx, rx) = mpsc::channel::<OpenDone>();
        let current = Arc::new(AtomicU64::new(0));
        let gen_now = current.clone();
        std::thread::Builder::new()
            .name("set-mix-opener".into())
            .spawn(move || {
                for r in req_rx {
                    if r.generation != gen_now.load(Ordering::Acquire) {
                        continue;
                    }
                    let result = Deck::new(Path::new(&r.path), r.rate).and_then(|mut d| d.seek(r.at, r.ratio).map(|()| d));
                    let done = OpenDone { generation: r.generation, segment: r.segment, track: r.track, result };
                    if done_tx.send(done).is_err() {
                        break;
                    }
                }
            })
            .expect("opener thread");
        Opener { tx, rx, current }
    }
}

pub struct Renderer {
    doc: MixDoc,
    timeline: Timeline,
    maps: Vec<BeatMap>,
    rate: u32,
    /// Set frame of the next output frame.
    pos: u64,
    chains: Vec<Chain>,
    limiter: Limiter,
    buf: Vec<f32>,
    /// Files that could not be opened (track index), each reported once.
    pub failed: Vec<(usize, String)>,
    /// Loop region (set frames, start < end).
    looping: Option<(u64, u64)>,
    /// Frames handed out by `render` since the last `seek`.
    rendered: u64,
    /// Loop jumps since the last `seek`: (rendered frames when it jumped, set seconds jumped to).
    jumps: Vec<(u64, f64)>,
    opener: Option<Opener>,
    /// Bumped whenever the chains are dropped, so late helper results are ignored.
    generation: u64,
    /// Decks that were not ready when their track came in.
    pub late_opens: u32,
    /// Rendering a seek's pre-roll: decks are opened in line, not on the helper.
    prerolling: bool,
}

impl Renderer {
    pub fn new(doc: MixDoc, out_rate: u32) -> Result<Renderer, EngineError> {
        if doc.tracks.is_empty() {
            return Err(EngineError::Open("empty set".into()));
        }
        let timeline = Timeline::build(&doc);
        let maps = doc.tracks.iter().map(beat_map).collect();
        Ok(Renderer {
            doc,
            timeline,
            maps,
            rate: out_rate,
            pos: 0,
            chains: Vec::new(),
            limiter: Limiter::new(out_rate as f32),
            buf: vec![0.0; BLOCK * 2],
            failed: Vec::new(),
            looping: None,
            rendered: 0,
            jumps: Vec::new(),
            opener: None,
            generation: 0,
            late_opens: 0,
            prerolling: false,
        })
    }

    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Set time of the next frame (seconds).
    pub fn position(&self) -> f64 {
        self.pos as f64 / self.rate as f64
    }

    fn frame(&self, secs: f64) -> u64 {
        (secs.max(0.0) * self.rate as f64).round() as u64
    }

    /// Jump to a set time; the next frame rendered is that moment.
    pub fn seek(&mut self, set_secs: f64) {
        self.rendered = 0;
        self.jumps.clear();
        self.reposition(set_secs);
    }

    /// Play `region` (set seconds) over and over; clamped to the set, `None`
    /// (or a region under 0.1 s) plays straight on.
    pub fn set_loop(&mut self, region: Option<(f64, f64)>) {
        let total = self.timeline.total;
        self.looping = region
            .map(|(a, b)| (a.clamp(0.0, total), b.clamp(0.0, total)))
            .filter(|(a, b)| b - a >= 0.1)
            .map(|(a, b)| (self.frame(a), self.frame(b)));
    }

    /// Loop jumps since the last call: (frames rendered since the last seek
    /// when it jumped, set seconds it jumped to).
    pub fn loop_jumps(&mut self) -> Vec<(u64, f64)> {
        std::mem::take(&mut self.jumps)
    }

    /// Open decks that come in later on a helper thread (for live playback,
    /// where a slow disk must not stall the audio). Off: opened in line, as
    /// export and tests want.
    pub fn set_background_open(&mut self, on: bool) {
        self.opener = if on { self.opener.take().or_else(|| Some(Opener::start())) } else { None };
    }

    fn bump_generation(&mut self) {
        self.generation += 1;
        if let Some(op) = &self.opener {
            op.current.store(self.generation, Ordering::Release);
        }
    }

    fn reposition(&mut self, set_secs: f64) {
        self.chains.clear();
        self.bump_generation();
        self.prerolling = true;
        self.limiter.reset();
        let target = self.frame(set_secs);
        self.pos = self.frame(set_secs - PREROLL_SECS).min(target);
        let mut scratch = vec![0.0; BLOCK * 2];
        while self.pos < target {
            let n = ((target - self.pos) as usize).min(BLOCK);
            self.render_block(&mut scratch[..n * 2]);
        }
        self.prerolling = false;
    }

    /// Swap in an edited set, keeping the position.
    pub fn update_doc(&mut self, doc: MixDoc) {
        let at = self.position();
        self.set_doc(doc);
        self.seek(at);
    }

    /// Swap in an edited set without repositioning; the caller seeks next.
    pub fn set_doc(&mut self, doc: MixDoc) {
        self.maps = doc.tracks.iter().map(beat_map).collect();
        self.timeline = Timeline::build(&doc);
        self.doc = doc;
        self.chains.clear();
        self.bump_generation();
        // The loop stays, clamped to the new length.
        let rate = self.rate as f64;
        let region = self.looping.map(|(a, b)| (a as f64 / rate, b as f64 / rate));
        self.set_loop(region);
    }

    /// Title of a track of the set, for messages.
    pub fn title(&self, track: usize) -> &str {
        self.doc.tracks.get(track).map_or("?", |t| t.title.as_str())
    }

    fn total_frames(&self) -> u64 {
        self.frame(self.timeline.total)
    }

    /// Render the next frames (interleaved stereo); returns how many, 0 once
    /// the set (and any echo tail) is over.
    pub fn render(&mut self, out: &mut [f32]) -> usize {
        let frames = out.len() / 2;
        let mut done = 0;
        while done < frames {
            if let Some((start, end)) = self.looping
                && self.pos >= end
            {
                let to = start as f64 / self.rate as f64;
                self.jumps.push((self.rendered + done as u64, to));
                self.reposition(to);
            }
            if self.pos >= self.total_frames() && !self.chains.iter().any(|c| c.echo.ringing()) {
                break;
            }
            let mut n = (frames - done).min(BLOCK);
            if let Some((_, end)) = self.looping
                && self.pos < end
            {
                n = n.min((end - self.pos) as usize);
            }
            self.render_block(&mut out[done * 2..(done + n) * 2]);
            done += n;
        }
        self.rendered += done as u64;
        done
    }

    /// Deck state for a segment at set time `t`. Its outgoing transition's A
    /// curves apply from that transition's start, or from its earliest curve
    /// point if one lies before the start (an echo sent early). Until then the
    /// incoming transition's B curves apply, holding their last values once
    /// that transition is over. Beats are counted in the outgoing track of the
    /// transition concerned.
    fn deck_state(&self, segment: usize, t: f64) -> DeckState {
        let k = self.timeline.segments[segment].track;
        if let Some(out) = self.doc.transitions.get(k)
            && k < self.timeline.transitions.len()
            && let Some(beat) = self.transition_beat(k, t)
            && beat >= earliest_beat(out)
        {
            return out.a.at(beat);
        }
        if k > 0
            && let Some(inc) = self.doc.transitions.get(k - 1)
            && let Some(beat) = self.transition_beat(k - 1, t)
        {
            return inc.b.at(beat);
        }
        DeckState::NEUTRAL
    }

    /// Beat within transition `k` (from its start) at set time `t`.
    fn transition_beat(&self, k: usize, t: f64) -> Option<f64> {
        let seg = self.timeline.segments.iter().find(|s| s.track == k)?;
        let ms = seg.track_time(t) * 1000.0;
        Some(self.maps[k].beat_at(ms) - self.doc.transitions[k].start_at_beat)
    }

    fn open(&mut self, segment: usize, at_set: f64) -> Chain {
        let seg = self.timeline.segments[segment].clone();
        let track = &self.doc.tracks[seg.track];
        let rate = self.rate as f32;
        // The helper only for decks coming in seconds from now, not within a pre-roll.
        let ahead = at_set < seg.set_start && !self.prerolling;
        if ahead && let Some(op) = &self.opener {
            let req = OpenReq {
                generation: self.generation,
                segment,
                track: seg.track,
                path: track.path.clone(),
                rate: self.rate,
                at: seg.track_start,
                ratio: seg.ratio,
            };
            if op.tx.send(req).is_ok() {
                return Chain {
                    segment,
                    deck: None,
                    iso: Isolator::new(rate),
                    filter: DjFilter::new(rate),
                    echo: Echo::new(rate),
                    volume: self.deck_state(segment, seg.set_start).volume,
                    started: false,
                    waiting: true,
                    late: false,
                };
            }
        }
        let deck = match Deck::new(Path::new(&track.path), self.rate) {
            Ok(mut d) => match d.seek(seg.track_time(at_set.max(seg.set_start)), seg.ratio) {
                Ok(()) => Some(d),
                Err(e) => {
                    self.fail(seg.track, e);
                    None
                }
            },
            Err(e) => {
                self.fail(seg.track, e);
                None
            }
        };
        Chain {
            segment,
            deck,
            iso: Isolator::new(rate),
            filter: DjFilter::new(rate),
            echo: Echo::new(rate),
            volume: self.deck_state(segment, at_set.max(seg.set_start)).volume,
            started: at_set > seg.set_start,
            waiting: false,
            late: false,
        }
    }

    /// Hand decks the helper finished to their chains.
    fn collect_opened(&mut self) {
        let Some(op) = &self.opener else { return };
        let mut done = Vec::new();
        loop {
            match op.rx.try_recv() {
                Ok(d) => done.push(d),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    // The helper is gone: open in line from now on; waiting decks are reopened.
                    self.opener = None;
                    self.chains.retain(|c| !c.waiting);
                    break;
                }
            }
        }
        let now = self.position();
        for d in done {
            if d.generation != self.generation {
                continue;
            }
            match d.result {
                Ok(mut deck) => {
                    let seg = self.timeline.segments[d.segment].clone();
                    // Arrived after its track came in: catch up to where it should be.
                    if now > seg.set_start
                        && let Err(e) = deck.seek(seg.track_time(now), seg.ratio)
                    {
                        self.fail(d.track, e);
                        continue;
                    }
                    if let Some(c) = self.chains.iter_mut().find(|c| c.segment == d.segment && c.waiting) {
                        c.deck = Some(deck);
                        c.waiting = false;
                    }
                }
                Err(e) => {
                    if let Some(c) = self.chains.iter_mut().find(|c| c.segment == d.segment) {
                        c.waiting = false;
                    }
                    self.fail(d.track, e);
                }
            }
        }
    }

    fn fail(&mut self, track: usize, e: EngineError) {
        if !self.failed.iter().any(|f| f.0 == track) {
            self.failed.push((track, e.to_string()));
        }
    }

    fn render_block(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let frames = out.len() / 2;
        let t0 = self.position();
        let t1 = (self.pos + frames as u64) as f64 / self.rate as f64;

        self.collect_opened();
        // Open decks coming in soon (positioned at their start), and the ones
        // already playing (after a seek).
        for s in 0..self.timeline.segments.len() {
            let seg = &self.timeline.segments[s];
            let soon = seg.set_start < t1 + OPEN_AHEAD_SECS && seg.set_end > t0;
            if soon && !self.chains.iter().any(|c| c.segment == s) {
                let chain = self.open(s, t0);
                self.chains.push(chain);
            }
        }

        let bpm_of = |track: usize, tl: &Timeline| tl.set_bpm.get(track).copied().unwrap_or(120.0);
        let mut chains = std::mem::take(&mut self.chains);
        for c in &mut chains {
            let seg = self.timeline.segments[c.segment].clone();
            // Frames of this block inside the segment.
            let from = if seg.set_start > t0 { self.frame(seg.set_start).saturating_sub(self.pos) as usize } else { 0 };
            let to = if seg.set_end < t1 { self.frame(seg.set_end).saturating_sub(self.pos) as usize } else { frames };
            let (from, to) = (from.min(frames), to.min(frames));
            let st = self.deck_state(c.segment, (t0 + t1) / 2.0);
            let gain = db_to_gain(self.doc.tracks[seg.track].gain_db);
            let buf = &mut self.buf[..frames * 2];
            buf.fill(0.0);
            if from < to {
                if c.waiting && !c.late {
                    c.late = true;
                    self.late_opens += 1;
                }
                if let Some(deck) = c.deck.as_mut() {
                    if !c.started {
                        c.started = true;
                    }
                    deck.render(&mut buf[from * 2..to * 2], seg.ratio);
                }
                for v in buf.iter_mut() {
                    *v *= gain;
                }
                c.iso.process(buf, st.low, st.mid, st.high);
                c.filter.process(buf, st.filter);
                let (v0, v1) = (c.volume, st.volume);
                let n = frames as f32;
                for (i, f) in buf.chunks_exact_mut(2).enumerate() {
                    let g = v0 + (v1 - v0) * (i + 1) as f32 / n;
                    f[0] *= g;
                    f[1] *= g;
                }
                c.volume = v1;
            }
            let beat_secs = 60.0 / bpm_of(seg.track, &self.timeline) as f32;
            let send = if from < to { st.echo } else { 0.0 };
            c.echo.process(buf, send, beat_secs);
            for (o, v) in out.iter_mut().zip(buf.iter()) {
                *o += *v;
            }
        }
        // Done with segments that ended and stopped ringing.
        chains.retain(|c| self.timeline.segments[c.segment].set_end > t1 || c.echo.ringing());
        self.chains = chains;
        self.limiter.process(out);
        self.pos += frames as u64;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::decode::tests::write_wav;
    use crate::doc::{MixTrack, MixTransition, TempoMode};
    use crate::technique::curves_for;
    use analysis::set_planner::Technique;

    const RATE: u32 = 44_100;

    /// 20 s of a sine at `freq`, beats at 120 BPM.
    pub(crate) fn tone(dir: &Path, name: &str, freq: f32) -> MixTrack {
        let path = dir.join(name);
        write_wav(&path, 2, RATE * 20, |i, _| (i as f32 * freq * std::f32::consts::TAU / RATE as f32).sin() * 0.3);
        MixTrack {
            id: 0,
            title: name.into(),
            artist: String::new(),
            path: path.display().to_string(),
            bpm: 120.0,
            beats: (0..40).map(|k| (k * 500, (k % 4 + 1) as u16)).collect(),
            duration: 20.0,
            gain_db: 0.0,
            start_beat: 0.0,
        }
    }

    pub(crate) fn doc(dir: &Path) -> MixDoc {
        let (a, b) = curves_for(Technique::LongBlend, 4, None);
        MixDoc {
            tracks: vec![tone(dir, "a.wav", 220.0), tone(dir, "b.wav", 330.0)],
            transitions: vec![MixTransition {
                technique: "long-blend".into(),
                start_at_beat: 16.0, // 8 s
                cue_in_beat: 0.0,
                bars: 4, // 16 beats = 8 s
                key_beat: None,
                tempo_mode: TempoMode::Hold,
                a,
                b,
                edited: false,
            }],
        }
    }

    fn render_all(r: &mut Renderer) -> Vec<f32> {
        let mut all = Vec::new();
        let mut chunk = vec![0.0; 1024 * 2];
        loop {
            let n = r.render(&mut chunk);
            if n == 0 {
                break;
            }
            all.extend_from_slice(&chunk[..n * 2]);
        }
        all
    }

    /// Strength of `freq` in a stretch of left-channel frames (Goertzel).
    fn power(frames: &[f32], freq: f32) -> f32 {
        let w = 2.0 * std::f32::consts::PI * freq / RATE as f32;
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        let l: Vec<f32> = frames.iter().step_by(2).copied().collect();
        for x in &l {
            let s0 = x + 2.0 * w.cos() * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        ((s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2).sqrt()) / l.len() as f32
    }

    fn second(all: &[f32], at: f32) -> &[f32] {
        let i = (at * RATE as f32) as usize * 2;
        &all[i..i + RATE as usize * 2]
    }

    #[test]
    fn plays_the_set_through_the_transition() {
        let d = tempfile::tempdir().unwrap();
        let mut r = Renderer::new(doc(d.path()), RATE).unwrap();
        // 8 s of A, 8 s blend, then B from its 8th second to its end (20 s).
        assert!((r.timeline().total - 28.0).abs() < 1e-9);
        let all = render_all(&mut r);
        assert!((all.len() as f64 / 2.0 / RATE as f64 - 28.0).abs() < 0.01);
        let (a, b) = (220.0, 330.0);
        assert!(power(second(&all, 3.0), a) > 10.0 * power(second(&all, 3.0), b));
        assert!(power(second(&all, 20.0), b) > 10.0 * power(second(&all, 20.0), a));
        // Halfway through the blend both play.
        let mid = second(&all, 11.5);
        assert!(power(mid, a) > 0.02 && power(mid, b) > 0.02);
        assert!(all.iter().all(|v| v.abs() <= crate::dsp::limiter::CEILING + 1e-6));
    }

    #[test]
    fn seeking_sounds_like_playing_through() {
        let d = tempfile::tempdir().unwrap();
        let mut r = Renderer::new(doc(d.path()), RATE).unwrap();
        let all = render_all(&mut r);
        for at in [0.5, 5.0, 9.0, 12.25, 15.9, 19.0, 26.0] {
            r.seek(at);
            let mut got = vec![0.0; RATE as usize * 2];
            r.render(&mut got);
            let want = second(&all, at as f32);
            let diff: f32 = got.iter().zip(want).map(|(g, w)| (g - w) * (g - w)).sum::<f32>() / got.len() as f32;
            let db = 10.0 * diff.max(1e-20).log10();
            assert!(db < -50.0, "at {at}: {db} dB");
        }
    }

    #[test]
    fn seeking_a_stretched_track_keeps_its_level() {
        let d = tempfile::tempdir().unwrap();
        let mut doc = doc(d.path());
        // B at 124 BPM, held at 120: stretched by 3 %.
        doc.tracks[1].bpm = 124.0;
        doc.tracks[1].beats = (0..41).map(|k| ((k as f64 * 60_000.0 / 124.0).round() as u32, (k % 4 + 1) as u16)).collect();
        let mut r = Renderer::new(doc, RATE).unwrap();
        let all = render_all(&mut r);
        for at in [12.25, 19.0, 24.0] {
            r.seek(at);
            let mut got = vec![0.0; RATE as usize * 2];
            r.render(&mut got);
            let want = second(&all, at as f32);
            let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
            let db = 20.0 * (rms(&got) / rms(want)).log10();
            assert!(db.abs() < 0.5, "at {at}: {db} dB");
            assert!((power(&got, 330.0) / power(want, 330.0) - 1.0).abs() < 0.1, "at {at}");
        }
    }

    #[test]
    fn curves_reach_before_and_hold_after() {
        use crate::doc::{Curve, Shape};
        let d = tempfile::tempdir().unwrap();
        let mut doc = doc(d.path());
        doc.tracks.push(tone(d.path(), "c.wav", 440.0));
        let mut second = doc.transitions[0].clone();
        second.start_at_beat = 24.0;
        doc.transitions.push(second);
        // Echo sent 4 beats early in transition 0; B's low left at -6 dB after it.
        doc.transitions[0].a.echo = Curve::new(&[(-4.0, 1.0, Shape::Hold)]);
        doc.transitions[0].b.low = Curve::new(&[(0.0, -60.0, Shape::Hold), (8.0, -6.0, Shape::Linear)]);
        let r = Renderer::new(doc, RATE).unwrap();
        let (s0, e0) = r.timeline().transitions[0];
        // 2 beats (1 s at 120 BPM) before transition 0 starts: echo already on.
        assert_eq!(r.deck_state(0, s0 - 1.0).echo, 1.0);
        assert_eq!(r.deck_state(0, s0 - 3.0).echo, 0.0);
        // B well after transition 0: still -6 dB on the low band…
        let (s1, _) = r.timeline().transitions[1];
        assert!(s1 > e0 + 1.0);
        assert_eq!(r.deck_state(1, (e0 + s1) / 2.0).low, -6.0);
        // …until its own outgoing transition takes over.
        assert_eq!(r.deck_state(1, s1 + 0.1).low, 0.0);
    }

    #[test]
    fn loops_seamlessly() {
        let d = tempfile::tempdir().unwrap();
        let mut r = Renderer::new(doc(d.path()), RATE).unwrap();
        r.set_loop(Some((5.0, 7.0)));
        r.seek(5.0);
        let mut out = vec![0.0; RATE as usize * 5 * 2];
        assert_eq!(r.render(&mut out), RATE as usize * 5);
        let jumps = r.loop_jumps();
        assert_eq!(jumps.len(), 2);
        assert_eq!(jumps[0], (2 * RATE as u64, 5.0));
        // The second pass sounds like the first.
        let half = RATE as usize / 2 * 2;
        let (first, second) = (&out[..half], &out[2 * RATE as usize * 2..2 * RATE as usize * 2 + half]);
        let diff = first.iter().zip(second).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() / half as f32;
        assert!(10.0 * diff.max(1e-20).log10() < -40.0);
    }

    #[test]
    fn an_edit_keeps_the_position_and_plays_the_new_curves() {
        let d = tempfile::tempdir().unwrap();
        let mut r = Renderer::new(doc(d.path()), RATE).unwrap();
        r.seek(10.0);
        let mut edited = doc(d.path());
        edited.transitions[0].b.volume = crate::doc::Curve::new(&[(0.0, 0.0, crate::doc::Shape::Hold)]);
        let at = r.position();
        r.set_doc(edited);
        r.seek(at);
        assert_eq!(r.position(), 10.0);
        let mut out = vec![0.0; RATE as usize * 2];
        r.render(&mut out);
        // B is muted by the edit: only A's 220 Hz is heard in the blend.
        assert!(power(&out, 330.0) < 0.1 * power(&out, 220.0));
    }

    #[test]
    fn a_loop_past_the_end_is_clamped() {
        let d = tempfile::tempdir().unwrap();
        let mut r = Renderer::new(doc(d.path()), RATE).unwrap();
        r.set_loop(Some((25.0, 99.0)));
        r.seek(25.0);
        let mut out = vec![0.0; RATE as usize * 8 * 2];
        assert_eq!(r.render(&mut out), RATE as usize * 8, "never runs out while looping");
        assert!(r.loop_jumps().iter().all(|j| j.1 == 25.0));
    }

    #[test]
    fn background_opening_sounds_the_same() {
        let d = tempfile::tempdir().unwrap();
        let all = render_all(&mut Renderer::new(doc(d.path()), RATE).unwrap());
        let mut r = Renderer::new(doc(d.path()), RATE).unwrap();
        r.set_background_open(true);
        let mut got = Vec::new();
        let mut chunk = vec![0.0; RATE as usize / 2 * 2];
        loop {
            let n = r.render(&mut chunk);
            if n == 0 {
                break;
            }
            got.extend_from_slice(&chunk[..n * 2]);
            // Real playback leaves the helper seconds; a test gives it a moment.
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(r.late_opens, 0);
        // Chunk sizes differ, so the last block may run a few frames longer.
        assert!(got.len().abs_diff(all.len()) <= 64 * 2);
        let n = got.len().min(all.len());
        let diff = got[..n].iter().zip(&all[..n]).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() / n as f32;
        assert!(10.0 * diff.max(1e-20).log10() < -50.0);
    }

    #[test]
    fn seeking_into_a_transition_with_background_opening_stays_in_sync() {
        let d = tempfile::tempdir().unwrap();
        let mut sync = Renderer::new(doc(d.path()), RATE).unwrap();
        let mut bg = Renderer::new(doc(d.path()), RATE).unwrap();
        bg.set_background_open(true);
        for at in [7.5, 8.5, 9.9] {
            sync.seek(at);
            bg.seek(at);
            let mut a = vec![0.0; RATE as usize * 2];
            let mut b = vec![0.0; RATE as usize * 2];
            sync.render(&mut a);
            bg.render(&mut b);
            let diff = a.iter().zip(&b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>() / a.len() as f32;
            assert!(10.0 * diff.max(1e-20).log10() < -50.0, "at {at}");
        }
    }

    #[test]
    fn missing_file_plays_silence_and_is_reported() {
        let d = tempfile::tempdir().unwrap();
        let mut doc = doc(d.path());
        doc.tracks[1].path = "/nope/b.wav".into();
        let mut r = Renderer::new(doc, RATE).unwrap();
        let all = render_all(&mut r);
        assert!(!all.is_empty());
        assert_eq!(r.failed.len(), 1);
        assert_eq!(r.failed[0].0, 1);
    }
}
