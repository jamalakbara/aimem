//! Agent adapters. Only this crate knows agent formats (docs/02 §5, 06 §2).
//! Depends only on `aimem-schema` (docs/17 §3).

pub mod claude_code;
pub mod codex;
pub mod delta;
pub mod headless;

pub use delta::{Cursor, Delta, DeltaStats, FileId, FsSource, TranscriptSource};
