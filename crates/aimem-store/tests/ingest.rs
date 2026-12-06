use aimem_providers::{ChatProvider, ChatRequest, Completion, ProviderError};
use aimem_schema::{Agent, Locator, Role, SessionEvent};
use aimem_store::{LocalStore, Selection};
use std::cell::Cell;

const PROMPT: &str = include_str!("../../../prompts/extract/v0.md");

struct Fake {
    called: Cell<u32>,
    reply: &'static str,
}

impl ChatProvider for Fake {
    fn chat(&self, request: &ChatRequest) -> Result<Completion, ProviderError> {
        self.called.set(self.called.get() + 1);
        assert!(request.json);
        assert!(request.messages[0].content.contains("Prefer local queues"));
        assert!(!request.messages[0].content.contains("synthetic-only"));
        Ok(Completion {
            text: self.reply.into(),
            model: "synthetic".into(),
            usage: aimem_providers::Usage {
                input_tokens: 34,
                output_tokens: 12,
                cached_input_tokens: 0,
            },
        })
    }
}

#[test]
fn spool_retry_validates_evidence_and_commits_once() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("test.sqlite3");
    let mut store = LocalStore::open(&db).unwrap();
    let event = SessionEvent {
        session_id: "synthetic".into(),
        agent: Agent::ClaudeCode,
        role: Role::User,
        text: "Prefer local queues because offline runs matter. password=synthetic-only".into(),
        ts: None,
        tool: None,
        locator: Locator {
            byte_offset: Some(18),
            block: 0,
            entry_id: None,
        },
    };
    let row = serde_json::json!({"turn_key": "ab".repeat(32), "event": event});
    let checkpoint = serde_json::json!({
        "cursor": {"offset": 128, "discarding": false, "file_id": null, "tail_hash": 0},
        "turn_key": vec![0; 32],
    });
    let segment = format!("{checkpoint}\n{row}\n");
    let selection = Selection {
        workspace_id: "example",
        session_id: "synthetic",
        version: "v0-test",
    };
    let bad = Fake {
        called: Cell::new(0),
        reply: "not JSON",
    };
    assert!(
        store
            .ingest_segment(selection, segment.as_bytes(), PROMPT, &bad)
            .is_err()
    );
    let good = Fake {
        called: Cell::new(0),
        reply: r#"{"records":[
          {"type":"decision","title":"Use a local queue","body":"Offline runs matter. Keep the retry queue local.","evidence":"Prefer local queues"},
          {"type":"fact","title":"Invented","body":"Unsupported.","evidence":"fabricated evidence"},
          {"type":"fact","title":"Missing fields"}
        ]}"#,
    };
    assert_eq!(
        store
            .ingest_segment(selection, segment.as_bytes(), PROMPT, &good)
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .ingest_segment(selection, segment.as_bytes(), PROMPT, &good)
            .unwrap(),
        0
    );
    assert_eq!(good.called.get(), 1);
    let saved = store.records("example").unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0]["record"]["trust"], "unverified");
    assert_eq!(saved[0]["evidence"]["origin"], "user");
    assert_eq!(saved[0]["evidence"]["locator"]["byte_offset"], 18);
    let indexed: i64 = rusqlite::Connection::open(&db)
        .unwrap()
        .query_row(
            "SELECT count(*) FROM memory_fts WHERE memory_fts MATCH 'local AND queue'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(indexed, 1, "record publication also indexes local memory");
    let usage: (i64, i64, i64) = rusqlite::Connection::open(&db)
        .unwrap()
        .query_row(
            "SELECT count(*), sum(tokens_in), sum(tokens_out) FROM extraction_attempt",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        usage,
        (2, 68, 24),
        "malformed replies still count toward usage"
    );
    let record = &saved[0]["record"];
    assert_eq!(record["scope"], "workspace");
    let id = record["id"].as_str().unwrap();
    let prior = "Keep the retry queue local.";
    let newer = "Offline runs matter.";
    let marker = serde_json::json!({
        "injected": [id], "workspace_id": "example",
        "boundary": {"offset": 80, "dev": 5, "ino": 7}
    });
    let checkpoint = serde_json::json!({
        "cursor": {"offset": 256, "file_id": {"dev": 5, "ino": 7}},
        "turn_key": vec![0; 32],
    });
    let mut segment = format!("{checkpoint}\n");
    for (offset, role, text, key) in [
        (45, "assistant", prior, "cd"),
        (90, "assistant", newer, "ef"),
        (
            130,
            "user",
            "Prefer local queues with two retry workers.",
            "11",
        ),
    ] {
        let row = serde_json::json!({
            "turn_key": key.repeat(32),
            "event": {"session_id":"synthetic","agent":"claude-code","role":role,
                      "text":text,"locator":{"byte_offset":offset,"block":0}},
        });
        segment.push_str(&format!("{row}\n"));
    }
    let replay = Fake {
        called: Cell::new(0),
        reply: r#"{"records":[
          {"type":"fact","title":"Before briefing","body":"Earlier evidence.","evidence":"Keep the retry queue local."},
          {"type":"fact","title":"Repeated briefing","body":"Echo only.","evidence":"Offline runs matter."},
          {"type":"fact","title":"Short overlap","body":"Candidate needs review.","evidence":"Offline"},
          {"type":"decision","title":"Retry workers","body":"Use two workers.","evidence":"Prefer local queues with two retry workers."}
        ]}"#,
    };
    let mut other_file = marker.clone();
    other_file["boundary"]["ino"] = 8.into();
    for (case, context) in [("guard-off", None), ("other-file", Some(&other_file))] {
        let copy = dir.path().join(format!("{case}.sqlite3"));
        rusqlite::Connection::open(&db)
            .unwrap()
            .execute("VACUUM INTO ?1", [copy.to_str().unwrap()])
            .unwrap();
        let mut control = LocalStore::open(&copy).unwrap();
        assert_eq!(
            control
                .ingest_segment_with_briefing(
                    selection,
                    segment.as_bytes(),
                    PROMPT,
                    &replay,
                    context
                )
                .unwrap(),
            4,
            "evidence remains eligible without a matching briefing boundary ({case})",
        );
        assert!(
            control
                .records("example")
                .unwrap()
                .iter()
                .any(|r| r["record"]["title"] == "Repeated briefing")
        );
    }
    assert_eq!(
        store
            .ingest_segment_with_briefing(
                selection,
                segment.as_bytes(),
                PROMPT,
                &replay,
                Some(&marker)
            )
            .unwrap(),
        3
    );
    let all = store.records("example").unwrap();
    assert!(
        all.iter()
            .any(|r| r["record"]["title"] == "Before briefing")
    );
    assert!(all.iter().any(|r| r["record"]["title"] == "Retry workers"));
    assert!(all.iter().any(|r| r["record"]["title"] == "Short overlap"));
    assert!(
        !all.iter()
            .any(|r| r["record"]["title"] == "Repeated briefing")
    );
    assert_eq!(record["status"], "active");
    assert_eq!(record["ttl_class"], "none");
    assert_eq!(record["stale"], "no");
    assert_eq!(
        record["created_by"],
        serde_json::json!({"member_id": "local", "agent": "claude-code"})
    );
}

#[test]
fn opening_an_existing_database_backfills_and_updates_fts() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("legacy.sqlite3");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(
        "CREATE TABLE memory (id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL,
                              content_fingerprint TEXT NOT NULL, payload TEXT NOT NULL,
                              UNIQUE (workspace_id, content_fingerprint));
         INSERT INTO memory VALUES ('id', 'w', 'f',
             '{\"record\":{\"scope\":\"workspace\",\"title\":\"Offline queue\",\"body\":\"SQLite\"}}');",
    ).unwrap();
    let _store = LocalStore::open(&db).unwrap();
    let matches = |term: &str| {
        conn.query_row(
            "SELECT count(*) FROM memory_fts WHERE memory_fts MATCH ?1",
            [term],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
    };
    assert_eq!(matches("offline"), 1);
    conn.execute_batch(
        "VACUUM;
         UPDATE memory SET payload = json_set(payload, '$.record.title', 'Durable queue') WHERE id = 'id';",
    ).unwrap();
    assert_eq!(matches("offline"), 0);
    assert_eq!(matches("durable"), 1);
}
