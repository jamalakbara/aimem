//! Result of reading a transcript delta, shared by all adapters.

use aimem_schema::SessionEvent;
use serde::Serialize;
use std::collections::BTreeMap;

/// Events read from one delta, plus where to continue and what was skipped.
///
/// Parsers are tolerant (docs/06 §7): nothing is fatal, everything skipped is
/// counted so `doctor` can report format drift.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Delta {
    pub events: Vec<SessionEvent>,
    /// Byte offset to pass as the next cursor (just after the last complete
    /// line that was consumed).
    pub cursor: u64,
    /// The file was shorter than the cursor (truncated or rewritten), so
    /// reading restarted from the beginning.
    pub reset: bool,
    pub stats: DeltaStats,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeltaStats {
    /// Complete non-empty lines consumed.
    pub lines: u64,
    /// Lines that were not valid JSON objects, or lacked required fields.
    pub malformed: u64,
    /// Lines skipped because no single line fit in the read limit.
    pub oversized: u64,
    /// Lines of known types that carry no conversation (by type).
    pub ignored_types: BTreeMap<String, u64>,
    /// Lines of types this adapter does not know (by type): format drift.
    pub unknown_types: BTreeMap<String, u64>,
    /// Content blocks of unknown kinds (by kind): format drift.
    pub unknown_blocks: BTreeMap<String, u64>,
    /// Reasoning blocks skipped on purpose (D52), and their size in chars.
    pub skipped_thinking_blocks: u64,
    pub skipped_thinking_chars: u64,
    /// Subagent (sidechain) lines skipped on purpose (D52).
    pub skipped_sidechain: u64,
}

impl DeltaStats {
    /// Adds `other` into `self` (used when combining consecutive deltas).
    pub fn merge(&mut self, other: &DeltaStats) {
        self.lines += other.lines;
        self.malformed += other.malformed;
        self.oversized += other.oversized;
        for (dst, src) in [
            (&mut self.ignored_types, &other.ignored_types),
            (&mut self.unknown_types, &other.unknown_types),
            (&mut self.unknown_blocks, &other.unknown_blocks),
        ] {
            for (k, v) in src {
                *dst.entry(k.clone()).or_default() += v;
            }
        }
        self.skipped_thinking_blocks += other.skipped_thinking_blocks;
        self.skipped_thinking_chars += other.skipped_thinking_chars;
        self.skipped_sidechain += other.skipped_sidechain;
    }
}

pub(crate) fn bump(map: &mut BTreeMap<String, u64>, key: &str) {
    *map.entry(key.to_owned()).or_default() += 1;
}
