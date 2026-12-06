//! Bounded, local capture for the Claude Code Stop and SessionEnd hooks.

mod filter;

use filter::ToolOutput;

use aimem_adapters::{Cursor, FsSource, claude_code};
use aimem_schema::SessionEvent;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{Mode, OFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const INPUT_LIMIT: usize = 64 * 1024;
const DELTA_LIMIT: u64 = 256 * 1024;
const INPUT_BUDGET: Duration = Duration::from_millis(25);
const CAPTURE_BUDGET: Duration = Duration::from_millis(90);

#[derive(Default, Deserialize, Serialize)]
struct Checkpoint {
    cursor: Cursor,
    turn_key: [u8; 32],
}

#[derive(Serialize)]
struct Row<'a> {
    turn_key: String,
    event: &'a SessionEvent,
}

pub fn run() -> io::Result<()> {
    let start = Instant::now();
    let input = read_input(start + INPUT_BUDGET)?;
    let Some(stop) = claude_code::hook::parse_capture_notification(&input) else {
        return Ok(());
    };
    if !stop.transcript_path.is_absolute() || !valid_session_id(&stop.session_id) {
        return Ok(());
    }
    let Some(data) = data_dir() else {
        return Ok(());
    };
    let off = std::env::var_os("AIMEM_OFF").is_some_and(|value| value == "1");
    let tool_output = ToolOutput::from_setting(std::env::var_os("AIMEM_TOOL_OUTPUT").as_deref());
    capture(&data, stop, off, tool_output, || {
        Instant::now() < start + CAPTURE_BUDGET
    })
}

pub(crate) fn read_input(deadline: Instant) -> io::Result<Vec<u8>> {
    let stdin = io::stdin();
    let mut ready = [PollFd::new(&stdin, PollFlags::IN)];
    let mut input = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: remaining.subsec_nanos().into(),
        };
        match poll(&mut ready, Some(&timeout)) {
            Ok(0) => return Err(io::ErrorKind::TimedOut.into()),
            Err(rustix::io::Errno::INTR) => continue,
            result => result?,
        };
        let n = match rustix::io::read(&stdin, &mut buf[..]) {
            Err(rustix::io::Errno::INTR) => continue,
            result => result?,
        };
        if n == 0 {
            return Ok(input);
        }
        if input.len() + n > INPUT_LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        input.extend_from_slice(&buf[..n]);
    }
}

pub(crate) fn data_dir() -> Option<PathBuf> {
    for (name, suffix) in [
        ("AIMEM_DATA_DIR", ""),
        ("XDG_DATA_HOME", "aimem"),
        ("HOME", ".local/share/aimem"),
    ] {
        let Some(base) = std::env::var_os(name).map(PathBuf::from) else {
            continue;
        };
        if base.is_absolute() {
            return Some(if suffix.is_empty() {
                base
            } else {
                base.join(suffix)
            });
        }
        if name == "AIMEM_DATA_DIR" {
            return None;
        }
    }
    None
}

pub(crate) fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn capture(
    data: &Path,
    stop: claude_code::hook::CaptureNotification,
    off: bool,
    tool_output: ToolOutput,
    time_left: impl Fn() -> bool,
) -> io::Result<()> {
    let session = data.join("capture").join(&stop.session_id);
    private_dir(&session)?;
    let marker = session.join("incognito");
    if off {
        open_regular(&marker, OFlags::WRONLY | OFlags::CREATE)?;
        return Ok(());
    }
    let lock = open_regular(&session.join("lock"), OFlags::RDWR | OFlags::CREATE)?;
    if lock.try_lock().is_err() || !time_left() {
        return Ok(());
    }
    match marker.symlink_metadata() {
        Ok(_) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    let transcript = open_regular(&stop.transcript_path, OFlags::RDONLY)?;
    let spool = session.join("spool");
    if !spool.exists() {
        // A bad marker must not stop local capture.
        let _ = crate::briefing::bind_startup_boundary(&session, &transcript);
    }
    private_dir(&spool)?;
    let (sequence, mut checkpoint) = latest(&spool, &time_left)?;
    let delta = claude_code::read_capture_delta_from(
        &mut FsSource::from_file(transcript),
        &checkpoint.cursor,
        DELTA_LIMIT,
    )?;
    if delta.cursor == checkpoint.cursor || !time_left() {
        return Ok(());
    }
    if delta.reset {
        checkpoint.turn_key = [0; 32];
    }
    checkpoint.cursor = delta.cursor;

    let mut rows = Vec::new();
    for mut event in delta.events {
        if !time_left() {
            return Ok(());
        }
        if event.session_id != stop.session_id || !filter::sanitize(&mut event, tool_output) {
            continue;
        }
        checkpoint.turn_key = turn_key(checkpoint.turn_key, &event)?;
        json_line(
            &mut rows,
            &Row {
                turn_key: format!(
                    "{:x}",
                    sha2::digest::Output::<Sha256>::from(checkpoint.turn_key)
                ),
                event: &event,
            },
        )?;
    }
    if !time_left() {
        return Ok(());
    }
    let next = sequence.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
    let pending = session.join("pending.jsonl");
    match fs::remove_file(&pending) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut file = open_regular(&pending, OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL)?;
    json_line(&mut file, &checkpoint)?;
    file.write_all(&rows)?;
    file.sync_data()?;
    match marker.symlink_metadata() {
        Ok(_) => {
            fs::remove_file(pending)?;
            return Ok(());
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    // A cursor is visible only together with its complete batch. An
    // interrupted write leaves the old cursor and a replaceable temp file.
    fs::rename(pending, spool.join(format!("{next:020}.jsonl")))
}

fn latest(spool: &Path, time_left: impl Fn() -> bool) -> io::Result<(u64, Checkpoint)> {
    let mut sequence = 0;
    let mut committed = Vec::new();
    for entry in fs::read_dir(spool)? {
        if !time_left() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let name = entry?.file_name();
        let Some((index, extension)) = name.to_str().and_then(|name| name.split_once('.')) else {
            continue;
        };
        if index.len() != 20 || !matches!(extension, "jsonl" | "corrupt") {
            continue;
        }
        if let Ok(n) = index.parse::<u64>() {
            sequence = sequence.max(n);
            if extension == "jsonl" {
                committed.push(n);
            }
        }
    }
    committed.sort_unstable_by(|a, b| b.cmp(a));
    for candidate in committed {
        if !time_left() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let path = spool.join(format!("{candidate:020}.jsonl"));
        match read_checkpoint(&path) {
            Ok(checkpoint) => return Ok((sequence, checkpoint)),
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                fs::rename(path, spool.join(format!("{candidate:020}.corrupt")))?;
            }
            Err(error) => return Err(error),
        }
    }
    Ok((sequence, Checkpoint::default()))
}

fn read_checkpoint(path: &Path) -> io::Result<Checkpoint> {
    let mut file = open_regular(path, OFlags::RDONLY)?;
    if file.metadata()?.len() == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0];
    file.read_exact(&mut last)?;
    if last != *b"\n" {
        return Err(io::ErrorKind::InvalidData.into());
    }
    file.rewind()?;
    let mut header = Vec::new();
    BufReader::new(file.take(4096)).read_until(b'\n', &mut header)?;
    if !header.ends_with(b"\n") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    serde_json::from_slice(&header)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

pub(crate) fn private_dir(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

pub(crate) fn open_regular(path: &Path, flags: OFlags) -> io::Result<File> {
    let fd = rustix::fs::open(
        path,
        flags | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )?;
    let file = File::from(fd);
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(file)
}

fn json_line(mut out: impl Write, value: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut out, value)?;
    out.write_all(b"\n")
}

fn turn_key(previous: [u8; 32], event: &SessionEvent) -> io::Result<[u8; 32]> {
    // Agent-assigned IDs, timestamps, and byte offsets are provenance only.
    let content = serde_json::to_vec(&(
        event.role,
        &event.text,
        event.tool.as_ref().map(|tool| (&tool.name, tool.error)),
    ))?;
    let mut hash = Sha256::new();
    hash.update(event.session_id.as_bytes());
    hash.update(previous);
    hash.update(Sha256::digest(content));
    Ok(hash.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turn_key_matches_contract_for_repeated_normalized_text() {
        #[derive(Deserialize)]
        struct Vector {
            session_id: String,
            source_text: String,
            normalized_text: String,
            keys: Vec<String>,
        }

        let vector: Vector =
            serde_json::from_str(include_str!("../../../fixtures/contracts/turn-key.json"))
                .unwrap();
        let mut event = SessionEvent {
            session_id: vector.session_id,
            agent: aimem_schema::Agent::ClaudeCode,
            role: aimem_schema::Role::User,
            text: vector.source_text,
            tool: None,
            ts: None,
            locator: aimem_schema::Locator {
                byte_offset: Some(0),
                block: 0,
                entry_id: None,
            },
        };
        assert!(filter::sanitize(&mut event, ToolOutput::Errors));
        assert_eq!(event.text, vector.normalized_text);

        let first = turn_key([0; 32], &event).unwrap();
        event.locator.byte_offset = Some(53);
        assert_eq!(turn_key([0; 32], &event).unwrap(), first);
        let second = turn_key(first, &event).unwrap();
        let hex = |key| format!("{:x}", sha2::digest::Output::<Sha256>::from(key));
        assert_eq!([hex(first), hex(second)], vector.keys.as_slice());
    }
}
