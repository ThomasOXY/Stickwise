//! How loud a track is (EBU R128 integrated loudness), so the set can play
//! every track at the same level.

use std::path::Path;

use ebur128::{EbuR128, Mode};

use crate::EngineError;
use crate::decode::Source;

/// Level every track is brought to (LUFS): club masters sit around here.
pub const TARGET_LUFS: f32 = -9.0;

/// Integrated loudness of a whole file (LUFS).
pub fn integrated_lufs(path: &Path) -> Result<f32, EngineError> {
    measure(path).map(|m| m.0)
}

/// Integrated loudness (LUFS) and exact length (seconds) of a file, in one read.
pub fn measure(path: &Path) -> Result<(f32, f64), EngineError> {
    let mut src = Source::open(path)?;
    let mut frames = 0u64;
    let mut meter =
        EbuR128::new(2, src.sample_rate(), Mode::I).map_err(|e| EngineError::Decode(e.to_string()))?;
    let mut buf = vec![0.0f32; 8192 * 2];
    loop {
        let n = src.read(&mut buf);
        if n == 0 {
            break;
        }
        meter.add_frames_f32(&buf[..n * 2]).map_err(|e| EngineError::Decode(e.to_string()))?;
        frames += n as u64;
    }
    let lufs = meter.loudness_global().map_err(|e| EngineError::Decode(e.to_string()))?;
    let secs = frames as f64 / src.sample_rate() as f64;
    Ok((if lufs.is_finite() { lufs as f32 } else { -70.0 }, secs))
}

/// Gain (dB) that brings a track at `lufs` to [`TARGET_LUFS`], within −12 … +6 dB.
pub fn gain_for(lufs: f32) -> f32 {
    (TARGET_LUFS - lufs).clamp(-12.0, 6.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::tests::write_wav;

    #[test]
    fn sine_loudness() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.wav");
        // 1 kHz at -20 dBFS on both channels: about -20 LUFS (+3 for two channels, -3 for the sine's RMS).
        let amp = 10f32.powf(-20.0 / 20.0);
        write_wav(&p, 2, 441_000, |i, _| (i as f32 * 1000.0 * std::f32::consts::TAU / 44_100.0).sin() * amp);
        let l = integrated_lufs(&p).unwrap();
        assert!((l - -20.0).abs() < 0.7, "{l}");
        assert!((measure(&p).unwrap().1 - 10.0).abs() < 1e-9);
    }

    #[test]
    fn gains() {
        assert_eq!(gain_for(-14.0), 5.0);
        assert_eq!(gain_for(-30.0), 6.0);
        assert_eq!(gain_for(0.0), -9.0);
        assert_eq!(gain_for(-30.0 + 40.0), -12.0);
    }
}
