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
    ChangedDuringExtraction,
    Busy,
    Database(rusqlite::Error),
    Extraction(ExtractError),
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
                Self::Busy
            }
            _ => Self::Database(error),
        }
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

    fn initialize(mut connection: Connection) -> Result<Self, Error> {
        connection.busy_timeout(Duration::from_secs(2))?;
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
             CREATE TABLE IF NOT EXISTS extraction_attempt (
                workspace_id TEXT NOT NULL, extractor_version TEXT NOT NULL,
                chunk_hash TEXT NOT NULL, tokens_in INTEGER NOT NULL, tokens_out INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS memory (
                id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL, content_fingerprint TEXT NOT NULL,
                payload TEXT NOT NULL, UNIQUE (workspace_id, content_fingerprint)
             );",
        )?;
        let has_index: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = 'memory_fts')",
            [],
            |row| row.get(0),
        )?;
        if !has_index {
            let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute_batch(
                "CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(id UNINDEXED, title, body);
                 CREATE TRIGGER IF NOT EXISTS memory_fts_insert AFTER INSERT ON memory BEGIN
                    INSERT INTO memory_fts(id, title, body)
                    SELECT new.id, json_extract(new.payload, '$.record.title'),
                           json_extract(new.payload, '$.record.body')
                    WHERE json_extract(new.payload, '$.record.scope') = 'workspace';
                 END;
                 CREATE TRIGGER IF NOT EXISTS memory_fts_delete AFTER DELETE ON memory BEGIN
                    DELETE FROM memory_fts WHERE id = old.id;
                 END;
                 CREATE TRIGGER IF NOT EXISTS memory_fts_update AFTER UPDATE ON memory BEGIN
                    DELETE FROM memory_fts WHERE id = old.id;
                    INSERT INTO memory_fts(id, title, body)
                    SELECT new.id, json_extract(new.payload, '$.record.title'),
                           json_extract(new.payload, '$.record.body')
                    WHERE json_extract(new.payload, '$.record.scope') = 'workspace';
                 END;
                 INSERT INTO memory_fts(id, title, body)
                    SELECT id, json_extract(payload, '$.record.title'),
                           json_extract(payload, '$.record.body')
                    FROM memory
                    WHERE json_extract(payload, '$.record.scope') = 'workspace'
                    AND id NOT IN (SELECT id FROM memory_fts);",
            )?;
            tx.commit()?;
        }
        Ok(Self(connection))
    }

    pub fn ingest_segment(
        &mut self,
        selection: Selection<'_>,
        segment: &[u8],
        template: &str,
        provider: &impl ChatProvider,
    ) -> Result<usize, Error> {
        self.ingest_segment_with_briefing(selection, segment, template, provider, None)
    }

    pub fn ingest_segment_with_briefing(
        &mut self,
        selection: Selection<'_>,
        segment: &[u8],
        template: &str,
        provider: &impl ChatProvider,
        marker: Option<&Value>,
    ) -> Result<usize, Error> {
        let rows = parse_segment(segment, selection.session_id)?;
        let injected = self.echo_sources(selection.workspace_id, segment, marker)?;
        let mut keys = std::collections::BTreeSet::new();
        let mut pending = Vec::new();
        let mut chunk = Sha256::new();
        {
            let mut consumed = self.0.prepare(
                "SELECT EXISTS(SELECT 1 FROM consumed_turn
                 WHERE workspace_id = ?1 AND extractor_version = ?2 AND turn_key = ?3)",
            )?;
            for (key, event) in rows {
                let already_consumed: bool = consumed.query_row(
                    params![selection.workspace_id, selection.version, key],
                    |row| row.get(0),
                )?;
                if !already_consumed && keys.insert(key.clone()) {
                    chunk.update(key.as_bytes());
                    pending.push((key, event));
                }
            }
        }
        if pending.is_empty() {
            return Ok(0);
        }
        let chunk_hash = format!("{:x}", chunk.finalize());
        let (keys, events): (Vec<_>, Vec<_>) = pending.into_iter().unzip();
        let outcome = aimem_core::extract(provider, template, &events);
        if let Ok((_, usage)) | Err(ExtractError::Response(usage)) = &outcome {
            self.0.execute(
                "INSERT INTO extraction_attempt VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    selection.workspace_id,
                    selection.version,
                    chunk_hash,
                    i64::try_from(usage.input_tokens).map_err(|_| Error::InvalidSegment)?,
                    i64::try_from(usage.output_tokens).map_err(|_| Error::InvalidSegment)?
                ],
            )?;
        }
        let (mut notes, usage) = outcome.map_err(Error::Extraction)?;
        notes.retain(|note| {
            let Some(offset) = note.locator.byte_offset else {
                return true;
            };
            let excerpt = normalize_echo(&note.excerpt);
            if excerpt.chars().count() < 12 {
                return true;
            }
            !injected.iter().any(|(boundary, source)| {
                offset >= *boundary
                    && source.contains(&excerpt)
                    && (note.origin != "user"
                        || events.iter().any(|event| {
                            event.role == aimem_schema::Role::User
                                && event.locator == note.locator
                                && *source == normalize_echo(&event.text)
                        }))
            })
        });
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut claimed = 0;
        for key in &keys {
            claimed += tx.execute(
                "INSERT INTO consumed_turn VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
                params![selection.workspace_id, selection.version, key],
            )?;
        }
        if claimed == 0 {
            return Ok(0);
        }
        if claimed != keys.len() {
            return Err(Error::ChangedDuringExtraction);
        }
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
                chunk_hash,
                i64::try_from(usage.input_tokens).map_err(|_| Error::InvalidSegment)?,
                i64::try_from(usage.output_tokens).map_err(|_| Error::InvalidSegment)?
            ],
        )?;
        tx.commit()?;
        Ok(inserted)
    }

    fn echo_sources(
        &self,
        workspace: &str,
        segment: &[u8],
        marker: Option<&Value>,
    ) -> Result<Vec<(u64, String)>, Error> {
        let Some(marker) = marker else {
            return Ok(Vec::new());
        };
        let markers = marker
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(std::slice::from_ref(marker));
        let header: Value = serde_json::from_slice(
            segment
                .split(|byte| *byte == b'\n')
                .next()
                .unwrap_or_default(),
        )
        .map_err(|_| Error::InvalidSegment)?;
        let file = &header["cursor"]["file_id"];
        let mut sources = Vec::new();
        let mut query = self
            .0
            .prepare("SELECT payload FROM memory WHERE workspace_id = ?1 AND id = ?2")?;
        for marker in markers.iter().take(25) {
            if marker["workspace_id"].as_str() != Some(workspace)
                || ["dev", "ino"]
                    .iter()
                    .any(|key| file[key].as_u64().is_none() || file[key] != marker["boundary"][key])
            {
                continue;
            }
            let (Some(boundary), Some(ids)) = (
                marker["boundary"]["offset"].as_u64(),
                marker["injected"].as_array(),
            ) else {
                continue;
            };
            for id in ids.iter().take(6).filter_map(Value::as_str) {
                let mut rows = query.query(params![workspace, id])?;
                let Some(row) = rows.next()? else { continue };
                let payload: String = row.get(0)?;
                let Ok(payload) = serde_json::from_str::<Value>(&payload) else {
                    continue;
                };
                let record = &payload["record"];
                if record["workspace_id"].as_str() != Some(workspace) {
                    continue;
                }
                for (field, limit) in [("title", 120), ("body", 480)] {
                    if let Some(text) = record[field].as_str() {
                        sources.push((
                            boundary,
                            normalize_echo(&text.chars().take(limit).collect::<String>()),
                        ));
                    }
                }
            }
        }
        Ok(sources)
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

fn normalize_echo(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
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
