//! A set rendered to a file: the same renderer as playback, written as a
//! 24-bit WAV, plus its tracklist as text and as a CUE sheet.

use std::path::Path;

use crate::EngineError;
use crate::doc::MixDoc;
use crate::render::Renderer;
use crate::timeline::Timeline;

/// WAV files are written at this rate.
pub const RATE: u32 = 44_100;
const CHUNK: usize = 8192;

#[derive(Debug, Clone, PartialEq)]
pub struct ExportReport {
    /// Length written (seconds).
    pub secs: f64,
    /// Tracks whose file could not be opened (index, error): silent in the file.
    pub failed: Vec<(usize, String)>,
}

/// The `.partial` file the export is written to before it gets its name.
pub fn partial_path(out: &Path) -> std::path::PathBuf {
    let mut p = out.as_os_str().to_owned();
    p.push(".partial");
    p.into()
}

/// The set (or `range`, set seconds) to `out` as 44.1 kHz 24-bit stereo WAV.
/// `progress(0..1)` is called as it goes; returning false stops the export,
/// leaving no file. The file appears under its name only when complete.
pub fn export_wav(doc: MixDoc, range: Option<(f64, f64)>, out: &Path, mut progress: impl FnMut(f64) -> bool) -> Result<ExportReport, EngineError> {
    let mut r = Renderer::new(doc, RATE)?;
    let total = r.timeline().total;
    let (from, to) = range.map_or((0.0, total), |(a, b)| (a.clamp(0.0, total), b.clamp(0.0, total)));
    if to <= from {
        return Err(EngineError::Write("empty range".into()));
    }
    let frames_total = ((to - from) * RATE as f64).round() as u64;
    let partial = partial_path(out);
    let spec = hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(&partial, spec).map_err(|e| EngineError::Write(e.to_string()))?;
    let result = (|| {
        r.seek(from);
        let mut buf = vec![0.0f32; CHUNK * 2];
        let mut done = 0u64;
        const MAX: f32 = 8_388_607.0;
        while done < frames_total {
            let want = ((frames_total - done) as usize).min(CHUNK);
            let n = r.render(&mut buf[..want * 2]);
            // After the set ends (echo tail over), the rest of the range is silence.
            buf[n * 2..want * 2].fill(0.0);
            for v in &buf[..want * 2] {
                w.write_sample((v.clamp(-1.0, 1.0) * MAX) as i32).map_err(|e| EngineError::Write(e.to_string()))?;
            }
            done += want as u64;
            if !progress(done as f64 / frames_total as f64) {
                return Err(EngineError::Stopped);
            }
        }
        Ok(())
    })();
    match result.and_then(|()| w.finalize().map_err(|e| EngineError::Write(e.to_string()))) {
        Ok(()) => {
            std::fs::rename(&partial, out).map_err(|e| EngineError::Write(e.to_string()))?;
            Ok(ExportReport { secs: frames_total as f64 / RATE as f64, failed: std::mem::take(&mut r.failed) })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&partial);
            Err(e)
        }
    }
}

/// A track's entry in the tracklist.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// Seconds from the start of the export.
    pub secs: f64,
    pub artist: String,
    pub title: String,
}

/// Where each track comes in, relative to `range` (set seconds): only the
/// tracks heard in it, the first at 0.
pub fn tracklist(doc: &MixDoc, timeline: &Timeline, range: Option<(f64, f64)>) -> Vec<Cue> {
    let (from, to) = range.unwrap_or((0.0, timeline.total));
    timeline
        .segments
        .iter()
        .filter(|s| s.set_end > from && s.set_start < to)
        .filter_map(|s| {
            let t = doc.tracks.get(s.track)?;
            Some(Cue { secs: (s.set_start - from).max(0.0), artist: t.artist.clone(), title: t.title.clone() })
        })
        .collect()
}

fn name(c: &Cue) -> String {
    if c.artist.is_empty() { c.title.clone() } else { format!("{} – {}", c.artist, c.title) }
}

/// `mm:ss  Artist – Title` per line (`h:mm:ss` past an hour).
pub fn tracklist_txt(cues: &[Cue]) -> String {
    cues.iter()
        .map(|c| {
            let s = c.secs.round() as u64;
            let t = if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) };
            format!("{t}  {}\n", name(c))
        })
        .collect()
}

fn quoted(s: &str) -> String {
    s.replace('"', "'")
}

/// A CUE sheet for players and burners: one TRACK per entry, INDEX in mm:ss:ff (75 frames a second).
pub fn tracklist_cue(cues: &[Cue], audio_file: &str, title: &str) -> String {
    let wave = if audio_file.to_ascii_lowercase().ends_with(".wav") { "WAVE" } else { "MP4" };
    let mut out = format!("TITLE \"{}\"\nFILE \"{}\" {wave}\n", quoted(title), quoted(audio_file));
    for (i, c) in cues.iter().enumerate() {
        let frames = (c.secs * 75.0).round() as u64;
        out.push_str(&format!(
            "  TRACK {:02} AUDIO\n    TITLE \"{}\"\n    PERFORMER \"{}\"\n    INDEX 01 {:02}:{:02}:{:02}\n",
            i + 1,
            quoted(&c.title),
            quoted(&c.artist),
            frames / 75 / 60,
            frames / 75 % 60,
            frames % 75
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::tests::doc;

    #[test]
    fn writes_the_set_as_24_bit_wav() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("set.wav");
        let mut last = 0.0;
        let rep = export_wav(doc(d.path()), None, &out, |f| {
            assert!(f >= last);
            last = f;
            true
        })
        .unwrap();
        assert!((rep.secs - 28.0).abs() < 0.01);
        assert_eq!(last, 1.0);
        let r = hound::WavReader::open(&out).unwrap();
        let spec = r.spec();
        assert_eq!((spec.channels, spec.sample_rate, spec.bits_per_sample), (2, 44_100, 24));
        assert!(((r.duration() as f64 / 44_100.0) - 28.0).abs() < 0.01);
        assert!(!partial_path(&out).exists());
    }

    #[test]
    fn stopping_leaves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("set.wav");
        let err = export_wav(doc(d.path()), None, &out, |f| f < 0.5).unwrap_err();
        assert!(matches!(err, EngineError::Stopped));
        assert!(!out.exists());
        assert!(!partial_path(&out).exists());
    }

    #[test]
    fn exports_a_range_with_its_tracklist() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("part.wav");
        let rep = export_wav(doc(d.path()), Some((10.0, 15.0)), &out, |_| true).unwrap();
        assert!((rep.secs - 5.0).abs() < 1e-6);
        let dc = doc(d.path());
        let tl = Timeline::build(&dc);
        let all = tracklist(&dc, &tl, None);
        assert_eq!(all.iter().map(|c| c.secs).collect::<Vec<_>>(), vec![0.0, 8.0]);
        let part = tracklist(&dc, &tl, Some((17.0, 26.0)));
        assert_eq!(part.len(), 1);
        assert_eq!((part[0].secs, part[0].title.as_str()), (0.0, "b.wav"));
        let cue = tracklist_cue(&all, "set.wav", "ADRI");
        assert!(cue.contains("FILE \"set.wav\" WAVE"));
        assert!(cue.contains("TRACK 01 AUDIO") && cue.contains("INDEX 01 00:00:00"));
        assert!(cue.contains("TRACK 02 AUDIO") && cue.contains("INDEX 01 00:08:00"));
        assert_eq!(tracklist_txt(&all), "00:00  a.wav\n00:08  b.wav\n");
    }
}
