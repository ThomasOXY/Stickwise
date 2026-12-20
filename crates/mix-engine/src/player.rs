//! Real-time playback of a set on the default output device.
//!
//! A render thread runs the [`Renderer`] half a second ahead into a lock-free
//! ring; the CoreAudio callback only copies from it (no locks, no
//! allocation). Seeking flushes the ring first, so no audio from the old
//! position slips out.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rtrb::{Consumer, Producer, RingBuffer};

use crate::EngineError;
use crate::doc::MixDoc;
use crate::render::Renderer;

/// Audio rendered ahead of what is heard: covers a deck opening on a disk
/// that has to spin up.
const AHEAD_SECS: f64 = 1.0;
const POSITION_EVERY: Duration = Duration::from_millis(33);
const CHUNK: usize = 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    Position { secs: f64 },
    Ended,
    Underrun { count: u32 },
    Error(String),
}

enum Cmd {
    Play,
    Pause,
    Seek(f64),
    Update(MixDoc),
    Loop(Option<(f64, f64)>),
    Stop,
}

/// What the render thread and the audio callback share.
#[derive(Default)]
struct Shared {
    playing: AtomicBool,
    /// Set by the render thread, cleared by the callback once the ring is empty.
    flush: AtomicBool,
    /// Frames the callback handed out since the last flush.
    played: AtomicU64,
    underruns: AtomicU32,
    /// The renderer has nothing more; what is left in the ring is the end.
    finished: AtomicBool,
    /// The output device failed (unplugged …); set by its error callback.
    device_failed: AtomicBool,
}

/// The audio callback's work: copy stereo frames out of the ring into
/// `out` (interleaved, `channels` per frame), silence when paused or short.
fn consume(shared: &Shared, ring: &mut Consumer<f32>, out: &mut [f32], channels: usize) {
    if shared.flush.load(Ordering::Acquire) {
        while ring.pop().is_ok() {}
        shared.played.store(0, Ordering::Release);
        shared.flush.store(false, Ordering::Release);
    }
    let frames = out.len() / channels;
    let playing = shared.playing.load(Ordering::Acquire);
    let mut n = 0;
    if playing {
        let have = ring.slots() / 2;
        n = have.min(frames);
        if let Ok(chunk) = ring.read_chunk(n * 2) {
            let (a, b) = chunk.as_slices();
            for (i, v) in a.iter().chain(b).enumerate() {
                let (frame, ch) = (i / 2, i % 2);
                if ch < channels {
                    out[frame * channels + ch] = *v;
                }
            }
            chunk.commit_all();
        }
        if channels > 2 {
            for f in out[..n * channels].chunks_exact_mut(channels) {
                f[2..].fill(0.0);
            }
        }
        // Short of audio mid-play is a dropout; right after a start or seek
        // (nothing played yet) the ring is still filling.
        if n < frames && !shared.finished.load(Ordering::Acquire) && shared.played.load(Ordering::Acquire) > 0 {
            shared.underruns.fetch_add(1, Ordering::Relaxed);
        }
        shared.played.fetch_add(n as u64, Ordering::Release);
    }
    out[n * channels..].fill(0.0);
}

/// The render thread's state: renders ahead, handles commands, reports.
struct Pump {
    renderer: Renderer,
    ring: Producer<f32>,
    shared: Arc<Shared>,
    /// Set time at the last flush.
    base: f64,
    chunk: Vec<f32>,
    ended_sent: bool,
    underruns_sent: u32,
    last_position: Instant,
    /// Loop jumps since the last flush: (frames rendered when it jumped, set seconds jumped to).
    jumps: Vec<(u64, f64)>,
}

impl Pump {
    fn new(renderer: Renderer, ring: Producer<f32>, shared: Arc<Shared>) -> Pump {
        Pump {
            renderer,
            ring,
            shared,
            base: 0.0,
            chunk: vec![0.0; CHUNK * 2],
            ended_sent: false,
            underruns_sent: 0,
            last_position: Instant::now() - POSITION_EVERY,
            jumps: Vec::new(),
        }
    }

    /// Set time of what is being heard now, following loop jumps.
    fn position(&self) -> f64 {
        let played = self.shared.played.load(Ordering::Acquire);
        let rate = self.renderer.rate() as f64;
        match self.jumps.iter().rev().find(|(at, _)| *at <= played) {
            Some(&(at, to)) => to + (played - at) as f64 / rate,
            None => self.base + played as f64 / rate,
        }
    }

    /// Empty the ring (the callback does it) and wait until it has.
    fn flush(&mut self) {
        let at = self.position();
        self.shared.flush.store(true, Ordering::Release);
        let until = Instant::now() + Duration::from_millis(300);
        while self.shared.flush.load(Ordering::Acquire) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        self.base = at;
    }

    fn seek(&mut self, secs: f64) {
        self.flush();
        self.renderer.seek(secs);
        self.jumps.clear();
        self.base = secs;
        self.shared.played.store(0, Ordering::Release);
        self.shared.finished.store(false, Ordering::Release);
        self.ended_sent = false;
    }

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Play => self.shared.playing.store(true, Ordering::Release),
            Cmd::Pause => self.shared.playing.store(false, Ordering::Release),
            Cmd::Seek(s) => self.seek(s),
            Cmd::Update(doc) => {
                let at = self.position();
                self.renderer.set_doc(doc);
                self.seek(at);
            }
            Cmd::Loop(region) => self.renderer.set_loop(region),
            Cmd::Stop => {}
        }
    }

    /// Render into free ring space. True when something was rendered.
    fn fill(&mut self) -> bool {
        if self.shared.flush.load(Ordering::Acquire) || self.shared.finished.load(Ordering::Acquire) {
            return false;
        }
        let ahead = (AHEAD_SECS * self.renderer.rate() as f64) as usize * 2;
        let mut worked = false;
        while self.ring.slots() >= CHUNK * 2 && self.ring.buffer().capacity() - self.ring.slots() < ahead {
            let n = self.renderer.render(&mut self.chunk);
            self.jumps.extend(self.renderer.loop_jumps());
            if n == 0 {
                self.shared.finished.store(true, Ordering::Release);
                break;
            }
            // There is room for a whole chunk (checked above).
            let (_, rest) = self.ring.push_partial_slice(&self.chunk[..n * 2]);
            debug_assert!(rest.is_empty());
            worked = true;
        }
        worked
    }

    fn events(&mut self, on_event: &dyn Fn(PlayerEvent)) {
        let finished = self.shared.finished.load(Ordering::Acquire);
        let drained = self.ring.buffer().capacity() == self.ring.slots();
        if finished && drained && !self.ended_sent {
            self.ended_sent = true;
            self.shared.playing.store(false, Ordering::Release);
            on_event(PlayerEvent::Position { secs: self.position() });
            on_event(PlayerEvent::Ended);
        }
        let u = self.shared.underruns.load(Ordering::Relaxed);
        if u != self.underruns_sent {
            self.underruns_sent = u;
            on_event(PlayerEvent::Underrun { count: u });
        }
        if self.shared.playing.load(Ordering::Acquire) && self.last_position.elapsed() >= POSITION_EVERY {
            self.last_position = Instant::now();
            on_event(PlayerEvent::Position { secs: self.position() });
        }
        for (track, e) in std::mem::take(&mut self.renderer.failed) {
            on_event(PlayerEvent::Error(format!("{}: {e}", self.renderer.title(track))));
        }
        if self.shared.device_failed.swap(false, Ordering::AcqRel) {
            self.shared.playing.store(false, Ordering::Release);
            on_event(PlayerEvent::Error("audio output device".into()));
        }
    }
}

fn ring(rate: u32) -> (Producer<f32>, Consumer<f32>) {
    RingBuffer::new(((AHEAD_SECS + 0.25) * rate as f64) as usize * 2)
}

/// A set playing (or paused) on the default output device.
pub struct Player {
    tx: mpsc::Sender<Cmd>,
    thread: Option<JoinHandle<()>>,
}

impl Player {
    /// Open the default output device and get ready to play `doc` from its
    /// start (paused). Events come from the render thread.
    pub fn start(doc: MixDoc, on_event: impl Fn(PlayerEvent) + Send + 'static) -> Result<Player, EngineError> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let (tx, rx) = mpsc::channel::<Cmd>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), EngineError>>();
        let thread = std::thread::Builder::new()
            .name("set-mix-player".into())
            .spawn(move || {
                let setup = || -> Result<(cpal::Stream, Pump), EngineError> {
                    let device = cpal::default_host()
                        .default_output_device()
                        .ok_or_else(|| EngineError::Device("no output device".into()))?;
                    let config = device.default_output_config().map_err(|e| EngineError::Device(e.to_string()))?;
                    if config.sample_format() != cpal::SampleFormat::F32 {
                        return Err(EngineError::Device(format!("unsupported format {:?}", config.sample_format())));
                    }
                    let config: cpal::StreamConfig = config.into();
                    let rate = config.sample_rate;
                    let channels = config.channels as usize;
                    let mut renderer = Renderer::new(doc, rate)?;
                    renderer.set_background_open(true);
                    renderer.seek(0.0);
                    let shared = Arc::new(Shared::default());
                    let (prod, mut cons) = ring(rate);
                    let cb_shared = shared.clone();
                    let err_shared = shared.clone();
                    let stream = device
                        .build_output_stream(
                            config,
                            move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
                                consume(&cb_shared, &mut cons, out, channels)
                            },
                            move |e: cpal::Error| {
                                eprintln!("set mix audio: {e}");
                                // Dropouts and a changed default device are survivable.
                                if !matches!(
                                    e.kind(),
                                    cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::DeviceChanged
                                ) {
                                    err_shared.device_failed.store(true, Ordering::Release);
                                }
                            },
                            None,
                        )
                        .map_err(|e| EngineError::Device(e.to_string()))?;
                    stream.play().map_err(|e| EngineError::Device(e.to_string()))?;
                    Ok((stream, Pump::new(renderer, prod, shared)))
                };
                let (_stream, mut pump) = match setup() {
                    Ok(v) => {
                        let _ = ready_tx.send(Ok(()));
                        v
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                loop {
                    loop {
                        match rx.try_recv() {
                            Ok(Cmd::Stop) | Err(mpsc::TryRecvError::Disconnected) => return,
                            Ok(cmd) => pump.handle(cmd),
                            Err(mpsc::TryRecvError::Empty) => break,
                        }
                    }
                    let worked = pump.fill();
                    pump.events(&on_event);
                    if !worked {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
            })
            .map_err(|e| EngineError::Device(e.to_string()))?;
        ready_rx.recv().map_err(|_| EngineError::Device("player thread died".into()))??;
        Ok(Player { tx, thread: Some(thread) })
    }

    pub fn play(&self) {
        let _ = self.tx.send(Cmd::Play);
    }

    pub fn pause(&self) {
        let _ = self.tx.send(Cmd::Pause);
    }

    pub fn seek(&self, set_secs: f64) {
        let _ = self.tx.send(Cmd::Seek(set_secs));
    }

    /// Loop a region of the set (seconds), or play straight on with `None`.
    pub fn set_loop(&self, region: Option<(f64, f64)>) {
        let _ = self.tx.send(Cmd::Loop(region));
    }

    pub fn update_doc(&self, doc: MixDoc) {
        let _ = self.tx.send(Cmd::Update(doc));
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::tests::doc;
    use std::sync::Mutex;

    const RATE: u32 = 44_100;

    /// A fake device: pulls 512-frame buffers from the ring every 2 ms into `heard`.
    fn device(shared: Arc<Shared>, mut cons: Consumer<f32>, heard: Arc<Mutex<Vec<f32>>>, stop: Arc<AtomicBool>) -> JoinHandle<()> {
        std::thread::spawn(move || {
            let mut buf = vec![0.0; 512 * 2];
            while !stop.load(Ordering::Acquire) {
                consume(&shared, &mut cons, &mut buf, 2);
                heard.lock().unwrap().extend_from_slice(&buf);
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    }

    #[test]
    fn plays_to_the_end_once() {
        let d = tempfile::tempdir().unwrap();
        let shared = Arc::new(Shared::default());
        let (prod, cons) = ring(RATE);
        let mut pump = Pump::new(Renderer::new(doc(d.path()), RATE).unwrap(), prod, shared.clone());
        let heard = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let dev = device(shared.clone(), cons, heard.clone(), stop.clone());
        let total = pump.renderer.timeline().total;
        pump.seek(total - 1.0);
        pump.handle(Cmd::Play);
        let events = Mutex::new(Vec::new());
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            pump.fill();
            pump.events(&|e| events.lock().unwrap().push(e));
            std::thread::sleep(Duration::from_millis(3));
        }
        stop.store(true, Ordering::Release);
        dev.join().unwrap();
        let ev = events.into_inner().unwrap();
        assert_eq!(ev.iter().filter(|e| **e == PlayerEvent::Ended).count(), 1, "{ev:?}");
        assert!(!shared.playing.load(Ordering::Acquire));
        assert!((pump.position() - total).abs() < 0.05, "{} vs {total}", pump.position());
    }

    #[test]
    fn position_follows_the_loop() {
        let d = tempfile::tempdir().unwrap();
        let shared = Arc::new(Shared::default());
        let (prod, cons) = ring(RATE);
        let mut pump = Pump::new(Renderer::new(doc(d.path()), RATE).unwrap(), prod, shared.clone());
        let heard = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let dev = device(shared.clone(), cons, heard, stop.clone());
        pump.handle(Cmd::Loop(Some((5.0, 7.0))));
        pump.seek(5.0);
        pump.handle(Cmd::Play);
        let until = Instant::now() + Duration::from_secs(3);
        let mut seen = Vec::new();
        while Instant::now() < until {
            pump.fill();
            seen.push(pump.position());
            std::thread::sleep(Duration::from_millis(5));
        }
        stop.store(true, Ordering::Release);
        dev.join().unwrap();
        assert!(seen.iter().all(|p| (4.99..=7.01).contains(p)), "{:?}", seen.iter().cloned().fold(0.0, f64::max));
        assert!(!pump.jumps.is_empty(), "looped at least once");
    }

    #[test]
    fn seek_leaves_no_old_audio() {
        let d = tempfile::tempdir().unwrap();
        let mut r = Renderer::new(doc(d.path()), RATE).unwrap();
        // What the set sounds like from 20 s.
        r.seek(20.0);
        let mut want = vec![0.0; 4096 * 2];
        r.render(&mut want);

        let shared = Arc::new(Shared::default());
        let (prod, cons) = ring(RATE);
        let mut pump = Pump::new(Renderer::new(doc(d.path()), RATE).unwrap(), prod, shared.clone());
        let heard = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let dev = device(shared.clone(), cons, heard.clone(), stop.clone());
        pump.seek(2.0);
        pump.handle(Cmd::Play);
        for _ in 0..50 {
            pump.fill();
            std::thread::sleep(Duration::from_millis(2));
        }
        // Seek while playing: once it returns, the ring holds nothing old.
        pump.seek(20.0);
        heard.lock().unwrap().clear();
        for _ in 0..100 {
            pump.fill();
            std::thread::sleep(Duration::from_millis(2));
        }
        stop.store(true, Ordering::Release);
        dev.join().unwrap();
        let h = heard.lock().unwrap();
        // Skip silence the fake device produced before the first frames arrived.
        let first = h.iter().position(|v| v.abs() > 1e-6).unwrap();
        let first = first - first % 2;
        let got = &h[first..first + 2048 * 2];
        let start = want.iter().position(|v| v.abs() > 1e-6).unwrap();
        let start = start - start % 2;
        assert!(got.iter().zip(&want[start..]).all(|(g, w)| (g - w).abs() < 1e-6));
    }
}
