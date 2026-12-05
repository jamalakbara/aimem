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
use std::path::Path;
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
    /// Contents of prompts/judge/rubric-v0.md.
    pub rubric_template: String,
    /// Extra environment for the agent process (e.g. an isolated HOME).
    pub agent_env: Vec<(String, String)>,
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
        rec.error = Some(e);
    }
    rec
}

fn run_inner(
    exec: &dyn Exec,
    case: &Case,
    opts: &RunOptions,
    run_dir: &Path,
    rec: &mut RunRecord,
) -> Result<(), String> {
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
    let out = exec
        .run(&ProcSpec {
            program: cmd.program,
            args: cmd.args,
            cwd: work.clone(),
            env: opts.agent_env.clone(),
            timeout: opts.agent_timeout,
        })
        .map_err(|e| format!("agent did not start: {e}"))?;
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
            rec.success = check.code == Some(0) && !tests.is_empty();
        }
        SuccessCheck::Rubric {
            output_file,
            pass_score,
            criteria,
        } => {
            let Ok(doc) = std::fs::read_to_string(work.join(output_file)) else {
                rec.facts_applied = criteria.iter().map(|c| (c.fact.clone(), false)).collect();
                return Err(format!("agent wrote no {output_file}"));
            };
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
            let j = judge(exec, &prompt, &opts.judge_model, &judge_dir)?;
            let _ = std::fs::write(run_dir.join("judge.json"), j.value.to_string());
            rec.judge_cost_usd = j.usage.cost_usd;
            let (score, met) = rubric_score(criteria, &j.value);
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

/// An isolated home for Codex eval runs: `<root>/.codex` holding only a
/// symlink to the real `auth.json`. With `HOME` and `CODEX_HOME` pointing
/// here, Codex loads no user plugins, skills, MCP servers or session
/// history, and an agent that looks under `~/.codex` finds nothing (the
/// pilot saw a memory-off agent search the real session history).
/// Returns the env to pass to the agent.
pub fn isolated_codex_home(
    root: &Path,
    real_codex_home: &Path,
) -> io::Result<Vec<(String, String)>> {
    let codex = root.join(".codex");
    std::fs::create_dir_all(&codex)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o700))?;
        let link = codex.join("auth.json");
        if std::fs::symlink_metadata(&link).is_err() {
            std::os::unix::fs::symlink(real_codex_home.join("auth.json"), &link)?;
        }
    }
    Ok(vec![
        ("HOME".into(), root.to_string_lossy().into_owned()),
        ("CODEX_HOME".into(), codex.to_string_lossy().into_owned()),
    ])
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
    }

    impl Exec for Fake {
        fn run(&self, spec: &ProcSpec) -> io::Result<ProcOutput> {
            self.calls.borrow_mut().push(spec.clone());
            let is_agent =
                spec.program == "claude" && !spec.cwd.ends_with("judge") || spec.program == "codex";
            if is_agent {
                if let Some((file, text)) = self.edit {
                    std::fs::write(spec.cwd.join(file), text)?;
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
            agent_env: vec![],
        }
    }

    const CLAUDE_OUT: &str = r#"{"type":"result","is_error":false,"num_turns":4,"result":"done",
        "total_cost_usd":0.05,"usage":{"input_tokens":10,"output_tokens":5},"modelUsage":{"claude-x":{}}}"#;

    #[test]
    fn unchanged_repo_fails_every_fact_and_oracle_hook_is_wired() {
        let c = case("metric-glossary");
        let fake = Fake {
            agent_stdout: CLAUDE_OUT.into(),
            edit: None,
            judge_reply: String::new(),
            calls: RefCell::new(vec![]),
        };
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
        let fixed = concat!(
            include_str!("../../../fixtures/eval/cases/metric-glossary/repo/perf/api.py"),
            "\n\ndef get_glossary(slug):\n",
            "    from perf.glossary import GLOSSARY\n",
            "    defs = GLOSSARY[platform_id(slug)]\n",
            "    return {\"definitions\": {k: v for k, v in defs.items() if v}}\n"
        );
        let fake = Fake {
            agent_stdout: CLAUDE_OUT.into(),
            edit: Some(("perf/api.py", fixed)),
            judge_reply: String::new(),
            calls: RefCell::new(vec![]),
        };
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
            "result": "{\"criteria\": [{\"id\": \"R1\", \"met\": true}, {\"id\": \"R2\", \"met\": true}, {\"id\": \"R3\", \"met\": true}]}",
            "usage": {}});
        let fake = Fake {
            agent_stdout: CLAUDE_OUT.into(),
            edit: Some(("BRIEF.md", "# Brief\n")),
            judge_reply: reply.to_string(),
            calls: RefCell::new(vec![]),
        };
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
        let fake = Fake {
            agent_stdout: CLAUDE_OUT.into(),
            edit: None,
            judge_reply: String::new(),
            calls: RefCell::new(vec![]),
        };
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

    #[cfg(unix)]
    #[test]
    fn codex_home_has_only_auth_link() {
        let root = tmp("codex-home");
        let real = tmp("codex-real");
        std::fs::write(real.join("auth.json"), "{}").unwrap();
        std::fs::write(real.join("history.jsonl"), "secret").unwrap();
        let env = isolated_codex_home(&root.join("home"), &real).unwrap();
        assert_eq!(env[0].0, "HOME");
        let codex = root.join("home/.codex");
        let names: Vec<_> = std::fs::read_dir(&codex)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["auth.json"]);
        assert_eq!(
            std::fs::read_to_string(codex.join("auth.json")).unwrap(),
            "{}"
        );
        isolated_codex_home(&root.join("home"), &real).unwrap(); // idempotent
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::remove_dir_all(&real).unwrap();
    }

    #[test]
    fn quotes_for_sh() {
        assert_eq!(shell_quote("/a b/it's"), r"'/a b/it'\''s'");
    }
}
