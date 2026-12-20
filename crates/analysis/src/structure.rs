//! Song structure from features measured on the decoded audio, one set per
//! beat of the grid: bar-exact drops, breakdowns, build-ups, outro and the
//! mix points, as the same [`Suggestion`]s Smart Cue gives from waveforms.

/// What the audio does during one beat of the grid.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BeatFeatures {
    pub time_ms: u32,
    /// 1..=4 as in the grid.
    pub beat_number: u16,
    /// RMS of the bands (below 200 Hz, 200–2500 Hz, above 2500 Hz).
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    /// How much mid and high rise from frame to frame (onsets).
    pub flux: f32,
    /// Mean peak level.
    pub rms: f32,
}
