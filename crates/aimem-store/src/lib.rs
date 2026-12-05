//! Transactional SQLite storage for the local extraction path.

use aimem_core::ExtractError;
use aimem_providers::ChatProvider;
use aimem_schema::SessionEvent;
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Duration;

#[derive(Debug)]
pub enum Error {
    InvalidSegment,
    Database(rusqlite::Error),
    Extraction(ExtractError),
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

#[derive(Clone, Copy)]
pub struct Selection<'a> {
    pub workspace_id: &'a str,
    pub session_id: &'a str,
    pub version: &'a str,
}

pub struct LocalStore(Connection);

impl LocalStore {
    pub fn open(path: &Path) -> Result<Self, Error> {
        Self::initialize(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self, Error> {
        Self::initialize(Connection::open_in_memory()?)
    }

    fn initialize(connection: Connection) -> Result<Self, Error> {
        connection.busy_timeout(Duration::ZERO)?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS consumed_turn (
                workspace_id TEXT NOT NULL, extractor_version TEXT NOT NULL,
                turn_key TEXT NOT NULL,
                PRIMARY KEY (workspace_id, extractor_version, turn_key)
             );
             CREATE TABLE IF NOT EXISTS extraction_chunk (
                workspace_id TEXT NOT NULL, extractor_version TEXT NOT NULL,
                chunk_hash TEXT NOT NULL, tokens_in INTEGER NOT NULL, tokens_out INTEGER NOT NULL,
                PRIMARY KEY (workspace_id, extractor_version, chunk_hash)
             );
             CREATE TABLE IF NOT EXISTS memory (
                id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, content_fingerprint TEXT NOT NULL,
                payload TEXT NOT NULL, UNIQUE (workspace_id, content_fingerprint)
             );",
        )?;
        Ok(Self(connection))
    }

    pub fn ingest_segment(
        &mut self,
        selection: Selection<'_>,
        segment: &[u8],
        template: &str,
        provider: &impl ChatProvider,
    ) -> Result<usize, Error> {
        let rows = parse_segment(segment, selection.session_id)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut events = Vec::new();
        let mut chunk = Sha256::new();
        for (key, event) in rows {
            let inserted = tx.execute(
                "INSERT INTO consumed_turn VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
                params![selection.workspace_id, selection.version, key],
            )?;
            if inserted != 0 {
                chunk.update(key.as_bytes());
                events.push(event);
            }
        }
        if events.is_empty() {
            tx.commit()?;
            return Ok(0);
        }
        let (notes, usage) =
            aimem_core::extract(provider, template, &events).map_err(Error::Extraction)?;
        let now: String =
            tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now')", [], |row| {
                row.get(0)
            })?;
        let mut inserted = 0;
        for note in notes {
            let fingerprint = fingerprint(&note.title, &note.body);
            let id = ulid::Ulid::new().to_string();
            let payload = json!({
                "record": {
                    "id": id, "workspace_id": selection.workspace_id, "type": note.kind,
                    "title": note.title, "body": note.body, "lang": "und",
                    "status": "active", "trust": "unverified", "confidence": null,
                    "scope": "workspace", "content_fingerprint": fingerprint,
                    "source_kind": "session", "created_by": {"member_id": "local", "agent": "claude-code"},
                    "tags": [], "ttl_class": "none", "stale": "no",
                    "extractor_version": selection.version, "version": 1,
                    "created_at": now, "updated_at": now
                },
                "evidence": {
                    "record_id": id, "session_id": selection.session_id, "excerpt": note.excerpt,
                    "locator": note.locator, "origin": note.origin, "echo": false, "captured_at": now
                }
            });
            inserted += tx.execute(
                "INSERT INTO memory VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (workspace_id, content_fingerprint) DO NOTHING",
                params![id, selection.workspace_id, fingerprint, payload.to_string()],
            )?;
        }
        tx.execute(
            "INSERT INTO extraction_chunk VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                selection.workspace_id,
                selection.version,
                format!("{:x}", chunk.finalize()),
                i64::try_from(usage.input_tokens).map_err(|_| Error::InvalidSegment)?,
                i64::try_from(usage.output_tokens).map_err(|_| Error::InvalidSegment)?
            ],
        )?;
        tx.commit()?;
        Ok(inserted)
    }

    pub fn records(&self, workspace: &str) -> Result<Vec<Value>, Error> {
        let mut query = self
            .0
            .prepare("SELECT payload FROM memory WHERE workspace_id = ?1 ORDER BY id")?;
        let rows = query.query_map([workspace], |row| row.get::<_, String>(0))?;
        rows.map(|row| serde_json::from_str(&row?).map_err(|_| Error::InvalidSegment))
            .collect()
    }
}

fn fingerprint(title: &str, body: &str) -> String {
    let content = [title, body].map(|s| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    });
    format!(
        "{:x}",
        Sha256::digest(format!("{}\n{}", content[0], content[1]))
    )
}

fn parse_segment(segment: &[u8], session: &str) -> Result<Vec<(String, SessionEvent)>, Error> {
    if segment.len() > 2 * 1024 * 1024 || !segment.ends_with(b"\n") {
        return Err(Error::InvalidSegment);
    }
    let text = std::str::from_utf8(segment).map_err(|_| Error::InvalidSegment)?;
    let mut lines = text.lines();
    let header: Value = serde_json::from_str(lines.next().ok_or(Error::InvalidSegment)?)
        .map_err(|_| Error::InvalidSegment)?;
    if !header["cursor"]["offset"].is_u64()
        || serde_json::from_value::<[u8; 32]>(header["turn_key"].clone()).is_err()
    {
        return Err(Error::InvalidSegment);
    }
    lines
        .map(|line| {
            let row: Value = serde_json::from_str(line).map_err(|_| Error::InvalidSegment)?;
            let key = row["turn_key"]
                .as_str()
                .filter(|key| {
                    key.len() == 64
                        && key
                            .bytes()
                            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                })
                .ok_or(Error::InvalidSegment)?;
            let event: SessionEvent =
                serde_json::from_value(row["event"].clone()).map_err(|_| Error::InvalidSegment)?;
            if event.session_id != session || event.agent != aimem_schema::Agent::ClaudeCode {
                return Err(Error::InvalidSegment);
            }
            Ok((key.to_owned(), event))
        })
        .collect()
}
