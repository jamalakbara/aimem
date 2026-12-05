use super::*;
use aimem_schema::Role;
use proptest::prelude::*;
use std::path::PathBuf;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/adapters/claude_code/2.1.335")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture_dir().join(name)).unwrap()
}

/// Compares against `<name>.expected.json`; `UPDATE_FIXTURES=1` rewrites it
/// (review the diff by hand: expected files are the language-neutral spec).
fn check_expected(name: &str) {
    let delta = parse_delta(&fixture(name), 0, false);
    let got = serde_json::to_string_pretty(&delta).unwrap() + "\n";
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
    let d = parse_delta(&fixture("basic.jsonl"), 0, false);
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
    let assistant_texts = d
        .events
        .iter()
        .filter(|e| e.role == Role::Assistant)
        .count();
    assert_eq!(assistant_texts, 2);
    let failed = &d.events[5];
    let tool = failed.tool.as_ref().unwrap();
    assert!(tool.error);
    assert_eq!(tool.call_id.as_deref(), Some("toolu_0002"));
    assert_eq!(failed.text, "File does not exist.");
    assert_eq!(d.stats.skipped_thinking_blocks, 1);
    assert!(d.stats.unknown_types.is_empty() && d.stats.unknown_blocks.is_empty());
    assert_eq!(d.cursor, fixture("basic.jsonl").len() as u64);
}

#[test]
fn tolerant_counts_everything_it_skips() {
    let bytes = fixture("tolerant.jsonl");
    let d = parse_delta(&bytes, 0, false);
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
    assert_eq!(d.cursor, last_nl + 1);
    assert!(
        !d.events
            .iter()
            .any(|e| e.text.contains("still being written"))
    );
}

#[test]
fn args_summary_is_truncated_on_char_boundary() {
    let many: serde_json::Map<String, serde_json::Value> = (0..20)
        .map(|i| (format!("k{i:02}"), serde_json::json!("é".repeat(50))))
        .collect();
    let s = args_summary(&serde_json::Value::Object(many));
    assert_eq!(s.chars().count(), ARGS_SUMMARY_CHARS + 1);
    assert!(s.ends_with('…'));
    // A long value does not push out a short one (paths matter, docs/04 §2).
    let write =
        serde_json::json!({ "content": "x".repeat(5000), "file_path": "/work/example/a.md" });
    let s = args_summary(&write);
    assert!(s.contains("/work/example/a.md"), "{s}");
    assert!(s.contains(&format!("{}…", "x".repeat(ARGS_VALUE_CHARS))));
    assert_eq!(
        args_summary(&serde_json::json!({"b": 1, "a": 2})),
        r#"{"a":2,"b":1}"#
    );
}

fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aimem-adapters-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

#[test]
fn read_delta_continues_and_resets_on_truncation() {
    let bytes = fixture("basic.jsonl");
    let path = temp_file("resume.jsonl", &bytes);
    let all = read_delta(&path, 0).unwrap();
    let again = read_delta(&path, all.cursor).unwrap();
    assert!(again.events.is_empty() && !again.reset);

    std::fs::write(&path, &bytes[..100]).unwrap();
    let after = read_delta(&path, all.cursor).unwrap();
    assert!(after.reset);
    assert_eq!(after.cursor, 0, "100 bytes contain no complete line");
}

#[test]
fn read_delta_never_gets_stuck_on_an_oversized_line() {
    let mut bytes = vec![b'x'; 64];
    bytes.extend_from_slice(b"\n");
    bytes.extend_from_slice(&fixture("basic.jsonl"));
    let path = temp_file("oversized.jsonl", &bytes);
    let first = read_delta_limited(&path, 0, 16).unwrap();
    assert_eq!(first.stats.oversized, 1);
    assert_eq!(first.cursor, 16);
    let mut cursor = first.cursor;
    let mut events = 0;
    for _ in 0..10_000 {
        let d = read_delta_limited(&path, cursor, 4096).unwrap();
        events += d.events.len();
        if d.cursor == cursor {
            break;
        }
        cursor = d.cursor;
    }
    assert_eq!(cursor, bytes.len() as u64);
    assert_eq!(
        events,
        parse_delta(&fixture("basic.jsonl"), 0, false).events.len()
    );
}

fn corpus() -> Vec<u8> {
    let mut v = fixture("basic.jsonl");
    let mut t = fixture("tolerant.jsonl");
    t.push(b'\n');
    v.extend(t);
    v
}

proptest! {
    #[test]
    fn never_panics_on_arbitrary_bytes(bytes in proptest::collection::vec(any::<u8>(), 0..4096), full in any::<bool>()) {
        let d = parse_delta(&bytes, 0, full);
        prop_assert!(d.cursor <= bytes.len() as u64);
    }

    /// Reading in two deltas, split anywhere, equals reading once: hook and
    /// daemon see the same events whatever the timing.
    #[test]
    fn split_reads_equal_one_read(split in 0usize..8192) {
        let bytes = corpus();
        let split = split % (bytes.len() + 1);
        let whole = parse_delta(&bytes, 0, false);
        let first = parse_delta(&bytes[..split], 0, false);
        let rest = parse_delta(&bytes[first.cursor as usize..], first.cursor, false);
        let mut events = first.events.clone();
        events.extend(rest.events.clone());
        prop_assert_eq!(&events, &whole.events);
        let mut stats = first.stats.clone();
        stats.merge(&rest.stats);
        prop_assert_eq!(&stats, &whole.stats);
        prop_assert_eq!(rest.cursor, whole.cursor);
    }
}
