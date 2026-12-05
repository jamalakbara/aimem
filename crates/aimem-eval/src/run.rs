//! One end-to-end run (docs/13 §2): copy the case repo, run the agent on
//! the follow-up task (memory off, or with the oracle memory block), then
//! apply the success check.

use crate::case::{Case, SuccessCheck};
use crate::checks::{facts_applied, parse_unittest, rubric_score};
use crate::exec::{Exec, ProcSpec};
use crate::judge::{fill, judge};
use crate::render::oracle_hook_output;
use aimem_adapters::headless::{HeadlessSpec, RunUsage};
use aimem_adapters::{claude_code, codex};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    Claude,
    Codex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Condition {
    /// No memory (baseline).
    Off,
    /// All labelled facts injected at SessionStart: the upper bound.
    Oracle,
}

pub struct RunOptions {
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub judge_model: String,
    pub agent_timeout: Duration,
    /// Contents of prompts/judge/rubric-v0.md, and its id for the record.
    pub rubric_template: String,
    pub rubric_prompt: String,
    /// Extra environment for the agent process.
    pub agent_env: Vec<(String, String)>,
    /// The user's Codex login file, copied into each run's isolated home.
    pub codex_auth: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct UsageSummary {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    pub turns: Option<u32>,
    pub tool_calls: Option<u32>,
    pub cost_usd: Option<f64>,
}

impl From<&RunUsage> for UsageSummary {
    fn from(u: &RunUsage) -> Self {
        Self {
            input_tokens: u.input_tokens,
            cached_input_tokens: u.cached_input_tokens,
            cache_write_tokens: u.cache_write_tokens,
            output_tokens: u.output_tokens,
            turns: u.turns,
            tool_calls: u.tool_calls,
            cost_usd: u.cost_usd,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RunRecord {
    pub run_id: String,
    pub case_id: String,
    pub case_version: u32,
    pub agent: AgentKind,
    pub condition: Condition,
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub judge_model: Option<String>,
    pub rubric_prompt: Option<String>,
    /// The agent ran to completion: started, did not time out, exited 0
    /// and reported no error. An invalid run never counts as a success;
    /// its facts and score are kept as diagnostics only.
    pub valid: bool,
    pub success: bool,
    /// Rubric score in [0, 1] (rubric cases only).
    pub score: Option<f64>,
    pub facts_applied: BTreeMap<String, bool>,
    pub timed_out: bool,
    pub exit_code: Option<i32>,
    pub wall_secs: f64,
    pub usage: Option<UsageSummary>,
    pub judge_cost_usd: Option<f64>,
    pub error: Option<String>,
}

/// Runs one case. Everything the run writes stays under `run_dir`, which
/// should sit under the aimem internal data dir (Q21).
pub fn run_case(
    exec: &dyn Exec,
    case: &Case,
    agent: AgentKind,
    condition: Condition,
    opts: &RunOptions,
    run_id: &str,
    run_dir: &Path,
) -> RunRecord {
    let mut rec = RunRecord {
        run_id: run_id.to_owned(),
        case_id: case.id.clone(),
        case_version: case.version,
        agent,
        condition,
        model: opts.model.clone(),
        reasoning_effort: opts.reasoning_effort.clone(),
        judge_model: None,
        rubric_prompt: None,
        valid: false,
        success: false,
        score: None,
        facts_applied: BTreeMap::new(),
        timed_out: false,
        exit_code: None,
        wall_secs: 0.0,
        usage: None,
        judge_cost_usd: None,
        error: None,
    };
    if let Err(e) = run_inner(exec, case, opts, run_dir, &mut rec) {
        rec.error = Some(match rec.error.take() {
            Some(first) => format!("{first}; {e}"),
            None => e,
        });
    }
    rec.success &= rec.valid;
    rec
}

/// Removes the copied login when the run ends, however it ends.
struct RemoveOnDrop(Option<PathBuf>);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// A fresh Codex home for this run (layout from the adapter): created
/// private, with a private copy of the login, so runs never share state
/// and nothing the agent does can write back to the user's Codex home.
fn codex_home(
    run_dir: &Path,
    auth: &Path,
) -> Result<(Vec<(String, String)>, RemoveOnDrop), String> {
    let iso = codex::headless::isolation(&run_dir.join("home"));
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(&iso.codex_home)
        .map_err(|e| format!("codex home: {e}"))?;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let guard = RemoveOnDrop(Some(iso.auth_file.clone()));
    let mut dst = o
        .open(&iso.auth_file)
        .map_err(|e| format!("codex login copy: {e}"))?;
    let mut src = std::fs::File::open(auth).map_err(|e| format!("codex login: {e}"))?;
    io::copy(&mut src, &mut dst).map_err(|e| format!("codex login copy: {e}"))?;
    Ok((iso.env, guard))
}

fn run_inner(
    exec: &dyn Exec,
    case: &Case,
    opts: &RunOptions,
    run_dir: &Path,
    rec: &mut RunRecord,
) -> Result<(), String> {
    if !run_dir.is_absolute() {
        // The oracle hook runs `cat <path>` from the agent's cwd.
        return Err("run dir must be absolute".into());
    }
    let work = run_dir.join("work");
    copy_dir(&case.dir.join("repo"), &work).map_err(|e| format!("copy repo: {e}"))?;

    let hook = match rec.condition {
        Condition::Off => None,
        Condition::Oracle => {
            let path = run_dir.join("oracle-hook-output.json");
            std::fs::write(&path, oracle_hook_output(case)).map_err(|e| e.to_string())?;
            Some(format!("cat {}", shell_quote(&path.to_string_lossy())))
        }
    };
    let spec = HeadlessSpec {
        prompt: case.followup_task.clone(),
        model: opts.model.clone(),
        session_start_hook: hook,
        hook_timeout_secs: 2,
        reasoning_effort: opts.reasoning_effort.clone(),
    };
    let cmd = match rec.agent {
        AgentKind::Claude => claude_code::headless::command(&spec),
        AgentKind::Codex => codex::headless::command(&spec),
    };
    let mut env = opts.agent_env.clone();
    let _login = match (rec.agent, &opts.codex_auth) {
        (AgentKind::Codex, Some(auth)) => {
            let (iso_env, guard) = codex_home(run_dir, auth)?;
            env.extend(iso_env);
            guard
        }
        (AgentKind::Codex, None) => return Err("codex run needs codex_auth".into()),
        (AgentKind::Claude, _) => RemoveOnDrop(None),
    };
    let out = exec
        .run(&ProcSpec {
            program: cmd.program,
            args: cmd.args,
            cwd: work.clone(),
            env,
            timeout: opts.agent_timeout,
        })
        .map_err(|e| format!("agent did not start: {e}"))?;
    drop(_login);
    let _ = std::fs::write(run_dir.join("agent.stdout"), &out.stdout);
    let _ = std::fs::write(run_dir.join("agent.stderr"), &out.stderr);
    rec.timed_out = out.timed_out;
    rec.exit_code = out.code;
    rec.wall_secs = out.elapsed.as_secs_f64();
    let usage = match rec.agent {
        AgentKind::Claude => claude_code::headless::parse_output(&out.stdout),
        AgentKind::Codex => codex::headless::parse_output(&out.stdout),
    };
    if let Some(u) = &usage {
        rec.usage = Some(u.into());
        if u.model.is_some() {
            rec.model = u.model.clone();
        }
    }
    let invalid = if out.timed_out {
        Some("agent timed out".to_owned())
    } else if out.code != Some(0) {
        Some(format!("agent exited with {:?}", out.code))
    } else if usage.is_none() {
        Some("agent output unreadable".to_owned())
    } else if usage.as_ref().is_some_and(|u| u.is_error) {
        Some("agent reported an error".to_owned())
    } else {
        None
    };
    rec.valid = invalid.is_none();
    rec.error = invalid;

    match &case.success_check {
        SuccessCheck::Tests { command, fact_map } => {
            copy_dir(&case.dir.join("checks"), &work.join("checks"))
                .map_err(|e| format!("copy checks: {e}"))?;
            let check = exec
                .run(&ProcSpec {
                    program: command[0].clone(),
                    args: command[1..].to_vec(),
                    cwd: work.clone(),
                    env: vec![],
                    timeout: Duration::from_secs(120),
                })
                .map_err(|e| format!("check did not start: {e}"))?;
            let _ = std::fs::write(
                run_dir.join("check.out"),
                format!("{}{}", check.stdout, check.stderr),
            );
            let tests = parse_unittest(&format!("{}\n{}", check.stdout, check.stderr));
            rec.facts_applied = facts_applied(&tests, fact_map);
            // Every mapped fact must be shown applied: a skipped or
            // undiscovered test does not pass by exiting 0.
            rec.success = check.code == Some(0)
                && !check.timed_out
                && rec.facts_applied.values().all(|ok| *ok);
        }
        SuccessCheck::Rubric {
            output_file,
            pass_score,
            criteria,
        } => {
            rec.facts_applied = criteria.iter().map(|c| (c.fact.clone(), false)).collect();
            let doc = read_confined(&work, output_file)?;
            let criteria_text: String = criteria
                .iter()
                .map(|c| format!("- {} (weight {}): {}\n", c.id, c.weight, c.text))
                .collect();
            let prompt = fill(
                &opts.rubric_template,
                &[
                    ("TASK", &case.followup_task),
                    ("CRITERIA", &criteria_text),
                    ("OUTPUT", &doc),
                ],
            )?;
            let judge_dir = run_dir.join("judge");
            std::fs::create_dir_all(&judge_dir).map_err(|e| e.to_string())?;
            rec.judge_model = Some(opts.judge_model.clone());
            rec.rubric_prompt = Some(opts.rubric_prompt.clone());
            let validate = |v: &serde_json::Value| rubric_score(criteria, v).map(|_| ());
            let j =
                judge(exec, &prompt, &opts.judge_model, &judge_dir, &validate).map_err(|e| {
                    rec.judge_cost_usd = e.cost_usd;
                    e.message
                })?;
            let _ = std::fs::write(run_dir.join("judge.json"), j.value.to_string());
            rec.judge_cost_usd = j.usage.cost_usd;
            let (score, met) = rubric_score(criteria, &j.value)?;
            rec.facts_applied = criteria
                .iter()
                .map(|c| (c.fact.clone(), met.contains(&c.id)))
                .collect();
            rec.score = Some(score);
            rec.success = score >= *pass_score;
        }
    }
    Ok(())
}

/// Reads `rel` inside `root`, refusing symlinks and anything that
/// resolves outside `root` (the agent could point the output elsewhere).
fn read_confined(root: &Path, rel: &str) -> Result<String, String> {
    let path = root.join(rel);
    let meta = std::fs::symlink_metadata(&path).map_err(|_| format!("agent wrote no {rel}"))?;
    if !meta.file_type().is_file() {
        return Err(format!("{rel} is not a regular file"));
    }
    let real = path.canonicalize().map_err(|e| format!("{rel}: {e}"))?;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    if !real.starts_with(&root) {
        return Err(format!("{rel} resolves outside the work dir"));
    }
    std::fs::read_to_string(&real).map_err(|e| format!("{rel}: {e}"))
}

/// Single-quotes `s` for `sh`.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Recursive copy; `dst` must not exist yet. Skips `__pycache__`.
pub fn copy_dir(src: &Path, dst: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == "__pycache__" {
            continue;
        }
        let to = dst.join(&name);
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case::load;
    use crate::exec::ProcOutput;
    use std::cell::RefCell;
    use std::path::PathBuf;

    /// Fake exec: the "agent" applies a scripted edit; checks run for real
    /// through `sh`-free std::process (python3), judge returns a canned reply.
    struct Fake {
        agent_stdout: String,
        edit: Option<(&'static str, &'static str)>,
        judge_reply: String,
        calls: RefCell<Vec<ProcSpec>>,
        agent_timed_out: bool,
        /// What the agent saw in its Codex home: (names, dir mode, file mode).
        codex_seen: RefCell<Option<(Vec<String>, u32, u32)>>,
    }

    fn fake(agent_stdout: &str, edit: Option<(&'static str, &'static str)>, judge: String) -> Fake {
        Fake {
            agent_stdout: agent_stdout.into(),
            edit,
            judge_reply: judge,
            calls: RefCell::new(vec![]),
            agent_timed_out: false,
            codex_seen: RefCell::new(None),
        }
    }

    impl Exec for Fake {
        fn run(&self, spec: &ProcSpec) -> io::Result<ProcOutput> {
            self.calls.borrow_mut().push(spec.clone());
            let is_judge = spec.env.contains(&("AIMEM_INTERNAL".into(), "1".into()));
            let is_agent = (spec.program == "claude" || spec.program == "codex") && !is_judge;
            if is_agent {
                #[cfg(unix)]
                if let Some((_, home)) = spec.env.iter().find(|(k, _)| k == "CODEX_HOME") {
                    use std::os::unix::fs::PermissionsExt;
                    let home = Path::new(home);
                    let names = std::fs::read_dir(home)?
                        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                        .collect();
                    let mode =
                        |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
                    *self.codex_seen.borrow_mut() =
                        Some((names, mode(home), mode(&home.join("auth.json"))));
                }
                if let Some((file, text)) = self.edit {
                    std::fs::write(spec.cwd.join(file), text)?;
                }
                if self.agent_timed_out {
                    return Ok(ProcOutput {
                        code: None,
                        timed_out: true,
                        stdout: self.agent_stdout.clone(),
                        ..Default::default()
                    });
                }
                return Ok(ProcOutput {
                    code: Some(0),
                    stdout: self.agent_stdout.clone(),
                    ..Default::default()
                });
            }
            if spec.program == "claude" {
                return Ok(ProcOutput {
                    code: Some(0),
                    stdout: self.judge_reply.clone(),
                    ..Default::default()
                });
            }
            crate::exec::RealExec.run(spec)
        }
    }

    fn case(id: &str) -> Case {
        load(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/eval/cases")
                .join(id),
        )
        .unwrap()
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aimem-eval-run-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn opts() -> RunOptions {
        RunOptions {
            model: Some("m".into()),
            reasoning_effort: None,
            judge_model: "j".into(),
            agent_timeout: Duration::from_secs(5),
            rubric_template: "{{TASK}}|{{CRITERIA}}|{{OUTPUT}}".into(),
            rubric_prompt: "judge/rubric-v0.md@test".into(),
            agent_env: vec![],
            codex_auth: None,
        }
    }

    const CLAUDE_OUT: &str = r#"{"type":"result","is_error":false,"num_turns":4,"result":"done",
        "total_cost_usd":0.05,"usage":{"input_tokens":10,"output_tokens":5},"modelUsage":{"claude-x":{}}}"#;

    const GLOSSARY_FIX: &str = concat!(
        include_str!("../../../fixtures/eval/cases/metric-glossary/repo/perf/api.py"),
        "\n\ndef get_glossary(slug):\n",
        "    from perf.glossary import GLOSSARY\n",
        "    defs = GLOSSARY[platform_id(slug)]\n",
        "    return {\"definitions\": {k: v for k, v in defs.items() if v}}\n"
    );

    #[test]
    fn unchanged_repo_fails_every_fact_and_oracle_hook_is_wired() {
        let c = case("metric-glossary");
        let fake = fake(CLAUDE_OUT, None, String::new());
        let dir = tmp("glossary");
        let rec = run_case(
            &fake,
            &c,
            AgentKind::Claude,
            Condition::Oracle,
            &opts(),
            "r1",
            &dir,
        );
        assert_eq!(rec.error, None);
        assert!(!rec.success);
        assert_eq!(rec.facts_applied.len(), 5);
        assert!(rec.facts_applied.values().all(|ok| !ok));
        assert_eq!(rec.model.as_deref(), Some("claude-x"));
        assert_eq!(rec.usage.as_ref().unwrap().turns, Some(4));
        let calls = fake.calls.borrow();
        let settings = &calls[0].args[calls[0]
            .args
            .iter()
            .position(|a| a == "--settings")
            .unwrap()
            + 1];
        assert!(settings.contains("oracle-hook-output.json"), "{settings}");
        assert!(dir.join("oracle-hook-output.json").is_file());
        assert!(!dir.join("work/checks").exists() || calls.len() == 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn correct_fix_passes_hidden_checks() {
        let c = case("metric-glossary");
        let fake = fake(
            CLAUDE_OUT,
            Some(("perf/api.py", GLOSSARY_FIX)),
            String::new(),
        );
        let dir = tmp("glossary-fixed");
        let rec = run_case(
            &fake,
            &c,
            AgentKind::Claude,
            Condition::Off,
            &opts(),
            "r2",
            &dir,
        );
        assert_eq!(rec.error, None);
        assert!(
            rec.success,
            "{:?}",
            std::fs::read_to_string(dir.join("check.out"))
        );
        assert!(rec.facts_applied.values().all(|ok| *ok));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rubric_case_is_judged() {
        let c = case("portfolio-selected-works");
        let reply = serde_json::json!({"type": "result", "is_error": false, "total_cost_usd": 0.01,
            "result": "{\"criteria\": [{\"id\": \"R1\", \"met\": true}, {\"id\": \"R2\", \"met\": true}, {\"id\": \"R3\", \"met\": true}, {\"id\": \"R4\", \"met\": false}, {\"id\": \"R5\", \"met\": false}, {\"id\": \"R6\", \"met\": false}]}",
            "usage": {}});
        let fake = fake(
            CLAUDE_OUT,
            Some(("BRIEF.md", "# Brief\n")),
            reply.to_string(),
        );
        let dir = tmp("rubric");
        let rec = run_case(
            &fake,
            &c,
            AgentKind::Claude,
            Condition::Off,
            &opts(),
            "r3",
            &dir,
        );
        assert_eq!(rec.error, None);
        assert!((rec.score.unwrap() - 9.0 / 14.0).abs() < 1e-9);
        assert!(rec.success);
        assert!(rec.facts_applied["F1"]);
        assert!(!rec.facts_applied["F4"]);
        assert_eq!(rec.judge_cost_usd, Some(0.01));
        let judge_call = &fake.calls.borrow()[1];
        assert!(
            judge_call
                .env
                .contains(&("AIMEM_INTERNAL".into(), "1".into()))
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_rubric_output_is_failure() {
        let c = case("portfolio-selected-works");
        let fake = fake(CLAUDE_OUT, None, String::new());
        let dir = tmp("rubric-missing");
        let rec = run_case(
            &fake,
            &c,
            AgentKind::Claude,
            Condition::Off,
            &opts(),
            "r4",
            &dir,
        );
        assert!(!rec.success);
        assert!(rec.error.unwrap().contains("BRIEF.md"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn timed_out_agent_is_invalid_even_if_checks_pass() {
        let c = case("metric-glossary");
        let mut f = fake(
            CLAUDE_OUT,
            Some(("perf/api.py", GLOSSARY_FIX)),
            String::new(),
        );
        f.agent_timed_out = true;
        let dir = tmp("timeout");
        let rec = run_case(
            &f,
            &c,
            AgentKind::Claude,
            Condition::Off,
            &opts(),
            "r5",
            &dir,
        );
        assert!(!rec.valid);
        assert!(!rec.success);
        assert!(
            rec.facts_applied.values().all(|ok| *ok),
            "kept as diagnostics"
        );
        assert!(rec.error.unwrap().contains("timed out"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rubric_output_symlink_is_refused() {
        let c = case("portfolio-selected-works");
        let dir = tmp("rubric-link");
        let outside = dir.join("outside.md");
        std::fs::write(&outside, "secret").unwrap();
        struct LinkAgent(PathBuf);
        impl Exec for LinkAgent {
            fn run(&self, spec: &ProcSpec) -> io::Result<ProcOutput> {
                std::os::unix::fs::symlink(&self.0, spec.cwd.join("BRIEF.md"))?;
                Ok(ProcOutput {
                    code: Some(0),
                    stdout: CLAUDE_OUT.into(),
                    ..Default::default()
                })
            }
        }
        let rec = run_case(
            &LinkAgent(outside),
            &c,
            AgentKind::Claude,
            Condition::Off,
            &opts(),
            "r6",
            &dir,
        );
        assert!(!rec.success);
        assert!(rec.error.unwrap().contains("not a regular file"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn codex_gets_fresh_private_home_and_login_is_removed() {
        let c = case("metric-glossary");
        let real = tmp("codex-real");
        std::fs::write(real.join("auth.json"), "{}").unwrap();
        std::fs::write(real.join("history.jsonl"), "secret").unwrap();
        let codex_out = r#"{"type":"turn.completed","usage":{"input_tokens":1,"output_tokens":1}}"#;
        let f = fake(codex_out, None, String::new());
        let mut o = opts();
        o.codex_auth = Some(real.join("auth.json"));
        let dir = tmp("codex-run");
        let rec = run_case(&f, &c, AgentKind::Codex, Condition::Off, &o, "r7", &dir);
        assert!(rec.valid, "{:?}", rec.error);
        let (names, dir_mode, file_mode) = f.codex_seen.borrow().clone().unwrap();
        assert_eq!(names, ["auth.json"]);
        assert_eq!(dir_mode, 0o700);
        assert_eq!(file_mode, 0o600);
        assert!(
            !dir.join("home/.codex/auth.json").exists(),
            "login copy removed"
        );
        assert_eq!(
            std::fs::read_to_string(real.join("auth.json")).unwrap(),
            "{}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&real).unwrap();
    }

    #[test]
    fn relative_run_dir_is_refused() {
        let c = case("metric-glossary");
        let f = fake(CLAUDE_OUT, None, String::new());
        let rec = run_case(
            &f,
            &c,
            AgentKind::Claude,
            Condition::Oracle,
            &opts(),
            "r8",
            Path::new("rel"),
        );
        assert!(rec.error.unwrap().contains("absolute"));
        assert!(f.calls.borrow().is_empty());
    }

    #[test]
    fn quotes_for_sh() {
        assert_eq!(shell_quote("/a b/it's"), r"'/a b/it'\''s'");
    }
}
