//! LLM judge run through Claude Code headless (subscription quota; its
//! family differs from the extractor's, D22).

use crate::checks::first_json_object;
use crate::exec::{Exec, ProcSpec};
use crate::login::{Logins, MARGIN};
use crate::run::AgentKind;
use crate::sandbox::Policy;
use aimem_adapters::claude_code::headless as claude;
use aimem_adapters::headless::{HeadlessSpec, RunUsage};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

/// Fills `{{NAME}}` placeholders. Every placeholder in the template must
/// have a value (checked on the template, so values may contain braces).
pub fn fill(template: &str, vars: &[(&str, &str)]) -> Result<String, String> {
    // Single pass, so a value that contains `{{...}}` is never expanded.
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let end = after.find("}}").ok_or("unclosed placeholder")?;
        let name = &after[..end];
        let value = vars
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| *v)
            .ok_or_else(|| format!("no value for placeholder {{{{{name}}}}}"))?;
        out.push_str(value);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// How long one judge attempt may take.
pub const JUDGE_TIMEOUT: Duration = Duration::from_secs(300);

pub struct Judgement {
    pub value: Value,
    pub usage: RunUsage,
}

/// A failed judgement, with the cost of the attempts that did run.
#[derive(Debug)]
pub struct JudgeError {
    pub message: String,
    pub cost_usd: Option<f64>,
}

/// Checks a judge reply's shape before it is scored.
pub type Validate<'a> = &'a dyn Fn(&Value) -> Result<(), String>;

enum Attempt {
    Ok(Judgement),
    /// The judge ran but its reply was empty or malformed: worth a retry
    /// (seen in the pilot: an occasional empty `result`).
    BadReply(String, Option<f64>),
    /// Did not start, timed out, exited non-zero or reported an error.
    Failed(String, Option<f64>),
}

fn add(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a + b),
        (a, b) => a.or(b),
    }
}

/// Runs the judge prompt in an empty dir, sandboxed with only a copy of
/// the Claude login (D55), and returns its JSON reply once
/// `validate` accepts it. Retries once on an empty or malformed reply,
/// never on a failed process. Each attempt keeps its raw output under
/// `workdir/attempt-<n>/`; cost is summed over attempts, also on failure.
pub fn judge(
    exec: &dyn Exec,
    prompt: &str,
    model: &str,
    workdir: &Path,
    logins: &Logins,
    validate: Validate<'_>,
) -> Result<Judgement, JudgeError> {
    let first = judge_once(
        exec,
        prompt,
        model,
        &workdir.join("attempt-1"),
        logins,
        validate,
    );
    let (e1, cost1) = match first {
        Attempt::Ok(j) => return Ok(j),
        Attempt::Failed(message, cost_usd) => return Err(JudgeError { message, cost_usd }),
        Attempt::BadReply(e, c) => (e, c),
    };
    match judge_once(
        exec,
        prompt,
        model,
        &workdir.join("attempt-2"),
        logins,
        validate,
    ) {
        Attempt::Ok(mut j) => {
            j.usage.cost_usd = add(j.usage.cost_usd, cost1);
            Ok(j)
        }
        Attempt::BadReply(e2, c2) | Attempt::Failed(e2, c2) => Err(JudgeError {
            message: format!("{e1}; retry: {e2}"),
            cost_usd: add(cost1, c2),
        }),
    }
}

fn judge_once(
    exec: &dyn Exec,
    prompt: &str,
    model: &str,
    dir: &Path,
    logins: &Logins,
    validate: Validate<'_>,
) -> Attempt {
    if let Err(e) = std::fs::create_dir_all(dir) {
        return Attempt::Failed(format!("judge dir: {e}"), None);
    }
    let cmd = claude::command(&HeadlessSpec {
        prompt: prompt.to_owned(),
        model: Some(model.to_owned()),
        session_start_hook: None,
        hook_timeout_secs: 2,
        reasoning_effort: None,
    });
    // The judge may write only `scratch`; the harness keeps its own files
    // (login copy, raw output) beside it, out of the judge's reach.
    let scratch = dir.join("scratch");
    if let Err(e) = std::fs::create_dir(&scratch) {
        return Attempt::Failed(format!("judge dir: {e}"), None);
    }
    let login = match logins.install(AgentKind::Claude, dir, JUDGE_TIMEOUT + MARGIN) {
        Ok(l) => l,
        Err(e) => return Attempt::Failed(format!("judge: {e}"), None),
    };
    let mut env = login.env.clone();
    env.push(("AIMEM_INTERNAL".into(), "1".into()));
    let ran = exec.run(&ProcSpec {
        program: cmd.program,
        args: cmd.args,
        cwd: scratch.clone(),
        env,
        timeout: JUDGE_TIMEOUT,
        sandbox: Some(Policy {
            writable: vec![scratch],
            files: vec![login.file.clone()],
            network: true,
            ..Policy::default()
        }),
    });
    drop(login);
    let out = match ran {
        Ok(o) => o,
        Err(e) => return Attempt::Failed(format!("judge did not start: {e}"), None),
    };
    let _ = std::fs::write(dir.join("stdout.json"), &out.stdout);
    let _ = std::fs::write(dir.join("stderr.txt"), &out.stderr);
    let usage = claude::parse_output(&out.stdout);
    let cost = usage.as_ref().and_then(|u| u.cost_usd);
    if out.timed_out {
        return Attempt::Failed("judge timed out".into(), cost);
    }
    if out.code != Some(0) {
        return Attempt::Failed(format!("judge exited with {:?}", out.code), cost);
    }
    let Some(usage) = usage else {
        return Attempt::Failed("judge output unreadable".into(), cost);
    };
    if usage.is_error {
        return Attempt::Failed("judge reported an error".into(), cost);
    }
    let text = usage.final_text.clone().unwrap_or_default();
    let _ = std::fs::write(dir.join("reply.txt"), &text);
    let Some(value) = first_json_object(&text) else {
        return Attempt::BadReply(
            format!(
                "judge reply has no JSON object: {:?}",
                text.chars().take(200).collect::<String>()
            ),
            cost,
        );
    };
    if let Err(e) = validate(&value) {
        return Attempt::BadReply(format!("judge reply malformed: {e}"), cost);
    }
    Attempt::Ok(Judgement { value, usage })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::ProcOutput;
    use std::cell::Cell;

    /// Replies in order; `code` applies to every call.
    struct Scripted {
        calls: Cell<u32>,
        replies: Vec<&'static str>,
        code: Option<i32>,
    }

    impl Exec for Scripted {
        fn run(&self, _: &ProcSpec) -> std::io::Result<ProcOutput> {
            let i = self.calls.get() as usize;
            self.calls.set(self.calls.get() + 1);
            let result = self.replies[i.min(self.replies.len() - 1)];
            Ok(ProcOutput {
                code: self.code,
                stdout: serde_json::json!({"type": "result", "is_error": false,
                    "total_cost_usd": 0.01, "result": result, "usage": {}})
                .to_string(),
                ..Default::default()
            })
        }
    }

    fn scripted(replies: Vec<&'static str>, code: Option<i32>) -> Scripted {
        Scripted {
            calls: Cell::new(0),
            replies,
            code,
        }
    }

    fn logins(dir: &Path) -> Logins {
        crate::login::test_logins(&dir.join("logins"), u64::MAX / 1000)
    }

    fn needs_ok(v: &Value) -> Result<(), String> {
        v["ok"].as_bool().map(|_| ()).ok_or_else(|| "no ok".into())
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d =
            std::env::temp_dir().join(format!("aimem-eval-judge-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn retries_once_on_empty_reply_and_keeps_both_attempts() {
        let dir = tmp("retry");
        let fake = scripted(vec!["", "{\"ok\": true}"], Some(0));
        let j = judge(&fake, "p", "m", &dir, &logins(&dir), &needs_ok).unwrap();
        assert_eq!(j.value["ok"], true);
        assert_eq!(fake.calls.get(), 2);
        assert!((j.usage.cost_usd.unwrap() - 0.02).abs() < 1e-9);
        assert!(dir.join("attempt-1/stdout.json").is_file());
        assert!(dir.join("attempt-2/reply.txt").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn malformed_twice_fails_with_summed_cost() {
        let dir = tmp("malformed");
        let fake = scripted(vec!["{}"], Some(0));
        let e = judge(&fake, "p", "m", &dir, &logins(&dir), &needs_ok)
            .err()
            .unwrap();
        assert_eq!(fake.calls.get(), 2);
        assert!(e.message.contains("malformed"), "{}", e.message);
        assert!((e.cost_usd.unwrap() - 0.02).abs() < 1e-9);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failed_process_is_not_retried_or_scored() {
        let dir = tmp("exit");
        let fake = scripted(vec!["{\"ok\": true}"], Some(1));
        let e = judge(&fake, "p", "m", &dir, &logins(&dir), &needs_ok)
            .err()
            .unwrap();
        assert_eq!(fake.calls.get(), 1);
        assert!(e.message.contains("exited"), "{}", e.message);
        assert_eq!(e.cost_usd, Some(0.01));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fills_all_or_fails() {
        assert_eq!(fill("a {{X}} b", &[("X", "1")]).unwrap(), "a 1 b");
        assert!(fill("a {{X}} {{Y}}", &[("X", "1")]).is_err());
        assert_eq!(
            fill("{{X}}-{{Y}}", &[("X", "{{Y}}"), ("Y", "2")]).unwrap(),
            "{{Y}}-2"
        );
    }
}
