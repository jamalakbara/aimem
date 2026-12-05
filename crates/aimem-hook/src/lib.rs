//! aimem-hook: the binary agents call on hook events.
//!
//! Invariants (AGENTS.md #2, #7; docs/11 §1, docs/17 §3):
//! - fail-open: every error ends in exit code 0 with no output;
//! - no network, no waiting on an LLM or a server;
//! - `AIMEM_INTERNAL=1` sessions are skipped.
//!
//! M0 skeleton: no real hook logic yet (that is M1). The hidden `__probe-fts`
//! subcommand exists only to measure start time with SQLite + one FTS5 query
//! (docs/15, D35) and is replaced by the real cache reader in M1.

use std::io::{self, Read, Write};

/// Upper bound on hook input read from stdin. Hook payloads are small JSON
/// metadata; anything larger is drained up to this limit and ignored.
pub const MAX_STDIN_BYTES: u64 = 8 * 1024 * 1024;

/// Hidden measurement subcommand (not a stable interface).
pub const PROBE_FTS: &str = "__probe-fts";

/// Maximum rows the probe fetches, mirroring a small briefing lookup.
pub const PROBE_LIMIT: i64 = 5;

#[derive(Debug)]
pub enum HookError {
    Io(io::Error),
    Sqlite(rusqlite::Error),
    Usage(&'static str),
}

impl From<io::Error> for HookError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<rusqlite::Error> for HookError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

/// Runs one hook invocation. `args` excludes the program name.
///
/// Callers must treat every `Err` as "do nothing" and still exit 0.
pub fn run<R: Read, W: Write>(
    args: &[String],
    internal_session: bool,
    stdin: R,
    mut stdout: W,
) -> Result<(), HookError> {
    if internal_session {
        return Ok(());
    }
    drain(stdin)?;
    match args.first().map(String::as_str) {
        Some(PROBE_FTS) => {
            let [_, db, query] = args else {
                return Err(HookError::Usage("__probe-fts <db> <query>"));
            };
            let n = probe_fts(db, query)?;
            writeln!(stdout, "matches={n}")?;
            Ok(())
        }
        // No hook events are handled yet (M1).
        _ => Ok(()),
    }
}

fn drain<R: Read>(stdin: R) -> io::Result<()> {
    io::copy(&mut stdin.take(MAX_STDIN_BYTES), &mut io::sink()).map(|_| ())
}

/// Opens a read-only SQLite cache and runs one ranked FTS5 query.
/// Returns the number of rows fetched (at most [`PROBE_LIMIT`]).
pub fn probe_fts(db: &str, query: &str) -> Result<usize, HookError> {
    use rusqlite::{Connection, OpenFlags};
    let conn = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let mut stmt = conn.prepare(
        "SELECT title, body FROM records_fts WHERE records_fts MATCH ?1 ORDER BY rank LIMIT ?2",
    )?;
    let rows = stmt.query_map((query, PROBE_LIMIT), |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut n = 0;
    for row in rows {
        row?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn no_event_handling_yet_prints_nothing() {
        let mut out = Vec::new();
        run(&[], false, &b"{\"hook_event_name\":\"Stop\"}"[..], &mut out).unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn internal_session_is_skipped_without_reading_stdin() {
        struct Panics;
        impl Read for Panics {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                panic!("stdin must not be read for internal sessions")
            }
        }
        let mut out = Vec::new();
        run(&args(&[PROBE_FTS, "x", "y"]), true, Panics, &mut out).unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn probe_usage_error_is_an_error_not_a_panic() {
        let mut out = Vec::new();
        let r = run(&args(&[PROBE_FTS]), false, &b""[..], &mut out);
        assert!(matches!(r, Err(HookError::Usage(_))));
    }

    #[test]
    fn probe_missing_db_is_an_error_and_does_not_create_it() {
        let dir = std::env::temp_dir().join(format!("aimem-hook-test-{}", std::process::id()));
        let db = dir.join("missing.db");
        let r = probe_fts(db.to_str().unwrap(), "alpha");
        assert!(r.is_err());
        assert!(!db.exists());
    }
}
