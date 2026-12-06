//! Claude Code transcript reader (docs/06 §3).
//!
//! The transcript is JSONL at `~/.claude/projects/<encoded>/<session>.jsonl`.
//! Its format is undocumented and changes between versions, so the reader is
//! tolerant: unknown fields are ignored, unknown or broken lines are skipped
//! and counted. Verified against Claude Code 2.1.335 using synthetic
//! fixtures in `fixtures/adapters/claude_code/`.
//!
//! Mapping (D52):
//! - `user` with string content or `text` blocks → `role = user`;
//! - `user` with `tool_result` blocks → `role = tool` (output, `call_id`, `error`);
//! - `assistant` `text` blocks → `role = assistant`;
//! - `assistant` `tool_use` blocks → `role = tool` (`name`, `call_id`, `args_summary`);
//! - `thinking` blocks and sidechain (subagent) lines are skipped and counted;
//! - text of lines flagged `isMeta` or `isCompactSummary` is written by
//!   Claude Code, not a person: not emitted (it must never count as user
//!   evidence, D20), counted; tool results on such lines are kept;
//! - every other line type carries no conversation and is skipped and counted
//!   (notably `api-request-blob`, which repeats messages already present).
//!
//! The reader does not filter content: removing `<aimem-memory>` blocks,
//! tool-output levels, and secret scanning happen later (docs/04 §2).

use crate::delta::{self, Cursor, Delta, DeltaStats, FsSource, TranscriptSource, bump};
use aimem_schema::{Agent, Locator, Role, SessionEvent, ToolInfo};
use serde_json::{Map, Value};
use std::io;
use std::path::Path;

/// Most bytes read per call, to keep a hook inside its time budget
/// (docs/11 §1). The rest is read on the next call.
pub const MAX_DELTA_BYTES: u64 = 8 * 1024 * 1024;

/// Longest `args_summary`, in characters (ellipsis included).
pub const ARGS_SUMMARY_CHARS: usize = 200;

/// Longest single string value inside `args_summary` (ellipsis included),
/// so one long argument
/// (e.g. file content) cannot push out short ones such as paths.
pub const ARGS_VALUE_CHARS: usize = 60;

/// Line types known to carry no conversation for capture purposes.
const IGNORED_TYPES: &[&str] = &[
    "system",
    "attachment",
    "summary",
    "file-history-snapshot",
    "api-request",
    "api-request-blob",
    "api-request-shape",
    "data-flow-records",
    "custom-title",
    "session-owner",
    "atis-latch",
    "last-prompt",
    "agent-name",
    "queue-operation",
    "tools-used",
    "pr-link",
    "mode",
    "cost-state",
];

/// Reads the next delta of the transcript at `path` (at most
/// [`MAX_DELTA_BYTES`]). Pass `Cursor::default()` the first time and the
/// returned `delta.cursor` afterwards.
pub fn read_delta(path: &Path, cursor: &Cursor) -> io::Result<Delta> {
    read_delta_from(&mut FsSource::open(path)?, cursor, MAX_DELTA_BYTES)
}

/// [`read_delta`] over any source and read limit.
pub fn read_delta_from<S: TranscriptSource>(
    src: &mut S,
    cursor: &Cursor,
    limit: u64,
) -> io::Result<Delta> {
    delta::read_delta_from(src, cursor, limit, parse_line)
}

/// Capture uses an allowlisted summary instead of copying arbitrary strings
/// (commands, edits, and other tool inputs) into the local spool.
pub fn read_capture_delta_from<S: TranscriptSource>(
    src: &mut S,
    cursor: &Cursor,
    limit: u64,
) -> io::Result<Delta> {
    delta::read_delta_from(src, cursor, limit, parse_capture_line)
}

/// Parses the complete lines of `bytes`, which start at `cursor.offset` in
/// the file (pure; no I/O). See [`crate::delta`] for the partial and
/// oversized line rules.
pub fn parse_delta(bytes: &[u8], cursor: &Cursor, limit_reached: bool) -> Delta {
    delta::scan(bytes, cursor, limit_reached, parse_line)
}

fn parse_line(line: &[u8], offset: u64, out: &mut Vec<SessionEvent>, stats: &mut DeltaStats) {
    parse_line_with_summary(line, offset, out, stats, args_summary);
}

fn parse_capture_line(
    line: &[u8],
    offset: u64,
    out: &mut Vec<SessionEvent>,
    stats: &mut DeltaStats,
) {
    parse_line_with_summary(line, offset, out, stats, capture_args_summary);
}

fn parse_line_with_summary(
    line: &[u8],
    offset: u64,
    out: &mut Vec<SessionEvent>,
    stats: &mut DeltaStats,
    summarize: fn(&Value) -> String,
) {
    let Ok(Value::Object(entry)) = serde_json::from_slice::<Value>(line) else {
        stats.malformed += 1;
        return;
    };
    let Some(kind) = entry.get("type").and_then(Value::as_str) else {
        stats.malformed += 1;
        return;
    };
    match kind {
        "user" | "assistant" => {}
        k if IGNORED_TYPES.contains(&k) => return bump(&mut stats.ignored_types, k),
        k => return bump(&mut stats.unknown_types, k),
    }
    if entry.get("isSidechain").and_then(Value::as_bool) == Some(true) {
        stats.skipped_sidechain += 1;
        return;
    }
    let (Some(session_id), Some(Value::Object(message))) = (
        entry.get("sessionId").and_then(Value::as_str),
        entry.get("message"),
    ) else {
        stats.malformed += 1;
        return;
    };
    let generated = ["isMeta", "isCompactSummary"]
        .iter()
        .any(|f| entry.get(*f).and_then(Value::as_bool) == Some(true));
    if generated {
        stats.skipped_generated += 1;
    }
    let base = Base {
        generated,
        session_id,
        ts: entry.get("timestamp").and_then(Value::as_str),
        entry_id: entry.get("uuid").and_then(Value::as_str),
        offset,
        summarize,
    };
    match message.get("content") {
        Some(Value::String(_)) if base.generated => {}
        Some(Value::String(text)) if kind == "user" => {
            out.push(base.event(0, Role::User, text.clone(), None));
        }
        Some(Value::String(text)) => {
            out.push(base.event(0, Role::Assistant, text.clone(), None));
        }
        Some(Value::Array(blocks)) => {
            for (i, block) in blocks.iter().enumerate() {
                parse_block(kind, block, &base, i as u32, out, stats);
            }
        }
        _ => stats.malformed += 1,
    }
}

struct Base<'a> {
    /// Text on this line was generated by the agent tool, not a person.
    generated: bool,
    session_id: &'a str,
    ts: Option<&'a str>,
    entry_id: Option<&'a str>,
    offset: u64,
    summarize: fn(&Value) -> String,
}

impl Base<'_> {
    fn event(&self, block: u32, role: Role, text: String, tool: Option<ToolInfo>) -> SessionEvent {
        SessionEvent {
            session_id: self.session_id.to_owned(),
            agent: Agent::ClaudeCode,
            ts: self.ts.map(str::to_owned),
            role,
            text,
            tool,
            locator: Locator {
                byte_offset: Some(self.offset),
                block,
                entry_id: self.entry_id.map(str::to_owned),
            },
        }
    }
}

fn parse_block(
    kind: &str,
    block: &Value,
    base: &Base<'_>,
    i: u32,
    out: &mut Vec<SessionEvent>,
    stats: &mut DeltaStats,
) {
    let Some(b) = block.as_object() else {
        return bump(&mut stats.unknown_blocks, "<not-an-object>");
    };
    let btype = b.get("type").and_then(Value::as_str).unwrap_or("<missing>");
    match (kind, btype) {
        (_, "text") if base.generated => {}
        (_, "text") => {
            let role = if kind == "user" {
                Role::User
            } else {
                Role::Assistant
            };
            let text = str_field(b, "text");
            out.push(base.event(i, role, text, None));
        }
        ("assistant", "thinking" | "redacted_thinking") => {
            stats.skipped_thinking_blocks += 1;
            let chars = b
                .get("thinking")
                .and_then(Value::as_str)
                .map_or(0, |t| t.chars().count());
            stats.skipped_thinking_chars += chars as u64;
        }
        ("assistant", "tool_use") => {
            let tool = ToolInfo {
                name: b.get("name").and_then(Value::as_str).map(str::to_owned),
                call_id: b.get("id").and_then(Value::as_str).map(str::to_owned),
                args_summary: Some((base.summarize)(b.get("input").unwrap_or(&Value::Null))),
                error: false,
            };
            out.push(base.event(i, Role::Tool, String::new(), Some(tool)));
        }
        ("user", "tool_result") => {
            let tool = ToolInfo {
                name: None,
                call_id: b
                    .get("tool_use_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                args_summary: None,
                error: b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
            };
            let text = result_text(b.get("content"), stats);
            out.push(base.event(i, Role::Tool, text, Some(tool)));
        }
        (_, other) => bump(&mut stats.unknown_blocks, other),
    }
}

fn str_field(b: &Map<String, Value>, key: &str) -> String {
    b.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Tool result content is a string or a list of blocks; text blocks are
/// joined with `\n`, other blocks (e.g. images) are counted.
fn result_text(content: Option<&Value>, stats: &mut DeltaStats) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => {
            let mut texts = Vec::new();
            for p in parts {
                match p.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        texts.push(p.get("text").and_then(Value::as_str).unwrap_or_default())
                    }
                    Some(other) => bump(&mut stats.unknown_blocks, &format!("tool_result/{other}")),
                    None => bump(&mut stats.unknown_blocks, "tool_result/<missing>"),
                }
            }
            texts.join("\n")
        }
        _ => String::new(),
    }
}

/// Compact JSON of the call arguments: each string value cut to
/// [`ARGS_VALUE_CHARS`], the whole cut to [`ARGS_SUMMARY_CHARS`] characters
/// (ellipsis included).
/// Keys are sorted, so the summary is deterministic.
pub fn args_summary(input: &Value) -> String {
    let json = serde_json::to_string(&shorten_strings(input)).unwrap_or_default();
    truncate_chars(&json, ARGS_SUMMARY_CHARS)
}

fn capture_args_summary(input: &Value) -> String {
    let mut summary = Map::new();
    for key in [
        "limit",
        "offset",
        "replace_all",
        "recursive",
        "file_path",
        "path",
        "notebook_path",
    ] {
        let Some(value) = input.get(key) else {
            continue;
        };
        let permitted = match key {
            "limit" | "offset" => value.is_u64(),
            "replace_all" | "recursive" => value.is_boolean(),
            _ => value.as_str().is_some_and(|path| {
                !path.is_empty()
                    && path.chars().count() <= ARGS_VALUE_CHARS
                    && !path.chars().any(char::is_control)
            }),
        };
        if permitted {
            summary.insert(key.to_owned(), value.clone());
            if serde_json::to_string(&summary)
                .unwrap_or_default()
                .chars()
                .count()
                > ARGS_SUMMARY_CHARS
            {
                summary.remove(key);
            }
        }
    }
    serde_json::to_string(&summary).unwrap_or_default()
}

fn shorten_strings(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(truncate_chars(s, ARGS_VALUE_CHARS)),
        Value::Array(a) => Value::Array(a.iter().map(shorten_strings).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, v)| (k.clone(), shorten_strings(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Cuts `s` to at most `max` characters, the ellipsis included.
fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let cut = s
        .char_indices()
        .nth(max.saturating_sub(1))
        .map_or(s.len(), |(i, _)| i);
    format!("{}…", &s[..cut])
}

pub mod headless;

#[cfg(test)]
mod tests;

pub mod hook;
