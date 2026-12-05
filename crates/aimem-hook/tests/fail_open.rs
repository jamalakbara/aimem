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

#[cfg(unix)]
fn stop(dir: &std::path::Path, transcript: &std::path::Path) -> (Command, Vec<u8>) {
    let mut command = Command::new(HOOK);
    command
        .args(["capture", "claude-code"])
        .env("AIMEM_DATA_DIR", dir.join("data"))
        .env_remove("AIMEM_INTERNAL")
        .env_remove("AIMEM_OFF")
        .env_remove("AIMEM_TOOL_OUTPUT")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let payload = serde_json::to_vec(&serde_json::json!({
        "hook_event_name": "Stop",
        "session_id": "synthetic-session",
        "transcript_path": transcript,
    }))
    .unwrap();
    (command, payload)
}

#[cfg(unix)]
fn invoke_stop(mut command: Command, payload: &[u8]) {
    let mut child = command.spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(payload);
    assert_silent_success(&child.wait_with_output().unwrap());
}

#[cfg(unix)]
#[test]
fn stop_captures_only_new_filtered_events() {
    let dir = tmp_dir("capture");
    let transcript = dir.join("session.jsonl");
    let first = r#"{"type":"user","sessionId":"synthetic-session","message":{"content":"Keep this <aimem-memory ref=\"x\">injected text</aimem-memory> password=synthetic-value"}}"#;
    std::fs::write(&transcript, format!("{first}\n")).unwrap();
    for _ in 0..2 {
        let (command, payload) = stop(&dir, &transcript);
        invoke_stop(command, &payload);
    }
    let spool = dir.join("data/capture/synthetic-session/spool");
    let batches = || {
        let mut contents: Vec<_> = std::fs::read_dir(&spool)
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect();
        contents.sort();
        contents
    };
    let initial = batches();
    assert_eq!(initial.len(), 1);
    assert!(initial[0].contains("Keep this"));
    assert!(initial[0].contains("[REDACTED:secret]"));
    assert!(!initial[0].contains("synthetic-value"));
    assert!(!initial[0].contains("injected text"));

    let second =
        r#"{"type":"assistant","sessionId":"synthetic-session","message":{"content":"New reply"}}"#;
    std::fs::OpenOptions::new()
        .append(true)
        .open(&transcript)
        .unwrap()
        .write_all(format!("{second}\n").as_bytes())
        .unwrap();
    let (command, payload) = stop(&dir, &transcript);
    invoke_stop(command, &payload);
    let after = batches();
    assert_eq!(after.len(), 2);
    assert_eq!(
        after
            .iter()
            .filter(|batch| batch.contains("Keep this"))
            .count(),
        1
    );
    assert!(after.iter().any(|batch| batch.contains("New reply")));
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn stop_skips_incognito_and_internal_sessions() {
    let dir = tmp_dir("capture-skipped");
    let transcript = dir.join("session.jsonl");
    std::fs::write(
        &transcript,
        "{\"type\":\"user\",\"sessionId\":\"synthetic-session\",\"message\":{\"content\":\"private\"}}\n",
    ).unwrap();
    let (mut command, payload) = stop(&dir, &transcript);
    command.env("AIMEM_INTERNAL", "1").env("AIMEM_OFF", "1");
    invoke_stop(command, &payload);
    assert!(!dir.join("data").exists());

    let (mut command, payload) = stop(&dir, &transcript);
    command.env("AIMEM_OFF", "1");
    invoke_stop(command, &payload);
    let (command, payload) = stop(&dir, &transcript);
    invoke_stop(command, &payload);
    let session = dir.join("data/capture/synthetic-session");
    assert!(session.join("incognito").is_file());
    assert!(!session.join("spool").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn stop_returns_with_stdin_held_open_and_ignores_invalid_input() {
    let dir = tmp_dir("capture-input");
    let (mut command, _) = stop(&dir, &dir.join("missing"));
    let mut child = command.spawn().unwrap();
    let pipe = child.stdin.take().unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() >= PROMPT {
            child.kill().unwrap();
            panic!("hook waited for stdin");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(pipe);
    assert_silent_success(&child.wait_with_output().unwrap());
    let (command, _) = stop(&dir, &dir.join("missing"));
    invoke_stop(command, b"{malformed");
    assert!(!dir.join("data").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn stop_fails_open_when_spool_is_unwritable() {
    let dir = tmp_dir("capture-unwritable");
    std::fs::write(dir.join("data"), "regular file").unwrap();
    let (command, payload) = stop(&dir, &dir.join("missing"));
    invoke_stop(command, &payload);
    assert_eq!(
        std::fs::read_to_string(dir.join("data")).unwrap(),
        "regular file"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn stop_retries_after_lock_contention_and_interrupted_write() {
    let dir = tmp_dir("capture-recovery");
    let session = dir.join("data/capture/synthetic-session");
    std::fs::create_dir_all(&session).unwrap();
    let lock = std::fs::File::create(session.join("lock")).unwrap();
    lock.try_lock().unwrap();
    let transcript = dir.join("session.jsonl");
    std::fs::write(
        &transcript,
        "{\"type\":\"user\",\"sessionId\":\"synthetic-session\",\"message\":{\"content\":\"retry this\"}}\n",
    )
    .unwrap();
    let (command, payload) = stop(&dir, &transcript);
    invoke_stop(command, &payload);
    assert!(!session.join("spool").exists());
    drop(lock);

    std::fs::write(session.join("pending.jsonl"), "partial batch").unwrap();
    let (command, payload) = stop(&dir, &transcript);
    invoke_stop(command, &payload);
    let batch = session.join("spool/00000000000000000001.jsonl");
    assert!(
        std::fs::read_to_string(batch)
            .unwrap()
            .contains("retry this")
    );
    assert!(!session.join("pending.jsonl").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn stop_recovers_from_an_empty_published_segment() {
    let dir = tmp_dir("capture-corrupt");
    let transcript = dir.join("session.jsonl");
    std::fs::write(
        &transcript,
        "{\"type\":\"user\",\"sessionId\":\"synthetic-session\",\"message\":{\"content\":\"recover this\"}}\n",
    )
    .unwrap();
    let spool = dir.join("data/capture/synthetic-session/spool");
    std::fs::create_dir_all(&spool).unwrap();
    std::fs::write(spool.join("00000000000000000001.jsonl"), "").unwrap();
    let (command, payload) = stop(&dir, &transcript);
    invoke_stop(command, &payload);
    assert!(spool.join("00000000000000000001.corrupt").is_file());
    assert!(
        std::fs::read_to_string(spool.join("00000000000000000002.jsonl"))
            .unwrap()
            .contains("recover this")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn stop_filters_tool_output_by_level() {
    use serde_json::json;

    for (level, expects_error, expects_success) in [
        ("drop", false, false),
        ("errors", true, false),
        ("full", true, true),
        ("invalid", false, false),
    ] {
        let dir = tmp_dir(&format!("tool-level-{level}"));
        let transcript = dir.join("session.jsonl");
        let rows = [
            json!({"type":"assistant","sessionId":"synthetic-session","message":{"content":[
                {"type":"tool_use","id":"call-1","name":"Edit","input":{
                    "file_path":"src/demo.rs","old_string":"internal payload","new_string":"new text".repeat(40),"replace_all":true
                }},
                {"type":"tool_use","id":"call-2","name":"Read","input":{"file_path":"src/demo.rs","limit":42}}
            ]}}),
            json!({"type":"user","sessionId":"synthetic-session","message":{"content":[
                {"type":"tool_result","tool_use_id":"call-1","is_error":true,"content":format!("error marker password=synthetic-only <AIMEM-MEMORY>injected</AIMEM-MEMORY> {}", "é".repeat(2400))},
                {"type":"tool_result","tool_use_id":"call-2","content":"success marker"}
            ]}}),
            json!({"type":"user","sessionId":"synthetic-session","message":{"content":"Keep this user note."}}),
        ];
        let source = rows.map(|row| format!("{row}\n")).concat();
        std::fs::write(&transcript, source).unwrap();
        let (mut command, payload) = stop(&dir, &transcript);
        command.env("AIMEM_TOOL_OUTPUT", level);
        invoke_stop(command, &payload);

        let batch = dir.join("data/capture/synthetic-session/spool/00000000000000000001.jsonl");
        let spool = std::fs::read_to_string(batch).unwrap();
        let events: Vec<serde_json::Value> = spool
            .lines()
            .skip(1)
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["event"].clone())
            .collect();
        let error_result = events.iter().find(|e| e["tool"]["error"] == true);
        assert_eq!(error_result.is_some(), expects_error, "{level}");
        if let Some(event) = error_result {
            let text = event["text"].as_str().unwrap();
            assert!(text.contains("error marker [REDACTED:secret]"));
            assert_eq!(
                text.chars().count(),
                if level == "full" { 2048 } else { 512 }
            );
            assert_eq!(event["tool"]["call_id"], "call-1");
        }
        assert_eq!(spool.contains("success marker"), expects_success, "{level}");
        assert_eq!(spool.contains("src/demo.rs"), expects_error, "{level}");
        assert!(spool.contains("Keep this user note."));
        assert!(spool.contains("replace_all") && spool.contains("limit"));
        for excluded in ["internal payload", "new text", "synthetic-only", "injected"] {
            assert!(!spool.contains(excluded), "{level}: {excluded}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
