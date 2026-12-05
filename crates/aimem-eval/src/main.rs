//! `aimem-eval`: pilot eval CLI (docs/13, 15 M0). Composition root: the
//! only place that touches the clock, env and real processes/network.
//!
//!   aimem-eval validate
//!   aimem-eval run --agent claude|codex --condition off|oracle [--case ID ...]
//!                  [--model M] [--effort E] [--judge-model M] [--timeout-mins N]
//!   aimem-eval extract --base-url URL --api-key-file FILE --model M
//!                  --price-in X --price-out Y [--price-cached X]
//!                  [--case ID ...] [--judge-model M]
//!
//! `run` starts agents and `extract` calls a paid API: ask first (AGENTS.md).
//! Results are appended as JSON lines to `<out>/results.jsonl` and
//! `<out>/extract.jsonl`, where `<out>` is `--out`, else `$AIMEM_EVAL_DIR`,
//! else `$XDG_DATA_HOME/aimem/internal/eval` (outside the repo, Q21).

use aimem_eval::case::{Case, load_all};
use aimem_eval::exec::RealExec;
use aimem_eval::extract::{ExtractOptions, Prices, extract_case};
use aimem_eval::run::{AgentKind, Condition, RunOptions, isolated_codex_home, run_case};
use aimem_providers::OpenAiCompat;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const REPO_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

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
        eprintln!("usage: aimem-eval validate | run ... | extract ... (see source header)");
        return ExitCode::from(2);
    }
    let cmd = argv.remove(0);
    let mut args = Args(argv);
    let result = match cmd.as_str() {
        "validate" => validate(&mut args),
        "run" => run(&mut args),
        "extract" => extract(&mut args),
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

fn cases(args: &mut Args) -> Result<Vec<Case>, String> {
    let root = args
        .take("--cases")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(REPO_ROOT).join("fixtures/eval/cases"));
    let all = load_all(&root).map_err(|e| e.to_string())?;
    let wanted = args.take_all("--case");
    if wanted.is_empty() {
        return Ok(all);
    }
    for w in &wanted {
        if !all.iter().any(|c| &c.id == w) {
            return Err(format!("no case {w:?}"));
        }
    }
    Ok(all.into_iter().filter(|c| wanted.contains(&c.id)).collect())
}

fn out_dir(args: &mut Args) -> PathBuf {
    if let Some(d) = args.take("--out") {
        return PathBuf::from(d);
    }
    if let Ok(d) = std::env::var("AIMEM_EVAL_DIR") {
        return PathBuf::from(d);
    }
    let data = std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share")
        });
    data.join("aimem/internal/eval")
}

fn stamp() -> String {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}", t.as_secs())
}

fn prompt(rel: &str) -> Result<String, String> {
    let p = Path::new(REPO_ROOT).join("prompts").join(rel);
    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))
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
    let cases = cases(args)?;
    args.done()?;
    for c in &cases {
        println!(
            "ok  {:28} v{} {:?}  facts={} distractors={}",
            c.id,
            c.version,
            c.kind,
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
        "oracle" => Condition::Oracle,
        c => return Err(format!("unknown condition {c:?}")),
    };
    let mut opts = RunOptions {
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
        rubric_template: prompt("judge/rubric-v0.md")?,
        agent_env: vec![],
    };
    let out = out_dir(args);
    if agent == AgentKind::Codex {
        let real = std::env::var("CODEX_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".codex")
            });
        opts.agent_env =
            isolated_codex_home(&out.join("codex-home"), &real).map_err(|e| e.to_string())?;
    }
    let cases = cases(args)?;
    args.done()?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut all_ok = true;
    for case in &cases {
        let cond = match condition {
            Condition::Off => "off",
            Condition::Oracle => "oracle",
        };
        let agent_name = match agent {
            AgentKind::Claude => "claude",
            AgentKind::Codex => "codex",
        };
        let run_id = format!("{}-{}-{agent_name}-{cond}", stamp(), case.id);
        let dir = out.join("runs").join(&run_id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let rec = run_case(&RealExec, case, agent, condition, &opts, &run_id, &dir);
        append(&out.join("results.jsonl"), &rec)?;
        let facts: Vec<String> = rec
            .facts_applied
            .iter()
            .map(|(f, ok)| format!("{f}{}", if *ok { "+" } else { "-" }))
            .collect();
        println!(
            "{:5} {:26} {agent_name:6} {cond:6} wall={:6.1}s turns={:?} tools={:?} cost={:?} score={:?} facts=[{}]{}",
            if rec.success { "PASS" } else { "FAIL" },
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
        all_ok &= rec.error.is_none();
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
    let out = out_dir(args);
    let cases = cases(args)?;
    args.done()?;
    let key = std::fs::read_to_string(&key_file).map_err(|e| format!("{key_file}: {e}"))?;
    let provider = OpenAiCompat::new(&base_url, &key, &model, Duration::from_secs(180));
    let extract_template = prompt("extract/v0.md")?;
    let recall_template = prompt("judge/recall-v0.md")?;
    let opts = ExtractOptions {
        extract_template: &extract_template,
        recall_template: &recall_template,
        judge_model: &judge_model,
        prices,
    };
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut all_ok = true;
    for case in &cases {
        let dir = out.join("extract").join(format!("{}-{}", stamp(), case.id));
        let rep = extract_case(&provider, &RealExec, case, &opts, &dir);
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
