//! Listen to a long blend between two files on the default output device.
//!
//! cargo run --release -p mix-engine --example play -- A.mp3 124 B.mp3 126
//! (file, its BPM, file, its BPM; steady grids from 0 ms are assumed)

use std::time::Duration;

use analysis::set_planner::Technique;
use mix_engine::doc::{MixDoc, MixTrack, MixTransition, TempoMode};
use mix_engine::player::{Player, PlayerEvent};
use mix_engine::technique::{curves_for, tempo_mode};

fn track(path: &str, bpm: f64) -> MixTrack {
    let secs = mix_engine::decode::Source::open(std::path::Path::new(path))
        .ok()
        .and_then(|s| Some(s.frames()? as f64 / s.sample_rate() as f64))
        .unwrap_or(300.0);
    let period = 60_000.0 / bpm;
    MixTrack {
        title: path.into(),
        path: path.into(),
        bpm,
        duration: secs,
        beats: (0..(secs * 1000.0 / period) as u32).map(|k| ((k as f64 * period) as u32, (k % 4 + 1) as u16)).collect(),
        ..Default::default()
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    assert!(a.len() == 4, "usage: play A.mp3 BPM B.mp3 BPM");
    let (ta, tb) = (track(&a[0], a[1].parse().unwrap()), track(&a[2], a[3].parse().unwrap()));
    // Blend 16 bars, starting 32 bars before A ends.
    let start = (ta.duration * ta.bpm / 60.0 / 4.0).floor() * 4.0 - 128.0;
    let mode = tempo_mode(ta.bpm, tb.bpm);
    let tech = if mode == TempoMode::Native { Technique::EchoOut } else { Technique::LongBlend };
    let (ca, cb) = curves_for(tech, 16, None);
    let doc = MixDoc {
        tracks: vec![ta, tb],
        transitions: vec![MixTransition {
            technique: tech.id().into(),
            start_at_beat: start,
            cue_in_beat: 0.0,
            bars: 16,
            key_beat: None,
            tempo_mode: mode,
            a: ca,
            b: cb,
            edited: false,
        }],
    };
    let from = (start * 60.0 / doc.tracks[0].bpm - 15.0).max(0.0);
    let player = Player::start(doc, |e| match e {
        PlayerEvent::Position { .. } => {}
        e => eprintln!("{e:?}"),
    })
    .expect("player");
    player.seek(from);
    player.play();
    std::thread::sleep(Duration::from_secs(60));
    player.stop();
}
