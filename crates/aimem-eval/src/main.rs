//! `aimem-eval`: pilot eval CLI (docs/13, 15 M0). Composition root: the
//! only place that touches the clock, env and real processes/network.
//!
//!   aimem-eval validate [--split S]
//!   aimem-eval run --agent claude|codex --condition off|oracle|on [--case ID ...]
//!                  [--split S] [--repeat N] [--model M] [--effort E]
//!                  [--judge-model M] [--timeout-mins N]
//!   memory-on requires --memory-hook FILE --memory-stores DIR --memory-workspace ID
//!   aimem-eval extract --base-url URL --api-key-file FILE --model M
//!                  --price-in X --price-out Y [--price-cached X]
//!                  [--case ID ...] [--split S] [--judge-model M]
//!   aimem-eval judge-records --records-dir DIR [--case ID ...] [--split S]
//!
//! `--split dev|held-out|all` picks cases by split (docs/13 §1). `run` and
//! `extract` default to `dev`, so held-out cases only run when asked for;
//! `validate` defaults to `all`. `--repeat N` runs the batch N times.
//!
//! `run`, `extract`, and `judge-records` use agents, providers, or judges: ask first.
//! Every agent, hidden check and judge runs under bubblewrap (Linux only,
//! D55); without a working `bwrap` these commands refuse to start. Agents
//! get a private copy of the user's login, and a run is refused (the batch
//! stops) if that login would need a refresh before the run could end.
//! Results are appended as JSON lines to `<out>/results.jsonl` and
//! `<out>/extract.jsonl`, where `<out>` is `--out`, else `$AIMEM_EVAL_DIR`,
//! else `$XDG_DATA_HOME/aimem/internal/eval` (outside the repo, Q21).

use aimem_eval::case::{
    Case, DEFAULT_RUN_SPLIT, SplitFilter, SuccessCheck, load_all, rounds, select,
};
use aimem_eval::exec::RealExec;
use aimem_eval::extract::{ExtractOptions, Prices, extract_case, judge_saved_records};
use aimem_eval::judge::JUDGE_TIMEOUT;
use aimem_eval::login::{Logins, MARGIN, OutLock, sweep};
use aimem_eval::run::{AgentKind, Condition, LocalMemory, RunOptions, run_case};
use aimem_eval::sandbox::SandboxExec;
use aimem_providers::OpenAiCompat;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const REPO_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const PROVIDER_TIMEOUT: Duration = Duration::from_secs(180);

struct Args(Vec<String>);

impl Args {
    fn take(&mut self, flag: &str) -> Option<String> {
        let i = self.0.iter().position(|a| a == flag)?;
        if i + 1 >= self.0.len() {
            return None;
        }
        let v = self.0.remove(i + 1);
        self.0.remove(i);
        Some(v)
    }
    fn take_all(&mut self, flag: &str) -> Vec<String> {
        std::iter::from_fn(|| self.take(flag)).collect()
    }
    fn need(&mut self, flag: &str) -> Result<String, String> {
        self.take(flag).ok_or_else(|| format!("missing {flag}"))
    }
    fn done(&self) -> Result<(), String> {
        match self.0.first() {
            Some(a) => Err(format!("unexpected argument {a:?}")),
            None => Ok(()),
        }
    }
}

fn main() -> ExitCode {
    let mut argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() {
        eprintln!("usage: aimem-eval validate | run ... | extract ... | judge-records ...");
        return ExitCode::from(2);
    }
    let cmd = argv.remove(0);
    let mut args = Args(argv);
    let result = match cmd.as_str() {
        "validate" => validate(&mut args),
        "run" => run(&mut args),
        "extract" => extract(&mut args),
        "judge-records" => judge_records(&mut args),
        other => Err(format!("unknown command {other:?}")),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

fn cases(args: &mut Args, default_split: SplitFilter) -> Result<Vec<Case>, String> {
    let root = args
        .take("--cases")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(REPO_ROOT).join("fixtures/eval/cases"));
    // Absolute: case paths are mounted into sandboxes that start elsewhere.
    let root = std::path::absolute(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let filter = match args.take("--split") {
        Some(s) => SplitFilter::parse(&s)?,
        None => default_split,
    };
    let all = load_all(&root).map_err(|e| e.to_string())?;
    let wanted = args.take_all("--case");
    let cases = select(all, filter, &wanted)?;
    if cases.is_empty() {
        return Err("no cases selected".into());
    }
    Ok(cases)
}

/// Absolute, so paths handed to agents and hooks (which run in another
/// cwd) resolve to the same place.
fn out_dir(args: &mut Args) -> Result<PathBuf, String> {
    let dir = if let Some(d) = args.take("--out") {
        PathBuf::from(d)
    } else if let Ok(d) = std::env::var("AIMEM_EVAL_DIR") {
        PathBuf::from(d)
    } else {
        std::env::var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share")
            })
            .join("aimem/internal/eval")
    };
    std::path::absolute(&dir).map_err(|e| format!("{}: {e}", dir.display()))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn env_path(var: &str, home_rel: &str) -> PathBuf {
    std::env::var(var)
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(home_rel))
}

/// The user's login files (read, never mounted, D55).
fn logins() -> Logins {
    Logins {
        claude: Some(
            env_path("CLAUDE_CONFIG_DIR", ".claude").join(
                Path::new(aimem_adapters::claude_code::headless::CREDENTIALS_FILE)
                    .file_name()
                    .unwrap_or_default(),
            ),
        ),
        codex: Some(
            env_path("CODEX_HOME", ".codex").join(aimem_adapters::codex::headless::AUTH_FILE),
        ),
        now: now_secs,
    }
}

fn sandbox() -> Result<SandboxExec<RealExec>, String> {
    SandboxExec::new(RealExec, &std::env::var("PATH").unwrap_or_default())
        .map_err(|e| e.to_string())
}

fn stamp() -> String {
    now_secs().to_string()
}

/// Creates a new directory `<parent>/<stamp>-<name>[-n]` that no other run
/// owns (`create_dir` fails if it exists), and returns its id and path.
fn unique_dir(parent: &Path, name: &str) -> Result<(String, PathBuf), String> {
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let base = format!("{}-{name}", stamp());
    for n in 0..1000 {
        let id = if n == 0 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        let dir = parent.join(&id);
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok((id, dir)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
    }
    Err(format!("no free run dir for {base}"))
}

/// A prompt file and its id for the record: `<rel>@<fnv64 of contents>`.
fn prompt(rel: &str) -> Result<(String, String), String> {
    let p = Path::new(REPO_ROOT).join("prompts").join(rel);
    let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    Ok((text, format!("{rel}@{hash:016x}")))
}

fn append(path: &Path, line: &impl serde::Serialize) -> Result<(), String> {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let json = serde_json::to_string(line).map_err(|e| e.to_string())?;
    writeln!(f, "{json}").map_err(|e| e.to_string())
}

fn validate(args: &mut Args) -> Result<bool, String> {
    let cases = cases(args, SplitFilter::All)?;
    args.done()?;
    for c in &cases {
        println!(
            "ok  {:28} v{} {:6} {:8} facts={} distractors={}",
            c.id,
            c.version,
            format!("{:?}", c.kind),
            c.split.name(),
            c.important_facts.len(),
            c.distractors.len()
        );
    }
    Ok(true)
}

fn run(args: &mut Args) -> Result<bool, String> {
    let agent = match args.need("--agent")?.as_str() {
        "claude" => AgentKind::Claude,
        "codex" => AgentKind::Codex,
        a => return Err(format!("unknown agent {a:?}")),
    };
    let condition = match args.need("--condition")?.as_str() {
        "off" => Condition::Off,
        "on" if agent == AgentKind::Claude => Condition::On,
        "on" => return Err("Memory-on is available only for Claude Code".into()),
        "oracle" => Condition::Oracle,
        c => return Err(format!("unknown condition {c:?}")),
    };
    let (rubric_template, rubric_prompt) = prompt("judge/rubric-v0.md")?;
    let memory = if condition == Condition::On {
        let hook = std::fs::canonicalize(args.need("--memory-hook")?)
            .map_err(|e| format!("Resolve memory hook: {e}"))?;
        let stores = std::fs::canonicalize(args.need("--memory-stores")?)
            .map_err(|e| format!("Resolve memory stores: {e}"))?;
        if !hook.is_file() || !stores.is_dir() {
            return Err("Memory-on needs a hook binary and a case-store directory".into());
        }
        Some(LocalMemory {
            hook,
            stores,
            workspace: args.need("--memory-workspace")?,
        })
    } else {
        None
    };
    let opts = RunOptions {
        memory,
        model: args.take("--model"),
        reasoning_effort: args.take("--effort"),
        judge_model: args
            .take("--judge-model")
            .unwrap_or_else(|| "sonnet".into()),
        agent_timeout: Duration::from_secs(
            60 * args
                .take("--timeout-mins")
                .map(|m| m.parse::<u64>().map_err(|e| e.to_string()))
                .transpose()?
                .unwrap_or(15),
        ),
        rubric_template,
        rubric_prompt,
        agent_env: vec![],
        logins: logins(),
    };
    let repeat = args
        .take("--repeat")
        .map(|n| n.parse::<u32>().map_err(|e| format!("--repeat: {e}")))
        .transpose()?
        .unwrap_or(1);
    if repeat == 0 {
        return Err("--repeat must be at least 1".into());
    }
    let out = out_dir(args)?;
    let cases = cases(args, DEFAULT_RUN_SPLIT)?;
    args.done()?;
    let exec = sandbox()?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let _lock = OutLock::take(&out)?;
    sweep(&out);
    let mut all_ok = true;
    for case in rounds(&cases, repeat) {
        // Stop the batch, rather than record invalid runs, when a login
        // would need a refresh before this run (and its judge) could end.
        opts.logins.check(agent, opts.agent_timeout + MARGIN)?;
        if matches!(case.success_check, SuccessCheck::Rubric { .. }) {
            // The judge starts after the agent and may retry once.
            opts.logins.check(
                AgentKind::Claude,
                opts.agent_timeout + 2 * JUDGE_TIMEOUT + MARGIN,
            )?;
        }
        let cond = match condition {
            Condition::Off => "off",
            Condition::On => "on",
            Condition::Oracle => "oracle",
        };
        let agent_name = match agent {
            AgentKind::Claude => "claude",
            AgentKind::Codex => "codex",
        };
        let (run_id, dir) = unique_dir(
            &out.join("runs"),
            &format!("{}-{agent_name}-{cond}", case.id),
        )?;
        let rec = run_case(&exec, case, agent, condition, &opts, &run_id, &dir);
        append(&out.join("results.jsonl"), &rec)?;
        let facts: Vec<String> = rec
            .facts_applied
            .iter()
            .map(|(f, ok)| format!("{f}{}", if *ok { "+" } else { "-" }))
            .collect();
        println!(
            "{:5} {:26} {agent_name:6} {cond:6} wall={:6.1}s turns={:?} tools={:?} cost={:?} score={:?} facts=[{}]{}",
            if !rec.valid {
                "INVAL"
            } else if rec.success {
                "PASS"
            } else {
                "FAIL"
            },
            case.id,
            rec.wall_secs,
            rec.usage.as_ref().and_then(|u| u.turns),
            rec.usage.as_ref().and_then(|u| u.tool_calls),
            rec.usage.as_ref().and_then(|u| u.cost_usd),
            rec.score,
            facts.join(" "),
            rec.error
                .as_ref()
                .map(|e| format!(" error={e}"))
                .unwrap_or_default()
        );
        all_ok &= rec.valid && rec.error.is_none();
    }
    println!("results: {}", out.join("results.jsonl").display());
    Ok(all_ok)
}

fn extract(args: &mut Args) -> Result<bool, String> {
    let base_url = args.need("--base-url")?;
    let key_file = args.need("--api-key-file")?;
    let model = args.need("--model")?;
    let price = |args: &mut Args, f: &str| -> Result<Option<f64>, String> {
        args.take(f)
            .map(|v| v.parse::<f64>().map_err(|e| format!("{f}: {e}")))
            .transpose()
    };
    let prices = Prices {
        input: price(args, "--price-in")?.ok_or("missing --price-in")?,
        output: price(args, "--price-out")?.ok_or("missing --price-out")?,
        cached_input: price(args, "--price-cached")?,
    };
    let judge_model = args
        .take("--judge-model")
        .unwrap_or_else(|| "sonnet".into());
    let out = out_dir(args)?;
    let cases = cases(args, DEFAULT_RUN_SPLIT)?;
    args.done()?;
    let key = std::fs::read_to_string(&key_file).map_err(|e| format!("{key_file}: {e}"))?;
    let provider =
        OpenAiCompat::new(&base_url, &key, &model, PROVIDER_TIMEOUT).map_err(|e| e.to_string())?;
    let host = base_url
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    let (extract_template, extract_prompt) = prompt("extract/v0.md")?;
    let (recall_template, recall_prompt) = prompt("judge/recall-v0.md")?;
    let logins = logins();
    let exec = sandbox()?;
    let opts = ExtractOptions {
        extract_template: &extract_template,
        recall_template: &recall_template,
        extract_prompt: &extract_prompt,
        recall_prompt: &recall_prompt,
        provider: &host,
        judge_model: &judge_model,
        logins: &logins,
        prices,
    };
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let _lock = OutLock::take(&out)?;
    sweep(&out);
    let mut all_ok = true;
    for case in &cases {
        // The recall judge runs after the provider call and may retry once.
        logins.check(
            AgentKind::Claude,
            PROVIDER_TIMEOUT + 2 * JUDGE_TIMEOUT + MARGIN,
        )?;
        let (_, dir) = unique_dir(&out.join("extract"), &case.id)?;
        let rep = extract_case(&provider, &exec, case, &opts, &dir);
        append(&out.join("extract.jsonl"), &rep)?;
        println!(
            "{:26} model={} in={} out={} cost=${:.5} notes={} recall_high={:?} recall_all={:?} unmatched={:?} judge=${:?}{}",
            case.id,
            rep.model,
            rep.input_tokens,
            rep.output_tokens,
            rep.cost_usd,
            rep.notes,
            rep.recall_high,
            rep.recall_all,
            rep.unmatched_notes,
            rep.judge_cost_usd,
            rep.error
                .as_ref()
                .map(|e| format!(" error={e}"))
                .unwrap_or_default()
        );
        all_ok &= rep.error.is_none();
    }
    Ok(all_ok)
}

fn judge_records(args: &mut Args) -> Result<bool, String> {
    let records_dir = PathBuf::from(args.need("--records-dir")?);
    let judge_model = args
        .take("--judge-model")
        .unwrap_or_else(|| "sonnet".into());
    let out = out_dir(args)?;
    let cases = cases(args, DEFAULT_RUN_SPLIT)?;
    args.done()?;
    let (recall_template, recall_prompt) = prompt("judge/recall-v0.md")?;
    let logins = logins();
    let exec = sandbox()?;
    let opts = ExtractOptions {
        extract_template: "",
        recall_template: &recall_template,
        extract_prompt: "",
        recall_prompt: &recall_prompt,
        provider: "saved-records",
        judge_model: &judge_model,
        logins: &logins,
        prices: Prices {
            input: 0.0,
            output: 0.0,
            cached_input: None,
        },
    };
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let _lock = OutLock::take(&out)?;
    sweep(&out);
    let mut all_ok = true;
    for case in &cases {
        logins.check(AgentKind::Claude, 2 * JUDGE_TIMEOUT + MARGIN)?;
        let source = records_dir.join(format!("{}.json", case.id));
        let records = serde_json::from_reader(
            std::fs::File::open(&source).map_err(|e| format!("{}: {e}", source.display()))?,
        )
        .map_err(|e| format!("{}: {e}", source.display()))?;
        let (_, dir) = unique_dir(&out.join("extract"), &case.id)?;
        let report = judge_saved_records(&exec, case, &opts, &dir, records);
        append(&out.join("recall.jsonl"), &report)?;
        println!(
            "{} recall_high={:?} recall_all={:?} unmatched={:?} error={:?}",
            case.id, report.recall_high, report.recall_all, report.unmatched_notes, report.error
        );
        all_ok &= report.error.is_none();
    }
    Ok(all_ok)
}
