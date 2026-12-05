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
          {"type":"decision","title":"Use a local queue","body":"Offline runs matter.","evidence":"Prefer local queues"},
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
    assert_eq!(record["status"], "active");
    assert_eq!(record["ttl_class"], "none");
    assert_eq!(record["stale"], "no");
    assert_eq!(
        record["created_by"],
        serde_json::json!({"member_id": "local", "agent": "claude-code"})
    );
}
