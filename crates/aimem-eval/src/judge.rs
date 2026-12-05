//! LLM judge run through Claude Code headless (subscription quota; its
//! family differs from the extractor's, D22).

use crate::checks::first_json_object;
use crate::exec::{Exec, ProcSpec};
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

pub struct Judgement {
    pub value: Value,
    pub usage: RunUsage,
}

/// Runs the judge prompt in an empty dir and returns its JSON reply.
/// Retries once when the reply holds no JSON object (seen in the pilot:
/// an occasional empty `result`); cost is summed over both attempts.
pub fn judge(
    exec: &dyn Exec,
    prompt: &str,
    model: &str,
    workdir: &Path,
) -> Result<Judgement, String> {
    match judge_once(exec, prompt, model, workdir) {
        Ok(j) => Ok(j),
        Err((e, first_cost)) => {
            let mut j = judge_once(exec, prompt, model, workdir)
                .map_err(|(e2, _)| format!("{e}; retry: {e2}"))?;
            j.usage.cost_usd = match (j.usage.cost_usd, first_cost) {
                (Some(a), Some(b)) => Some(a + b),
                (a, b) => a.or(b),
            };
            Ok(j)
        }
    }
}

fn judge_once(
    exec: &dyn Exec,
    prompt: &str,
    model: &str,
    workdir: &Path,
) -> Result<Judgement, (String, Option<f64>)> {
    let cmd = claude::command(&HeadlessSpec {
        prompt: prompt.to_owned(),
        model: Some(model.to_owned()),
        session_start_hook: None,
        hook_timeout_secs: 2,
        reasoning_effort: None,
    });
    let out = exec
        .run(&ProcSpec {
            program: cmd.program,
            args: cmd.args,
            cwd: workdir.to_path_buf(),
            env: vec![("AIMEM_INTERNAL".into(), "1".into())],
            timeout: Duration::from_secs(300),
        })
        .map_err(|e| (format!("judge did not start: {e}"), None))?;
    let _ = std::fs::write(workdir.join("stdout.json"), &out.stdout);
    let usage = claude::parse_output(&out.stdout).ok_or_else(|| {
        (
            format!(
                "judge output unreadable (exit {:?}): {}",
                out.code,
                out.stderr.chars().take(300).collect::<String>()
            ),
            None,
        )
    })?;
    let text = usage.final_text.clone().unwrap_or_default();
    let _ = std::fs::write(workdir.join("reply.txt"), &text);
    let value = first_json_object(&text).ok_or_else(|| {
        (
            format!(
                "judge reply has no JSON object (is_error={}): {:?}",
                usage.is_error,
                text.chars().take(200).collect::<String>()
            ),
            usage.cost_usd,
        )
    })?;
    Ok(Judgement { value, usage })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::ProcOutput;
    use std::cell::Cell;

    /// First reply empty, second has JSON.
    struct Flaky(Cell<u32>);

    impl Exec for Flaky {
        fn run(&self, _: &ProcSpec) -> std::io::Result<ProcOutput> {
            self.0.set(self.0.get() + 1);
            let result = if self.0.get() == 1 {
                ""
            } else {
                "{\"ok\": true}"
            };
            Ok(ProcOutput {
                code: Some(0),
                stdout: serde_json::json!({"type": "result", "is_error": false,
                    "total_cost_usd": 0.01, "result": result, "usage": {}})
                .to_string(),
                ..Default::default()
            })
        }
    }

    #[test]
    fn retries_once_on_empty_reply() {
        let dir = std::env::temp_dir().join(format!("aimem-eval-judge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = Flaky(Cell::new(0));
        let j = judge(&fake, "p", "m", &dir).unwrap();
        assert_eq!(j.value["ok"], true);
        assert_eq!(fake.0.get(), 2);
        assert!((j.usage.cost_usd.unwrap() - 0.02).abs() < 1e-9);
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
