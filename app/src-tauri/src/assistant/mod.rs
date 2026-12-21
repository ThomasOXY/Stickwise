//! In-app AI assistant: an ACP agent (Claude Code on the DJ's own
//! subscription) that can only use Stickwise's library tools.

pub mod acp;
pub mod manager;
pub mod mcp;
pub mod tools;

#[cfg(test)]
mod live_test;
