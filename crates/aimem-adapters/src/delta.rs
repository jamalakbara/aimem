//! Reading transcripts in deltas, shared by all adapters.
//!
//! A delta read is resumable and deterministic: reading a growing file in any
//! number of steps yields the same events as reading it once (tested by
//! property tests). The file is accessed through [`TranscriptSource`] so the
//! logic is testable without disk (docs/17 §3).

use aimem_schema::SessionEvent;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// Bytes before the cursor that are fingerprinted to detect a rewrite.
pub const TAIL_BYTES: u64 = 64;

/// Identity of a file on disk (device + inode on Unix).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileId {
    pub dev: u64,
    pub ino: u64,
}

/// Where to continue reading. Stored locally by the caller between reads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    /// Byte offset just after the last consumed byte.
    pub offset: u64,
    /// In the middle of an oversized line: skip until the next `\n`.
    pub discarding: bool,
    /// Identity of the file this cursor belongs to, when known.
    pub file_id: Option<FileId>,
    /// FNV-1a 64 of the (up to) [`TAIL_BYTES`] bytes before `offset`.
    pub tail_hash: u64,
}

/// Events read from one delta, plus where to continue and what was skipped.
///
/// Parsers are tolerant (docs/06 §7): nothing is fatal, everything skipped is
/// counted so `doctor` can report format drift.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Delta {
    pub events: Vec<SessionEvent>,
    /// Pass this to the next read.
    pub cursor: Cursor,
    /// The file was replaced, truncated, or rewritten before the cursor, so
    /// reading restarted at 0. Events may repeat; capture dedupes them by
    /// `turn_key` (docs/03 §6).
    pub reset: bool,
    pub stats: DeltaStats,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeltaStats {
    /// Complete non-empty lines consumed.
    pub lines: u64,
    /// Lines that were not valid JSON objects, or lacked required fields.
    pub malformed: u64,
    /// Lines longer than the read limit, skipped whole (counted once).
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
    /// Lines whose text was written by the agent tool itself, not a person
    /// (meta notes, compaction summaries): text not emitted (D52).
    pub skipped_generated: u64,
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
        self.skipped_generated += other.skipped_generated;
    }
}

pub(crate) fn bump(map: &mut BTreeMap<String, u64>, key: &str) {
    *map.entry(key.to_owned()).or_default() += 1;
}

/// Read access to a transcript file (injected for tests, docs/17 §3).
pub trait TranscriptSource {
    fn byte_len(&mut self) -> io::Result<u64>;
    fn file_id(&mut self) -> io::Result<Option<FileId>>;
    /// Reads up to `max` bytes starting at `offset` (fewer at end of file).
    fn read_at(&mut self, offset: u64, max: u64) -> io::Result<Vec<u8>>;
}

/// A transcript on the local filesystem.
pub struct FsSource {
    file: File,
}

impl FsSource {
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self::from_file(File::open(path)?))
    }

    pub fn from_file(file: File) -> Self {
        Self { file }
    }
}

impl TranscriptSource for FsSource {
    fn byte_len(&mut self) -> io::Result<u64> {
        Ok(self.file.metadata()?.len())
    }

    fn file_id(&mut self) -> io::Result<Option<FileId>> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let m = self.file.metadata()?;
            Ok(Some(FileId {
                dev: m.dev(),
                ino: m.ino(),
            }))
        }
        #[cfg(not(unix))]
        {
            Ok(None)
        }
    }

    fn read_at(&mut self, offset: u64, max: u64) -> io::Result<Vec<u8>> {
        self.file.seek(SeekFrom::Start(offset))?;
        let mut buf = Vec::new();
        (&mut self.file).take(max).read_to_end(&mut buf)?;
        Ok(buf)
    }
}

/// Callback that turns one complete line (without its line ending) at a
/// given file offset into events.
pub(crate) type LineParser = fn(&[u8], u64, &mut Vec<SessionEvent>, &mut DeltaStats);

/// Pure scan of `bytes`, which start at `cursor.offset` in the file.
///
/// Only complete lines are parsed; a trailing partial line is left for the
/// next call. A line that fills the whole window (`limit_reached`) without
/// ending is oversized: it is counted once and skipped up to its `\n`, across
/// as many reads as needed. Returns the delta with `cursor.offset` and
/// `cursor.discarding` set (identity and fingerprint are set by the reader).
pub(crate) fn scan(bytes: &[u8], cursor: &Cursor, limit_reached: bool, parse: LineParser) -> Delta {
    let mut delta = Delta::default();
    let mut pos = 0usize;
    let mut discarding = cursor.discarding;
    if discarding {
        match bytes.iter().position(|&b| b == b'\n') {
            Some(i) => {
                pos = i + 1;
                discarding = false;
            }
            None => pos = bytes.len(),
        }
    }
    if !discarding {
        let rest = &bytes[pos..];
        match rest.iter().rposition(|&b| b == b'\n') {
            Some(last_nl) => {
                let mut off = pos;
                for raw in rest[..=last_nl].split_inclusive(|&b| b == b'\n') {
                    let line_offset = cursor.offset + off as u64;
                    off += raw.len();
                    let line = trim_line_end(raw);
                    if line.iter().all(u8::is_ascii_whitespace) {
                        continue;
                    }
                    delta.stats.lines += 1;
                    parse(line, line_offset, &mut delta.events, &mut delta.stats);
                }
                pos = off;
            }
            None if pos == 0 && limit_reached && !rest.is_empty() => {
                delta.stats.oversized += 1;
                discarding = true;
                pos = bytes.len();
            }
            None => {}
        }
    }
    delta.cursor = Cursor {
        offset: cursor.offset + pos as u64,
        discarding,
        ..Cursor::default()
    };
    delta
}

fn trim_line_end(raw: &[u8]) -> &[u8] {
    let raw = raw.strip_suffix(b"\n").unwrap_or(raw);
    raw.strip_suffix(b"\r").unwrap_or(raw)
}

/// Reads the next delta (at most `limit` bytes) from `src`.
///
/// Restarts at 0 (and sets `reset`) when the file is shorter than the
/// cursor, has a different identity, or the bytes before the cursor no longer
/// match its fingerprint (rewrite or replacement).
pub(crate) fn read_delta_from<S: TranscriptSource>(
    src: &mut S,
    cursor: &Cursor,
    limit: u64,
    parse: LineParser,
) -> io::Result<Delta> {
    let limit = limit.max(1);
    let len = src.byte_len()?;
    let id = src.file_id()?;
    let mut reset =
        cursor.offset > len || matches!((cursor.file_id, id), (Some(a), Some(b)) if a != b);
    if !reset && cursor.offset > 0 {
        let pre = TAIL_BYTES.min(cursor.offset);
        let tail = src.read_at(cursor.offset - pre, pre)?;
        reset = tail.len() as u64 != pre || fnv1a(&tail) != cursor.tail_hash;
    }
    let start = if reset {
        Cursor::default()
    } else {
        cursor.clone()
    };

    let pre = TAIL_BYTES.min(start.offset);
    let buf = src.read_at(start.offset - pre, pre + limit)?;
    let pre = (pre as usize).min(buf.len());
    let body = &buf[pre..];
    let mut delta = scan(body, &start, body.len() as u64 == limit, parse);
    let consumed = (delta.cursor.offset - start.offset) as usize;
    let before = &buf[..pre + consumed];
    let tail_start = before.len().saturating_sub(TAIL_BYTES as usize);
    delta.cursor.tail_hash = fnv1a(&before[tail_start..]);
    delta.cursor.file_id = id;
    delta.reset = reset;
    Ok(delta)
}

/// FNV-1a 64: tiny, stable across platforms and Rust versions.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}
