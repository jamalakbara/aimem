//! hook-bench: measures `aimem-hook` start time from process spawn to exit,
//! including opening SQLite and one FTS5 query on a ~1,000-record cache
//! (docs/15 "Risiko jadwal karena Rust", D35, Q16).
//!
//! The cache is synthetic and deterministic (AGENTS.md #5: no real data).
//! Every measured run is checked to have actually returned the expected rows,
//! so a silently failing (fail-open) probe can never look fast.
//!
//! Usage: hook-bench [--hook PATH] [--runs N] [--warmup N] [--records N]
//!                   [--max-median-ms MS] [--json]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const VOCAB: &[&str] = &[
    "cache",
    "sqlite",
    "hook",
    "spool",
    "daemon",
    "briefing",
    "record",
    "decision",
    "workspace",
    "session",
    "prompt",
    "transcript",
    "extract",
    "retrieval",
    "ranking",
    "schema",
    "contract",
    "adapter",
    "provider",
    "budget",
    "latency",
    "timeout",
    "offline",
    "network",
    "token",
    "secret",
    "incognito",
    "export",
    "delete",
    "review",
    "trust",
    "verified",
    "proposed",
    "active",
    "stale",
    "supersede",
    "merge",
    "dedupe",
    "embedding",
    "vector",
    "keyword",
    "migration",
    "deploy",
    "release",
    "branch",
    "commit",
    "test",
    "fixture",
    "parser",
    "replay",
    "metric",
    "recall",
    "noise",
    "judge",
    "cost",
    "agent",
    "codex",
    "claude",
    "memory",
    "project",
];

/// A realistic small hook payload (synthetic).
const PAYLOAD: &[u8] = br#"{"session_id":"00000000-0000-0000-0000-000000000000","hook_event_name":"UserPromptSubmit","cwd":"/tmp/example","prompt":"how is the local cache ranked?"}"#;

const QUERY: &str = "cache";

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn words(&mut self, n: usize) -> String {
        (0..n)
            .map(|_| VOCAB[(self.next() as usize) % VOCAB.len()])
            .collect::<Vec<_>>()
            .join(" ")
    }
}

struct Args {
    hook: PathBuf,
    runs: usize,
    warmup: usize,
    records: usize,
    max_median_ms: Option<f64>,
    json: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        hook: PathBuf::from("target/release/aimem-hook"),
        runs: 50,
        warmup: 5,
        records: 1000,
        max_median_ms: None,
        json: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--hook" => a.hook = PathBuf::from(val()?),
            "--runs" => a.runs = val()?.parse().map_err(|e| format!("--runs: {e}"))?,
            "--warmup" => a.warmup = val()?.parse().map_err(|e| format!("--warmup: {e}"))?,
            "--records" => a.records = val()?.parse().map_err(|e| format!("--records: {e}"))?,
            "--max-median-ms" => {
                a.max_median_ms = Some(
                    val()?
                        .parse()
                        .map_err(|e| format!("--max-median-ms: {e}"))?,
                )
            }
            "--json" => a.json = true,
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if a.runs < 30 {
        return Err("--runs must be at least 30 (docs/15)".into());
    }
    Ok(a)
}

fn build_cache(path: &Path, records: usize) -> rusqlite::Result<usize> {
    let mut conn = rusqlite::Connection::open(path)?;
    conn.execute_batch("CREATE VIRTUAL TABLE records_fts USING fts5(title, body);")?;
    let mut rng = Lcg(0x00A1_3E3D);
    let tx = conn.transaction()?;
    {
        let mut ins = tx.prepare("INSERT INTO records_fts (title, body) VALUES (?1, ?2)")?;
        for _ in 0..records {
            ins.execute((rng.words(4), rng.words(40)))?;
        }
    }
    tx.commit()?;
    let total: i64 = conn.query_row(
        "SELECT count(*) FROM records_fts WHERE records_fts MATCH ?1",
        [QUERY],
        |r| r.get(0),
    )?;
    Ok((total as usize).min(5))
}

fn run_once(hook: &Path, db: &Path) -> Result<(Duration, String), String> {
    let start = Instant::now();
    let mut child = Command::new(hook)
        .args(["__probe-fts", &db.to_string_lossy(), QUERY])
        .env_remove("AIMEM_INTERNAL")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn {}: {e}", hook.display()))?;
    let _ = child.stdin.take().expect("piped stdin").write_all(PAYLOAD);
    let out = child.wait_with_output().map_err(|e| format!("wait: {e}"))?;
    let elapsed = start.elapsed();
    if out.status.code() != Some(0) {
        return Err(format!("hook exited with {:?}", out.status));
    }
    Ok((elapsed, String::from_utf8_lossy(&out.stdout).into_owned()))
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn main() -> ExitCode {
    match real_main() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("hook-bench: {e}");
            ExitCode::from(2)
        }
    }
}

fn real_main() -> Result<ExitCode, String> {
    let args = parse_args()?;
    let hook = args
        .hook
        .canonicalize()
        .map_err(|e| format!("{}: {e}", args.hook.display()))?;
    let size = std::fs::metadata(&hook).map_err(|e| e.to_string())?.len();

    let dir = std::env::temp_dir().join(format!("hook-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let db = dir.join("cache.db");
    let _ = std::fs::remove_file(&db);
    let expected = build_cache(&db, args.records).map_err(|e| format!("build cache: {e}"))?;
    if expected == 0 {
        return Err(format!(
            "query {QUERY:?} matches nothing; the probe would not exercise FTS5"
        ));
    }
    let want = format!("matches={expected}\n");

    let mut samples = Vec::with_capacity(args.runs);
    for i in 0..(args.warmup + args.runs) {
        let (d, stdout) = run_once(&hook, &db)?;
        if stdout != want {
            return Err(format!(
                "run {i}: probe returned {stdout:?}, expected {want:?}"
            ));
        }
        if i >= args.warmup {
            samples.push(d);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);

    samples.sort();
    let n = samples.len();
    let median = if n % 2 == 0 {
        (ms(samples[n / 2 - 1]) + ms(samples[n / 2])) / 2.0
    } else {
        ms(samples[n / 2])
    };
    let p95 = ms(samples[((n * 95).div_ceil(100)).max(1) - 1]);
    let (min, max) = (ms(samples[0]), ms(samples[n - 1]));

    if args.json {
        println!(
            "{{\"runs\":{n},\"warmup\":{},\"records\":{},\"rows\":{expected},\"median_ms\":{median:.3},\"p95_ms\":{p95:.3},\"min_ms\":{min:.3},\"max_ms\":{max:.3},\"binary_bytes\":{size},\"os\":\"{}\",\"arch\":\"{}\"}}",
            args.warmup,
            args.records,
            std::env::consts::OS,
            std::env::consts::ARCH
        );
    } else {
        println!("aimem-hook start (spawn → exit, SQLite open + 1 FTS5 query)");
        println!(
            "  binary   {} ({:.2} MiB)",
            hook.display(),
            size as f64 / 1048576.0
        );
        println!(
            "  cache    {} records, query {QUERY:?}, {expected} rows",
            args.records
        );
        println!("  runs     {n} measured + {} warmup", args.warmup);
        println!("  median   {median:.2} ms");
        println!("  p95      {p95:.2} ms");
        println!("  min/max  {min:.2} / {max:.2} ms");
    }

    if let Some(limit) = args.max_median_ms
        && median >= limit
    {
        eprintln!("hook-bench: median {median:.2} ms is not below {limit} ms");
        return Ok(ExitCode::from(1));
    }
    Ok(ExitCode::SUCCESS)
}
