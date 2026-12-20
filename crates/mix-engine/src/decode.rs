//! Audio file → stereo frames, streamed, with frame-accurate seeking.
//!
//! Frame 0 is where rekordbox's grid counts from: MP3s with a LAME header
//! frame get that frame back as silence, as in the analyzer (see
//! `analyzer::decode::lame_info_frame`), so beat times line up.

use std::fs::File;
use std::path::Path;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::EngineError;

pub struct Source {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    rate: u32,
    /// Frames of silence before the file's first decoded frame.
    lead: u64,
    /// Total frames (with the lead), when the container says.
    frames: Option<u64>,
    /// Next frame `read` returns.
    pos: u64,
    /// Decoded stereo frames not handed out yet (interleaved), from `pending_at`.
    pending: Vec<f32>,
    pending_at: usize,
    buf: Option<SampleBuffer<f32>>,
    ended: bool,
}

impl Source {
    pub fn open(path: &Path) -> Result<Source, EngineError> {
        let file = File::open(path).map_err(|e| EngineError::Open(format!("{}: {e}", path.display())))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
            .map_err(|e| EngineError::Decode(e.to_string()))?;
        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| EngineError::Decode("no audio track".into()))?;
        let rate = track.codec_params.sample_rate.unwrap_or(0);
        if rate == 0 {
            return Err(EngineError::Decode("unknown sample rate".into()));
        }
        let lead = analyzer::decode::lame_info_frame(path) as u64;
        let frames = track.codec_params.n_frames.map(|n| n + lead);
        let track_id = track.id;
        let decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .map_err(|e| EngineError::Decode(e.to_string()))?;
        Ok(Source {
            format,
            decoder,
            track_id,
            rate,
            lead,
            frames,
            pos: 0,
            pending: Vec::new(),
            pending_at: 0,
            buf: None,
            ended: false,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    pub fn frames(&self) -> Option<u64> {
        self.frames
    }

    /// Jump to a frame (counted with the lead). Past the end: `read` returns 0.
    pub fn seek(&mut self, frame: u64) -> Result<(), EngineError> {
        self.pending.clear();
        self.pending_at = 0;
        self.ended = false;
        let file_frame = frame.saturating_sub(self.lead);
        let seeked = self
            .format
            .seek(SeekMode::Accurate, SeekTo::TimeStamp { ts: file_frame, track_id: self.track_id });
        self.decoder.reset();
        let actual = match seeked {
            Ok(s) => s.actual_ts.min(file_frame),
            Err(SymError::SeekError(_)) | Err(SymError::IoError(_)) => {
                // Beyond the end (or unseekable tail): nothing more to play.
                self.ended = true;
                self.pos = frame;
                return Ok(());
            }
            Err(e) => return Err(EngineError::Decode(e.to_string())),
        };
        // Decode from where the container landed up to the frame asked for.
        self.pos = actual + self.lead.min(frame);
        if frame < self.lead {
            self.pos = frame;
            return Ok(());
        }
        let mut skip = (file_frame - actual) as usize;
        while skip > 0 {
            if !self.fill() {
                break;
            }
            let have = (self.pending.len() - self.pending_at) / 2;
            let n = have.min(skip);
            self.pending_at += n * 2;
            skip -= n;
        }
        self.pos = frame;
        Ok(())
    }

    /// Decode the next packet into `pending`. False at the end.
    fn fill(&mut self) -> bool {
        if self.ended {
            return false;
        }
        if self.pending_at >= self.pending.len() {
            self.pending.clear();
            self.pending_at = 0;
        }
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(_) => {
                    self.ended = true;
                    return false;
                }
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(d) => d,
                // A damaged frame: skip it, as players do.
                Err(SymError::DecodeError(_)) => continue,
                Err(_) => {
                    self.ended = true;
                    return false;
                }
            };
            let spec = *decoded.spec();
            let channels = spec.channels.count().max(1);
            let b = match &mut self.buf {
                Some(b) if b.capacity() >= decoded.capacity() * channels => b,
                _ => self.buf.insert(SampleBuffer::new(decoded.capacity() as u64, spec)),
            };
            b.copy_interleaved_ref(decoded);
            for frame in b.samples().chunks_exact(channels) {
                let (l, r) = if channels == 1 { (frame[0], frame[0]) } else { (frame[0], frame[1]) };
                self.pending.push(l);
                self.pending.push(r);
            }
            if self.pending.len() > self.pending_at {
                return true;
            }
        }
    }

    /// Fill `out` (interleaved stereo) with the next frames; returns how
    /// many frames were written, 0 at the end.
    pub fn read(&mut self, out: &mut [f32]) -> usize {
        let want = out.len() / 2;
        let mut done = 0;
        while done < want && self.pos < self.lead {
            out[done * 2] = 0.0;
            out[done * 2 + 1] = 0.0;
            done += 1;
            self.pos += 1;
        }
        while done < want {
            if self.pending_at >= self.pending.len() && !self.fill() {
                break;
            }
            let have = (self.pending.len() - self.pending_at) / 2;
            let n = have.min(want - done);
            out[done * 2..(done + n) * 2].copy_from_slice(&self.pending[self.pending_at..self.pending_at + n * 2]);
            self.pending_at += n * 2;
            done += n;
            self.pos += n as u64;
        }
        done
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Write a WAV of `frames` frames; `f(frame, channel)` gives the sample.
    pub(crate) fn write_wav(path: &Path, channels: u16, frames: u32, f: impl Fn(u32, u16) -> f32) {
        let spec = hound::WavSpec { channels, sample_rate: 44_100, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..frames {
            for c in 0..channels {
                w.write_sample(f(i, c)).unwrap();
            }
        }
        w.finalize().unwrap();
    }

    fn sine(i: u32) -> f32 {
        (i as f32 * 440.0 * std::f32::consts::TAU / 44_100.0).sin() * 0.5
    }

    fn read_all(s: &mut Source) -> Vec<f32> {
        let mut all = Vec::new();
        let mut chunk = vec![0.0; 1000];
        loop {
            let n = s.read(&mut chunk);
            if n == 0 {
                break;
            }
            all.extend_from_slice(&chunk[..n * 2]);
        }
        all
    }

    #[test]
    fn stereo_and_mono() {
        let d = tempfile::tempdir().unwrap();
        let st = d.path().join("st.wav");
        write_wav(&st, 2, 132_300, |i, c| if c == 0 { sine(i) } else { 0.0 });
        let mut s = Source::open(&st).unwrap();
        assert_eq!(s.sample_rate(), 44_100);
        assert_eq!(s.frames(), Some(132_300));
        let all = read_all(&mut s);
        assert_eq!(all.len(), 132_300 * 2);
        assert!(all.iter().skip(1).step_by(2).all(|r| r.abs() < 1e-6));
        assert!((all[200] - sine(100)).abs() < 1e-6);

        let mono = d.path().join("mono.wav");
        write_wav(&mono, 1, 1000, |i, _| sine(i));
        let all = read_all(&mut Source::open(&mono).unwrap());
        assert_eq!(all.len(), 2000);
        assert_eq!(all[20], all[21]);
    }

    #[test]
    fn seeks_to_the_frame() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("ramp.wav");
        write_wav(&p, 2, 132_300, |i, c| i as f32 / 200_000.0 + c as f32 * 0.1);
        let full = read_all(&mut Source::open(&p).unwrap());
        let mut s = Source::open(&p).unwrap();
        s.seek(44_100).unwrap();
        let mut out = vec![0.0; 20];
        assert_eq!(s.read(&mut out), 10);
        assert_eq!(&out[..], &full[44_100 * 2..44_110 * 2]);
        // Back again, and past the end.
        s.seek(5).unwrap();
        s.read(&mut out);
        assert_eq!(&out[..], &full[10..30]);
        s.seek(200_000).unwrap();
        assert_eq!(s.read(&mut out), 0);
    }
}
