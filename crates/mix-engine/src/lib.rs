//! The Set Mix engine: a set as a document of tracks and transitions with
//! beat-based curves, one deterministic renderer for it, a real-time player
//! on top (and, later, export to a file).
//!
//! Positions are beats, never milliseconds, so a transition survives a grid
//! edit or a tempo change.

pub mod beats;
pub mod deck;
pub mod decode;
pub mod doc;
pub mod dsp;
pub mod export;
pub mod loudness;
pub mod player;
pub mod render;
pub mod technique;
pub mod timeline;

/// What can go wrong opening, decoding or playing audio.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("cannot open {0}")]
    Open(String),
    #[error("cannot decode: {0}")]
    Decode(String),
    #[error("audio device: {0}")]
    Device(String),
    #[error("stopped")]
    Stopped,
    #[error("cannot write {0}")]
    Write(String),
}
