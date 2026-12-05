use super::*;
use crate::delta::{FileId, TAIL_BYTES};
use aimem_schema::Role;
use proptest::prelude::*;
use std::path::PathBuf;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/adapters/claude_code/2.1.335")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture_dir().join(name)).unwrap()
}

fn parse_all(bytes: &[u8]) -> Delta {
    parse_delta(bytes, &Cursor::default(), false)
}

/// The language-neutral expected output of parsing a fixture in one go.
#[derive(serde::Serialize)]
struct Expected<'a> {
    events: &'a [aimem_schema::SessionEvent],
    next_offset: u64,
    stats: &'a DeltaStats,
}

/// Compares against `<name>.expected.json`; `UPDATE_FIXTURES=1` rewrites it
/// (review the diff by hand: expected files are the language-neutral spec).
fn check_expected(name: &str) {
    let d = parse_all(&fixture(name));
    let view = Expected {
        events: &d.events,
        next_offset: d.cursor.offset,
        stats: &d.stats,
    };
    let got = serde_json::to_string_pretty(&view).unwrap() + "\n";
    let path = fixture_dir().join(format!("{name}.expected.json"));
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        std::fs::write(&path, &got).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        got, want,
        "{name}: run with UPDATE_FIXTURES=1 and review the diff"
    );
}

#[test]
fn basic_matches_expected() {
    check_expected("basic.jsonl");
}

#[test]
fn tolerant_matches_expected() {
    check_expected("tolerant.jsonl");
}

#[test]
fn basic_mapping() {
    let d = parse_all(&fixture("basic.jsonl"));
    let roles: Vec<_> = d.events.iter().map(|e| e.role).collect();
    assert_eq!(
        roles,
        [
            Role::User,
            Role::Assistant,
            Role::Tool,
            Role::Tool,
            Role::Tool,
            Role::Tool,
            Role::Assistant
        ]
    );
    // The api-request-blob repeat of an assistant message is not an event.
    assert_eq!(
        d.events
            .iter()
            .filter(|e| e.role == Role::Assistant)
            .count(),
        2
    );
    let failed = &d.events[5];
    let tool = failed.tool.as_ref().unwrap();
    assert!(tool.error);
    assert_eq!(tool.call_id.as_deref(), Some("toolu_0002"));
    assert_eq!(failed.text, "File does not exist.");
    assert_eq!(d.stats.skipped_thinking_blocks, 1);
    assert!(d.stats.unknown_types.is_empty() && d.stats.unknown_blocks.is_empty());
    assert_eq!(d.cursor.offset, fixture("basic.jsonl").len() as u64);
}

#[test]
fn tolerant_counts_everything_it_skips() {
    let bytes = fixture("tolerant.jsonl");
    let d = parse_all(&bytes);
    let s = &d.stats;
    assert_eq!(
        s.malformed, 5,
        "broken json, array, no type, no sessionId, bad content"
    );
    assert_eq!(s.unknown_types.get("future-thing"), Some(&1));
    assert_eq!(s.unknown_blocks.get("image"), Some(&1));
    assert_eq!(s.unknown_blocks.get("server_tool_use"), Some(&1));
    assert_eq!(s.unknown_blocks.get("tool_result/image"), Some(&1));
    assert_eq!(s.skipped_sidechain, 1);
    assert_eq!(s.skipped_thinking_blocks, 1);
    // The parser does not filter content (docs/04 §2 happens later).
    assert!(d.events.iter().any(|e| e.text.contains("<aimem-memory>")));
    // CRLF is trimmed; unicode survives.
    assert!(d.events[0].text.ends_with("first."));
    assert!(d.events.iter().any(|e| e.text.contains("résumé ✓")));
    // The trailing line without '\n' is left for the next read.
    let last_nl = bytes.iter().rposition(|&b| b == b'\n').unwrap() as u64;
    assert_eq!(d.cursor.offset, last_nl + 1);
    assert!(
        !d.events
            .iter()
            .any(|e| e.text.contains("still being written"))
    );
}

#[test]
fn generated_text_is_never_a_user_event() {
    let d = parse_all(&fixture("tolerant.jsonl"));
    assert_eq!(d.stats.skipped_generated, 3);
    for needle in ["Caveat:", "being continued", "[generated note]"] {
        assert!(
            !d.events.iter().any(|e| e.text.contains(needle)),
            "{needle}"
        );
    }
    // A tool result on a generated line is kept.
    let kept = d
        .events
        .iter()
        .find(|e| e.tool.as_ref().and_then(|t| t.call_id.as_deref()) == Some("toolu_0004"));
    assert_eq!(kept.map(|e| e.text.as_str()), Some("ok"));
}

#[test]
fn args_summary_respects_caps_with_ellipsis() {
    let many: serde_json::Map<String, serde_json::Value> = (0..20)
        .map(|i| (format!("k{i:02}"), serde_json::json!("é".repeat(50))))
        .collect();
    let s = args_summary(&serde_json::Value::Object(many));
    assert_eq!(s.chars().count(), ARGS_SUMMARY_CHARS);
    assert!(s.ends_with('…'));
    // A long value does not push out a short one (paths matter, docs/04 §2).
    let write =
        serde_json::json!({ "content": "x".repeat(5000), "file_path": "/work/example/a.md" });
    let s = args_summary(&write);
    assert!(s.contains("/work/example/a.md"), "{s}");
    assert!(
        s.contains(&format!("\"{}…\"", "x".repeat(ARGS_VALUE_CHARS - 1))),
        "{s}"
    );
    assert_eq!(
        args_summary(&serde_json::json!({"b": 1, "a": 2})),
        r#"{"a":2,"b":1}"#
    );
}

/// In-memory transcript whose content and identity tests can change.
#[derive(Clone)]
struct MemSource {
    data: Vec<u8>,
    id: Option<FileId>,
}

impl MemSource {
    fn new(data: &[u8]) -> Self {
        Self {
            data: data.to_vec(),
            id: Some(FileId { dev: 1, ino: 1 }),
        }
    }
}

impl TranscriptSource for MemSource {
    fn byte_len(&mut self) -> io::Result<u64> {
        Ok(self.data.len() as u64)
    }
    fn file_id(&mut self) -> io::Result<Option<FileId>> {
        Ok(self.id)
    }
    fn read_at(&mut self, offset: u64, max: u64) -> io::Result<Vec<u8>> {
        let start = (offset as usize).min(self.data.len());
        let end = (start + max as usize).min(self.data.len());
        Ok(self.data[start..end].to_vec())
    }
}

/// Reads until no progress; returns all events, merged stats, final cursor,
/// and whether any read reset.
fn drain(
    src: &mut MemSource,
    cursor: &mut Cursor,
    limit: u64,
) -> (Vec<SessionEvent>, DeltaStats, bool) {
    let (mut events, mut stats, mut reset) = (Vec::new(), DeltaStats::default(), false);
    for _ in 0..100_000 {
        let d = read_delta_from(src, cursor, limit).unwrap();
        events.extend(d.events);
        stats.merge(&d.stats);
        reset |= d.reset;
        let done = d.cursor.offset == cursor.offset && d.cursor.discarding == cursor.discarding;
        *cursor = d.cursor;
        if done {
            return (events, stats, reset);
        }
    }
    panic!("reader made no progress");
}

#[test]
fn oversized_line_is_skipped_whole_and_never_reenters() {
    // A window of spaces, then a valid entry on the same line: the tail of
    // the oversized line must not be parsed as a fresh line.
    let entry = String::from_utf8(fixture("basic.jsonl")).unwrap();
    let first_user = entry.lines().nth(1).unwrap();
    let mut data = format!("{}{}\n", " ".repeat(16), first_user).into_bytes();
    data.extend_from_slice(first_user.as_bytes());
    data.push(b'\n');
    let mut src = MemSource::new(&data);
    let mut cursor = Cursor::default();
    let (events, stats, _) = drain(&mut src, &mut cursor, 16);
    assert_eq!(stats.oversized, 2, "both lines exceed 16 bytes");
    assert!(events.is_empty());
    assert_eq!(stats.malformed, 0);
    assert_eq!(cursor.offset, data.len() as u64);

    let (events, stats, _) = drain(&mut MemSource::new(&data), &mut Cursor::default(), 4096);
    assert_eq!((events.len(), stats.oversized), (2, 0));
    assert_eq!(
        events[1].locator.byte_offset,
        Some((first_user.len() + 17) as u64)
    );
}

#[test]
fn rewrite_replacement_and_truncation_reset() {
    let a = fixture("basic.jsonl");
    let mut src = MemSource::new(&a);
    let mut cursor = Cursor::default();
    drain(&mut src, &mut cursor, 4096);

    // Same identity, longer content that differs before the cursor.
    let mut b = fixture("tolerant.jsonl");
    b.extend_from_slice(b"\n");
    b.extend_from_slice(&a);
    src.data = b.clone();
    let (events, _, reset) = drain(&mut src, &mut cursor.clone(), 4096);
    assert!(reset);
    assert_eq!(events, parse_all(&b).events);

    // Same content, new identity (file replaced).
    let mut replaced = MemSource::new(&a);
    replaced.id = Some(FileId { dev: 1, ino: 2 });
    assert!(read_delta_from(&mut replaced, &cursor, 4096).unwrap().reset);

    // Truncated below the cursor.
    let mut short = MemSource::new(&a[..100]);
    assert!(read_delta_from(&mut short, &cursor, 4096).unwrap().reset);

    // Unchanged file: no reset, nothing new.
    let mut same = MemSource::new(&a);
    let d = read_delta_from(&mut same, &cursor, 4096).unwrap();
    assert!(!d.reset && d.events.is_empty());
    assert!(cursor.offset >= TAIL_BYTES);
}

#[test]
fn reads_real_files() {
    let dir = std::env::temp_dir().join(format!("aimem-adapters-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("session.jsonl");
    let bytes = fixture("basic.jsonl");
    std::fs::write(&path, &bytes[..2000]).unwrap();
    let first = read_delta(&path, &Cursor::default()).unwrap();
    std::fs::write(&path, &bytes).unwrap(); // same inode, appended content
    let second = read_delta(&path, &first.cursor).unwrap();
    assert!(!second.reset);
    let mut events = first.events;
    events.extend(second.events);
    assert_eq!(events, parse_all(&bytes).events);
}

fn corpus() -> Vec<u8> {
    let mut v = fixture("basic.jsonl");
    let mut t = fixture("tolerant.jsonl");
    t.push(b'\n');
    v.extend(t);
    v.extend_from_slice(
        "{\"type\":\"user\",\"sessionId\":\"s\",\"message\":{\"content\":\"crlf ✓ 日本語\"}}\r\n"
            .as_bytes(),
    );
    v
}

proptest! {
    #[test]
    fn never_panics_on_arbitrary_bytes(
        bytes in proptest::collection::vec(any::<u8>(), 0..4096),
        full in any::<bool>(),
        discarding in any::<bool>(),
    ) {
        let cursor = Cursor { discarding, ..Cursor::default() };
        let d = parse_delta(&bytes, &cursor, full);
        prop_assert!(d.cursor.offset <= bytes.len() as u64);
    }

    /// A file growing by arbitrary byte chunks (splitting CRLF and UTF-8),
    /// read after every append with an arbitrary limit that fits the longest
    /// line, yields exactly the events and stats of one read of the final
    /// file: hook and daemon see the same thing whatever the timing.
    #[test]
    fn growing_file_reads_equal_one_read(
        cuts in proptest::collection::vec(any::<prop::sample::Index>(), 0..12),
        limit in 1500u64..6000,
    ) {
        let all = corpus();
        let mut points: Vec<usize> = cuts.iter().map(|i| i.index(all.len() + 1)).collect();
        points.push(all.len());
        points.sort_unstable();
        let mut src = MemSource::new(&[]);
        let mut cursor = Cursor::default();
        let (mut events, mut stats) = (Vec::new(), DeltaStats::default());
        for p in points {
            src.data = all[..p].to_vec();
            let (e, s, reset) = drain(&mut src, &mut cursor, limit);
            prop_assert!(!reset, "append-only growth must never reset");
            events.extend(e);
            stats.merge(&s);
        }
        let whole = parse_all(&all);
        prop_assert_eq!(&events, &whole.events);
        prop_assert_eq!(&stats, &whole.stats);
        prop_assert_eq!(cursor.offset, whole.cursor.offset);
    }
}
