//! Explicit local ingestion of a captured Claude Code session.

use aimem_providers::OpenAiCompat;
use aimem_store::{LocalStore, Selection};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

const USAGE: &str =
    "Usage: aimem ingest-local <data-dir> <workspace-id> <session-id> <extract-v0.md>";
const SEGMENT_LIMIT: u64 = 2 * 1024 * 1024;

fn main() -> std::process::ExitCode {
    match run() {
        Ok(count) => {
            println!("Saved {count} records.");
            std::process::ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<usize, &'static str> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let [command, data, workspace, session, prompt] = args.as_slice() else {
        return Err(USAGE);
    };
    if command != "ingest-local" {
        return Err(USAGE);
    }
    if ["AIMEM_INTERNAL", "AIMEM_OFF"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|v| v == "1"))
    {
        return Ok(0);
    }
    let workspace = workspace
        .to_str()
        .filter(|value| valid_id(value))
        .ok_or(USAGE)?;
    let session = session
        .to_str()
        .filter(|value| valid_id(value))
        .ok_or(USAGE)?;
    let data = Path::new(data);
    if !data.is_absolute() {
        return Err("The data directory must be absolute.");
    }
    let base = data.join("capture").join(session);
    if incognito(&base)? {
        return Ok(0);
    }
    let segments = list_segments(&base.join("spool"))?;
    if segments.is_empty() {
        return Ok(0);
    }
    let template = fs::read_to_string(prompt).map_err(|_| "Cannot read the extraction prompt.")?;
    let key = std::env::var("OPENAI_API_KEY")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or("Set OPENAI_API_KEY for local extraction.")?;
    let model = "gpt-4o-mini";
    let provider = OpenAiCompat::new(
        "https://api.openai.com/v1",
        &key,
        model,
        Duration::from_secs(30),
    )
    .map_err(|_| "Cannot configure the extraction provider.")?;
    let version = format!("v0:{model}:{:x}", Sha256::digest(template.as_bytes()));
    let database = data.join("local.sqlite3");
    create_private_file(&database).map_err(|_| "Cannot prepare the local database.")?;
    let mut store = LocalStore::open(&database).map_err(|_| "Cannot open the local database.")?;
    let selection = Selection {
        workspace_id: workspace,
        session_id: session,
        version: &version,
    };
    let mut markers = Vec::new();
    if let Some(briefing) = read_marker(&base.join("briefing.json")) {
        markers.push(briefing);
    }
    if let Some(serde_json::Value::Array(injections)) =
        read_marker(&base.join("prompt-injections.json"))
    {
        markers.extend(injections.into_iter().take(24));
    }
    let briefing = (!markers.is_empty()).then_some(serde_json::Value::Array(markers));
    let mut count = 0;
    for segment in segments {
        if incognito(&base)? {
            break;
        }
        let mut bytes = Vec::new();
        File::open(segment)
            .and_then(|file| file.take(SEGMENT_LIMIT + 1).read_to_end(&mut bytes))
            .map_err(|_| "Cannot read a spool segment.")?;
        count += store
            .ingest_segment_with_briefing(
                selection,
                &bytes,
                &template,
                &provider,
                briefing.as_ref(),
            )
            .map_err(|error| match error {
                aimem_store::Error::InvalidSegment => "Invalid spool segment.",
                aimem_store::Error::ChangedDuringExtraction => {
                    "Another ingestion changed this segment. Run the command again."
                }
                aimem_store::Error::Busy => "Local database is busy. Run the command again.",

                aimem_store::Error::Database(_) => "Local database operation failed.",
                aimem_store::Error::Extraction(_) => {
                    "Extraction failed. The segment can be retried."
                }
            })?;
    }
    Ok(count)
}

fn read_marker(path: &Path) -> Option<serde_json::Value> {
    if !path.symlink_metadata().ok()?.file_type().is_file() {
        return None;
    }
    let mut marker = Vec::new();
    File::open(path)
        .ok()?
        .take(16_385)
        .read_to_end(&mut marker)
        .ok()?;
    if marker.len() > 16_384 {
        return None;
    }
    serde_json::from_slice(&marker).ok()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn incognito(base: &Path) -> Result<bool, &'static str> {
    match base.join("incognito").symlink_metadata() {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err("Cannot check the session privacy marker."),
    }
}

fn list_segments(dir: &Path) -> Result<Vec<PathBuf>, &'static str> {
    let directory = fs::read_dir(dir).map_err(|_| "Cannot read the session spool.")?;
    let mut paths = Vec::new();
    for entry in directory {
        let entry = entry.map_err(|_| "Cannot read the session spool.")?;
        if entry
            .file_type()
            .map_err(|_| "Cannot inspect a spool entry.")?
            .is_file()
            && entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_suffix(".jsonl"))
                .is_some_and(|index| index.len() == 20 && index.bytes().all(|b| b.is_ascii_digit()))
        {
            paths.push(entry.path());
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

fn create_private_file(path: &Path) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(path) {
        Ok(_) => Ok(()),
        Err(error)
            if error.kind() == io::ErrorKind::AlreadyExists
                && path.symlink_metadata()?.file_type().is_file() =>
        {
            Ok(())
        }
        Err(error) => Err(error),
    }
}
