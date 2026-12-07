//! One end-to-end run (docs/13 §2): copy the case repo, run the agent on
//! the follow-up task under the selected memory condition, then
//! apply the success check.

use crate::case::{CHECKS_PLACEHOLDER, Case, Split, SuccessCheck};
use crate::checks::{facts_applied, parse_unittest, rubric_score};
use crate::exec::{Exec, ProcSpec};
use crate::judge::{fill, judge};
use crate::login::{Logins, MARGIN};
use crate::render::oracle_hook_output;
use crate::sandbox::Policy;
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
    /// Product briefing backed by an isolated, pre-ingested case database.
    On,
    /// All labelled facts injected at SessionStart: the upper bound.
    Oracle,
}

pub struct LocalMemory {
    pub hook: PathBuf,
    pub stores: PathBuf,
    pub workspace: String,
}

pub struct RunOptions {
    pub memory: Option<LocalMemory>,
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub judge_model: String,
    pub agent_timeout: Duration,
    /// Contents of prompts/judge/rubric-v0.md, and its id for the record.
    pub rubric_template: String,
    pub rubric_prompt: String,
    /// Extra environment for the agent process.
    pub agent_env: Vec<(String, String)>,
    /// The user's logins, copied into each sandboxed run (D55).
    pub logins: Logins,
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
    pub split: Split,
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
        split: case.split,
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

/// Run the real hook in a separate, offline sandbox so the agent only
/// receives the briefing it would see through SessionStart.
fn prepare_briefing(
    exec: &dyn Exec,
    case: &Case,
    memory: &LocalMemory,
    run_dir: &Path,
    work: &Path,
) -> Result<PathBuf, String> {
    let source = memory.stores.join(&case.id);
    let database = source.join("local.sqlite3");
    if !database.is_file() {
        return Err(format!("Missing case database: {}", database.display()));
    }
    let data = run_dir.join("memory");
    let capture = data.join("capture");
    std::fs::create_dir_all(&capture).map_err(|e| e.to_string())?;
    let input = run_dir.join("memory-hook-input.json");
    std::fs::write(
        &input,
        claude_code::hook::replay_session_start(work).to_string(),
    )
    .map_err(|e| e.to_string())?;
    let mut env = vec![("AIMEM_DATA_DIR".into(), data.to_string_lossy().into_owned())];
    let expect_context = match std::fs::read_to_string(source.join("briefing-record")) {
        Ok(id) => {
            env.push(("AIMEM_BRIEFING_RECORD".into(), id.trim().to_owned()));
            true
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(format!("Read briefing selection: {e}")),
    };
    let out = exec
        .run(&ProcSpec {
            program: "bash".into(),
            args: vec![
                "-c".into(),
                "exec \"$@\" < \"$0\"".into(),
                input.to_string_lossy().into_owned(),
                memory.hook.to_string_lossy().into_owned(),
                "briefing".into(),
                "claude-code".into(),
                memory.workspace.clone(),
                work.to_string_lossy().into_owned(),
            ],
            cwd: work.to_path_buf(),
            env,
            timeout: Duration::from_secs(2),
            sandbox: Some(Policy {
                writable: vec![capture],
                readable: vec![input, memory.hook.clone(), work.to_path_buf()],
                files: vec![(database, data.join("local.sqlite3"))],
                network: false,
            }),
        })
        .map_err(|e| format!("Run product briefing: {e}"))?;
    if out.timed_out || out.code != Some(0) {
        return Err("Product briefing process failed".into());
    }
    let output: serde_json::Value = serde_json::from_str(&out.stdout)
        .map_err(|e| format!("Invalid product briefing output: {e}"))?;
    claude_code::hook::validate_replay_briefing(&output, expect_context)?;
    let path = run_dir.join("memory-hook-output.json");
    std::fs::write(&path, output.to_string()).map_err(|e| e.to_string())?;
    Ok(path)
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

    let output = match rec.condition {
        Condition::Off => None,
        Condition::On => {
            if rec.agent != AgentKind::Claude {
                return Err("Memory-on is available only for Claude Code".into());
            }
            let memory = opts
                .memory
                .as_ref()
                .ok_or("Missing memory-on configuration")?;
            Some(prepare_briefing(exec, case, memory, run_dir, &work)?)
        }
        Condition::Oracle => {
            let path = run_dir.join("oracle-hook-output.json");
            std::fs::write(&path, oracle_hook_output(case)).map_err(|e| e.to_string())?;
            Some(path)
        }
    };
    let hook = output
        .as_ref()
        .map(|path| format!("cat {}", shell_quote(&path.to_string_lossy())));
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
    // The sandbox home is an empty tmpfs: no user settings, plugins,
    // memories or session history, only a read-only login copy (D55).
    let login = opts
        .logins
        .install(rec.agent, run_dir, opts.agent_timeout + MARGIN)?;
    let mut env = opts.agent_env.clone();
    env.extend(login.env.iter().cloned());
    let out = exec
        .run(&ProcSpec {
            program: cmd.program,
            args: cmd.args,
            cwd: work.clone(),
            env,
            timeout: opts.agent_timeout,
            sandbox: Some(Policy {
                writable: vec![work.clone()],
                readable: output.into_iter().collect(),
                files: vec![login.file.clone()],
                network: true,
            }),
        })
        .map_err(|e| format!("agent did not start: {e}"))?;
    drop(login);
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
            // The checks are mounted read-only at a path outside `work`.
            // Nothing is written into, or mounted through, `work`: the agent
            // controlled it (planted symlinks, or a process racing us).
            let command: Vec<String> = command
                .iter()
                .map(|a| {
                    if a == CHECKS_PLACEHOLDER {
                        CHECKS_MOUNT.to_owned()
                    } else {
                        a.clone()
                    }
                })
                .collect();
            let checks = std::path::absolute(case.dir.join("checks"))
                .map_err(|e| format!("checks dir: {e}"))?;
            let check = exec
                .run(&ProcSpec {
                    program: command[0].clone(),
                    args: command[1..].to_vec(),
                    cwd: work.clone(),
                    // The checks dir is read-only.
                    env: vec![("PYTHONDONTWRITEBYTECODE".into(), "1".into())],
                    timeout: Duration::from_secs(120),
                    // Runs agent-written code: no network, sees only work.
                    sandbox: Some(Policy {
                        writable: vec![work.clone()],
                        files: vec![(checks, CHECKS_MOUNT.into())],
                        ..Policy::default()
                    }),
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
            let j = judge(
                exec,
                &prompt,
                &opts.judge_model,
                &judge_dir,
                &opts.logins,
                &validate,
            )
            .map_err(|e| {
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
    // One path component under `root` (a harness-made dir), so no
    // intermediate symlink can redirect the read.
    let mut parts = Path::new(rel).components();
    if !matches!(
        (parts.next(), parts.next()),
        (Some(std::path::Component::Normal(_)), None)
    ) {
        return Err(format!("{rel} must be a file name in the work dir"));
    }
    let path = root.join(rel);
    let meta = std::fs::symlink_metadata(&path).map_err(|_| format!("agent wrote no {rel}"))?;
    if !meta.file_type().is_file() {
        return Err(format!("{rel} is not a regular file"));
    }
    // Non-blocking, so a FIFO swapped in after the check cannot hang the
    // harness. Platforms without a known flag value refuse.
    let nonblock = O_NONBLOCK.ok_or("reading rubric output: O_NONBLOCK unknown here")?;
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut o, nonblock);
    #[cfg(not(unix))]
    let _ = nonblock;
    let mut f = o.open(&path).map_err(|e| format!("{rel}: {e}"))?;
    let opened = f.metadata().map_err(|e| format!("{rel}: {e}"))?;
    if !opened.is_file() {
        return Err(format!("{rel} is not a regular file"));
    }
    // Swapped for a symlink after the check: the opened file differs.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (opened.dev(), opened.ino()) != (meta.dev(), meta.ino()) {
            return Err(format!("{rel} changed while being read"));
        }
    }
    let mut text = String::new();
    io::Read::read_to_string(&mut f, &mut text).map_err(|e| format!("{rel}: {e}"))?;
    Ok(text)
}

/// Single-quotes `s` for `sh`.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Recursive copy; `dst` must not exist yet. Skips `__pycache__`.
/// `O_NONBLOCK` where its value is known (no libc dependency).
#[cfg(all(
    target_os = "linux",
    any(
        target_arch = "x86_64",
        target_arch = "x86",
        target_arch = "aarch64",
        target_arch = "arm",
        target_arch = "riscv64"
    )
))]
const O_NONBLOCK: Option<i32> = Some(0o4000);
#[cfg(target_os = "macos")]
const O_NONBLOCK: Option<i32> = Some(0x4);
#[cfg(not(any(
    target_os = "macos",
    all(
        target_os = "linux",
        any(
            target_arch = "x86_64",
            target_arch = "x86",
            target_arch = "aarch64",
            target_arch = "arm",
            target_arch = "riscv64"
        )
    )
)))]
const O_NONBLOCK: Option<i32> = None;

/// Where the hidden checks are mounted inside the check sandbox: not
/// under any writable mount.
pub const CHECKS_MOUNT: &str = "/aimem-checks";

/// Copies a trusted tree (a case's repo or checks) into `dst`.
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

    /// Runs a hidden check for real without the OS sandbox (sandbox.rs
    /// tests that), pointing it at the checks' host dir instead of the
    /// mount.
    fn run_bare(spec: &ProcSpec) -> io::Result<ProcOutput> {
        let mut bare = spec.clone();
        for (src, dst) in spec.sandbox.iter().flat_map(|p| &p.files) {
            let (src, dst) = (src.to_string_lossy(), dst.to_string_lossy());
            for a in &mut bare.args {
                if *a == dst {
                    *a = src.to_string();
                }
            }
        }
        bare.sandbox = None;
        crate::exec::RealExec.run(&bare)
    }

    /// (CODEX_HOME, inside path, host copy contents, host copy mode).
    type LoginSeen = (Option<String>, PathBuf, String, u32);

    /// Fake exec: the "agent" applies a scripted edit; checks run for real
    /// through `sh`-free std::process (python3), judge returns a canned reply.
    struct Fake {
        agent_stdout: String,
        edit: Option<(&'static str, &'static str)>,
        judge_reply: String,
        calls: RefCell<Vec<ProcSpec>>,
        agent_timed_out: bool,
        /// The login the agent got: (CODEX_HOME, inside path, host copy
        /// contents, host copy mode).
        login_seen: RefCell<Option<LoginSeen>>,
    }

    fn fake(agent_stdout: &str, edit: Option<(&'static str, &'static str)>, judge: String) -> Fake {
        Fake {
            agent_stdout: agent_stdout.into(),
            edit,
            judge_reply: judge,
            calls: RefCell::new(vec![]),
            agent_timed_out: false,
            login_seen: RefCell::new(None),
        }
    }

    impl Exec for Fake {
        fn run(&self, spec: &ProcSpec) -> io::Result<ProcOutput> {
            self.calls.borrow_mut().push(spec.clone());
            if spec.env.iter().any(|(name, _)| name == "AIMEM_DATA_DIR") {
                return Ok(ProcOutput {
                    code: Some(0),
                    stdout: r#"{"systemMessage":"memory: 1 records"}"#.into(),
                    ..Default::default()
                });
            }
            let is_judge = spec.env.contains(&("AIMEM_INTERNAL".into(), "1".into()));
            let is_agent = (spec.program == "claude" || spec.program == "codex") && !is_judge;
            if is_agent {
                #[cfg(unix)]
                if let Some((host, inside)) = spec.sandbox.as_ref().and_then(|p| p.files.first()) {
                    use std::os::unix::fs::PermissionsExt;
                    let codex_home = spec
                        .env
                        .iter()
                        .find(|(k, _)| k == "CODEX_HOME")
                        .map(|(_, v)| v.clone());
                    let mode = std::fs::metadata(host)?.permissions().mode() & 0o777;
                    *self.login_seen.borrow_mut() = Some((
                        codex_home,
                        inside.clone(),
                        std::fs::read_to_string(host)?,
                        mode,
                    ));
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
            run_bare(spec)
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
        // Parallel tests share these read-only source files. Write them once
        // before any test attempts to read a login.
        static LOGINS: std::sync::OnceLock<crate::login::Logins> = std::sync::OnceLock::new();
        let logins = LOGINS.get_or_init(|| {
            crate::login::test_logins(
                &std::env::temp_dir().join(format!("aimem-eval-run-logins-{}", std::process::id())),
                u64::MAX / 1000,
            )
        });
        RunOptions {
            memory: None,
            model: Some("m".into()),
            reasoning_effort: None,
            judge_model: "j".into(),
            agent_timeout: Duration::from_secs(5),
            rubric_template: "{{TASK}}|{{CRITERIA}}|{{OUTPUT}}".into(),
            rubric_prompt: "judge/rubric-v0.md@test".into(),
            agent_env: vec![],
            logins: logins.clone(),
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
    fn memory_on_mounts_only_rendered_briefing_in_agent_sandbox() {
        let case = case("metric-glossary");
        let fake = fake(CLAUDE_OUT, None, String::new());
        let dir = tmp("memory-on");
        let stores = dir.join("stores");
        let source = stores.join(&case.id);
        std::fs::create_dir_all(&source).unwrap();
        let database = source.join("local.sqlite3");
        std::fs::write(&database, b"placeholder for mount test").unwrap();
        let hook = dir.join("aimem-hook");
        let mut opts = opts();
        opts.memory = Some(LocalMemory {
            hook: hook.clone(),
            stores,
            workspace: "eval".into(),
        });
        let rec = run_case(
            &fake,
            &case,
            AgentKind::Claude,
            Condition::On,
            &opts,
            "on",
            &dir,
        );
        assert!(rec.valid, "{:?}", rec.error);
        let calls = fake.calls.borrow();
        let briefing = calls[0].sandbox.as_ref().unwrap();
        assert!(!briefing.network);
        assert_eq!(briefing.writable, [dir.join("memory/capture")]);
        assert_eq!(
            briefing.files[0],
            (database, dir.join("memory/local.sqlite3"))
        );
        assert!(briefing.readable.contains(&hook));
        let agent = &calls[1];
        let policy = agent.sandbox.as_ref().unwrap();
        assert_eq!(policy.readable, [dir.join("memory-hook-output.json")]);
        assert_eq!(policy.writable, [dir.join("work")]);
        assert_eq!(policy.files.len(), 1);
        assert!(
            agent
                .args
                .iter()
                .any(|arg| arg.contains("memory-hook-output.json"))
        );
    }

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
        // Agent: network, writes only its work dir, reads the oracle file
        // and a login copy that is gone after the run.
        assert_eq!(
            calls[0].sandbox,
            Some(Policy {
                writable: vec![dir.join("work")],
                readable: vec![dir.join("oracle-hook-output.json")],
                files: vec![(
                    dir.join("login/login.json"),
                    "/home/aimem-eval/.claude/.credentials.json".into()
                )],
                network: true,
            })
        );
        assert!(!dir.join("login").exists());
        // Hidden checks run agent-written code: no network, no login,
        // checks mounted read-only (never copied into `work`).
        assert_eq!(
            calls[1].sandbox,
            Some(Policy {
                writable: vec![dir.join("work")],
                files: vec![(
                    std::path::absolute(c.dir.join("checks")).unwrap(),
                    CHECKS_MOUNT.into()
                )],
                ..Policy::default()
            })
        );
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
        let p = judge_call.sandbox.as_ref().unwrap();
        assert!(p.network && p.readable.is_empty());
        // The judge writes only a scratch dir; its artifacts sit beside it.
        assert_eq!(p.writable, [dir.join("judge/attempt-1/scratch")]);
        assert_eq!(judge_call.cwd, dir.join("judge/attempt-1/scratch"));
        assert!(!dir.join("judge/attempt-1/login").exists());
        assert!(dir.join("judge/attempt-1/stdout.json").is_file());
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
    fn codex_gets_a_private_login_copy_that_is_removed() {
        let c = case("metric-glossary");
        let real = tmp("codex-real");
        let auth =
            serde_json::json!({"OPENAI_API_KEY": "sk-fake", "last_refresh": "1970-01-12T13:46:40Z",
            "tokens": {"access_token": crate::login::FAKE_ACCESS, "refresh_token": "real-refresh"}})
            .to_string();
        std::fs::write(real.join("auth.json"), &auth).unwrap();
        std::fs::write(real.join("history.jsonl"), "secret").unwrap();
        let codex_out = r#"{"type":"turn.completed","usage":{"input_tokens":1,"output_tokens":1}}"#;
        let f = fake(codex_out, None, String::new());
        let mut o = opts();
        o.logins.codex = Some(real.join("auth.json"));
        let dir = tmp("codex-run");
        let rec = run_case(&f, &c, AgentKind::Codex, Condition::Off, &o, "r7", &dir);
        assert!(rec.valid, "{:?}", rec.error);
        let (codex_home, inside, contents, mode) = f.login_seen.borrow().clone().unwrap();
        assert_eq!(codex_home.as_deref(), Some("/home/aimem-eval/.codex"));
        assert_eq!(inside, Path::new("/home/aimem-eval/.codex/auth.json"));
        // No usable refresh token and no API key in the copy.
        assert!(contents.contains("aimem-eval-no-refresh"), "{contents}");
        assert!(!contents.contains("real-refresh") && !contents.contains("sk-fake"));
        assert_eq!(mode, 0o600);
        assert!(!dir.join("login").exists(), "login copy removed");
        assert_eq!(
            std::fs::read_to_string(real.join("auth.json")).unwrap(),
            auth
        );
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&real).unwrap();
    }

    /// With the real sandbox (skipped without bubblewrap unless
    /// `AIMEM_REQUIRE_BWRAP=1`): the checks run from their read-only mount
    /// outside `work` and pass on a correct fix, also when the agent left
    /// `checks` symlinks in `work` (to a host dir, or to a dir in `work`):
    /// nothing is written through them and `work` is not touched.
    #[cfg(target_os = "linux")]
    #[test]
    fn checks_symlink_planted_by_the_agent_is_not_followed() {
        use crate::sandbox::SandboxExec;
        let path = std::env::var("PATH").unwrap_or_default();
        let sx = match SandboxExec::new(crate::exec::RealExec, &path) {
            Ok(s) => s,
            Err(e) if std::env::var("AIMEM_REQUIRE_BWRAP").as_deref() == Ok("1") => {
                panic!("bubblewrap required: {e}")
            }
            Err(_) => return,
        };
        let c = case("metric-glossary");
        let dir = tmp("checks-link");
        let outside = dir.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        /// `checks` in work points at the given target (host path or a
        /// dir inside work); `planted-link` points inside work.
        struct Plant<'a>(Option<PathBuf>, &'a dyn Exec);
        impl Exec for Plant<'_> {
            fn run(&self, spec: &ProcSpec) -> io::Result<ProcOutput> {
                if spec.program == "claude" {
                    if let Some(target) = &self.0 {
                        std::fs::create_dir(spec.cwd.join("planted-inner"))?;
                        std::os::unix::fs::symlink(target, spec.cwd.join("checks"))?;
                        std::os::unix::fs::symlink("planted-inner", spec.cwd.join("planted-link"))?;
                    }
                    std::fs::write(spec.cwd.join("perf/api.py"), GLOSSARY_FIX)?;
                    return Ok(ProcOutput {
                        code: Some(0),
                        stdout: CLAUDE_OUT.into(),
                        ..Default::default()
                    });
                }
                self.1.run(spec)
            }
        }
        let control = run_case(
            &Plant(None, &sx),
            &c,
            AgentKind::Claude,
            Condition::Off,
            &opts(),
            "r10",
            &dir.join("control"),
        );
        assert!(
            control.success,
            "{:?}",
            std::fs::read_to_string(dir.join("control/check.out"))
        );
        let rec = run_case(
            &Plant(Some(outside.clone()), &sx),
            &c,
            AgentKind::Claude,
            Condition::Off,
            &opts(),
            "r11",
            &dir.join("planted"),
        );
        assert!(
            rec.success,
            "{:?} {:?}",
            rec.error,
            std::fs::read_to_string(dir.join("planted/check.out"))
        );
        assert_eq!(
            std::fs::read_dir(&outside).unwrap().count(),
            0,
            "wrote outside"
        );
        assert_eq!(
            std::fs::read_dir(dir.join("planted/work/planted-inner"))
                .unwrap()
                .count(),
            0,
            "wrote through a symlink in work"
        );
        assert!(!dir.join("control/work/checks").exists(), "work untouched");
        // `checks` pointing at a dir inside work (the old mount spot).
        let inner = run_case(
            &Plant(Some("planted-inner".into()), &sx),
            &c,
            AgentKind::Claude,
            Condition::Off,
            &opts(),
            "r12",
            &dir.join("inner"),
        );
        assert!(inner.success, "{:?}", inner.error);
        assert_eq!(
            std::fs::read_dir(dir.join("inner/work/planted-inner"))
                .unwrap()
                .count(),
            0,
            "wrote through work/checks"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn expiring_login_refuses_the_run_before_the_agent_starts() {
        let c = case("metric-glossary");
        let f = fake(CLAUDE_OUT, None, String::new());
        let mut o = opts();
        let dir = tmp("expiring");
        // Valid 10 more minutes; the run needs its timeout plus the margin.
        o.logins = crate::login::test_logins(&dir.join("logins"), 1_000_000 + 600);
        o.agent_timeout = Duration::from_secs(15 * 60);
        let rec = run_case(&f, &c, AgentKind::Claude, Condition::Off, &o, "r9", &dir);
        assert!(!rec.valid && !rec.success);
        assert!(rec.error.unwrap().contains("refresh"));
        assert!(f.calls.borrow().is_empty(), "nothing started");
        std::fs::remove_dir_all(&dir).unwrap();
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
