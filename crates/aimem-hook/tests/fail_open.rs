//! Chaos-style checks on the real binary: whatever happens, exit 0 and no
//! stray output (docs/11 §1, §7; AGENTS.md #2, #7).

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Generous bound for "returned promptly" on slow CI machines; the real
/// budget is far smaller (docs/11 §1).
const PROMPT: Duration = Duration::from_secs(2);

const HOOK: &str = env!("CARGO_BIN_EXE_aimem-hook");

fn tmp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("aimem-hook-it-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(args: &[&str], stdin: &[u8], internal: bool) -> Output {
    let mut cmd = Command::new(HOOK);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("AIMEM_INTERNAL");
    if internal {
        cmd.env("AIMEM_INTERNAL", "1");
    }
    let mut child = cmd.spawn().unwrap();
    // The child may exit before reading everything; a broken pipe is fine.
    let _ = child.stdin.take().unwrap().write_all(stdin);
    child.wait_with_output().unwrap()
}

fn assert_silent_success(out: &Output) {
    assert_eq!(out.status.code(), Some(0), "exit code");
    assert!(
        out.stdout.is_empty(),
        "stdout: {:?}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        out.stderr.is_empty(),
        "stderr: {:?}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn fts_db(dir: &std::path::Path) -> PathBuf {
    let db = dir.join("cache.db");
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(
        "CREATE VIRTUAL TABLE records_fts USING fts5(title, body);
         INSERT INTO records_fts VALUES ('alpha decision', 'use sqlite for the local cache');
         INSERT INTO records_fts VALUES ('beta note', 'hooks never touch the network');",
    )
    .unwrap();
    db
}

#[test]
fn garbage_stdin() {
    assert_silent_success(&run(&[], b"\x00\xff not json {{{", false));
}

#[test]
fn empty_stdin() {
    assert_silent_success(&run(&[], b"", false));
}

#[test]
fn oversized_stdin() {
    let big = vec![b'x'; 16 * 1024 * 1024];
    assert_silent_success(&run(&[], &big, false));
}

#[test]
fn unknown_arguments() {
    assert_silent_success(&run(&["--no-such-flag", "x"], b"{}", false));
}

#[test]
fn internal_session_is_skipped() {
    let dir = tmp_dir("internal");
    let db = fts_db(&dir);
    let out = run(&["__probe-fts", db.to_str().unwrap(), "alpha"], b"{}", true);
    assert_silent_success(&out);
}

#[test]
fn probe_missing_db() {
    let dir = tmp_dir("missing");
    let db = dir.join("nope.db");
    assert_silent_success(&run(
        &["__probe-fts", db.to_str().unwrap(), "alpha"],
        b"{}",
        false,
    ));
    assert!(!db.exists(), "read-only open must not create the cache");
}

#[test]
fn probe_corrupt_db() {
    let dir = tmp_dir("corrupt");
    let db = dir.join("cache.db");
    std::fs::write(&db, b"this is not a sqlite database at all, just bytes").unwrap();
    assert_silent_success(&run(
        &["__probe-fts", db.to_str().unwrap(), "alpha"],
        b"{}",
        false,
    ));
}

#[test]
fn probe_invalid_fts_query() {
    let dir = tmp_dir("badquery");
    let db = fts_db(&dir);
    assert_silent_success(&run(
        &["__probe-fts", db.to_str().unwrap(), "\"unbalanced"],
        b"{}",
        false,
    ));
}

#[test]
fn probe_reports_matches() {
    let dir = tmp_dir("ok");
    let db = fts_db(&dir);
    let out = run(
        &["__probe-fts", db.to_str().unwrap(), "network"],
        b"{}",
        false,
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "matches=1\n");
}

#[test]
fn stdin_left_open_does_not_block() {
    let mut child = Command::new(HOOK)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("AIMEM_INTERNAL")
        .spawn()
        .unwrap();
    // Keep the write end open (no EOF) while the hook runs.
    let stdin = child.stdin.take().unwrap();
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert_eq!(status.code(), Some(0));
            break;
        }
        if start.elapsed() > PROMPT {
            let _ = child.kill();
            panic!("hook blocked on an open stdin");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
}

#[test]
fn probe_locked_cache_is_skipped_not_waited_on() {
    let dir = tmp_dir("locked");
    let db = fts_db(&dir);
    let lock = rusqlite::Connection::open(&db).unwrap();
    lock.execute_batch("BEGIN EXCLUSIVE; INSERT INTO records_fts VALUES ('x', 'y');")
        .unwrap();
    let start = Instant::now();
    let out = run(
        &["__probe-fts", db.to_str().unwrap(), "alpha"],
        b"{}",
        false,
    );
    let elapsed = start.elapsed();
    lock.execute_batch("ROLLBACK;").unwrap();
    assert_silent_success(&out);
    assert!(
        elapsed < PROMPT,
        "hook waited {elapsed:?} on a locked cache"
    );
}
