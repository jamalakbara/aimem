//! `claude -p` for evaluation runs (see [`crate::headless`]).

use crate::headless::{HeadlessCommand, HeadlessSpec, RunUsage};
use serde_json::{Value, json};

/// Tools an eval run may use without a permission prompt.
const TOOLS: &[&str] = &["Bash", "Read", "Edit", "Write", "Glob", "Grep"];

pub fn command(spec: &HeadlessSpec) -> HeadlessCommand {
    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "json",
        "--no-session-persistence",
        "--setting-sources",
        "project",
        "--strict-mcp-config",
        "--permission-mode",
        "acceptEdits",
        "--allowedTools",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.push(TOOLS.join(","));
    if let Some(m) = &spec.model {
        args.extend(["--model".into(), m.clone()]);
    }
    args.extend(["--settings".into(), settings(spec).to_string()]);
    args.extend(["--".into(), spec.prompt.clone()]);
    HeadlessCommand {
        program: "claude".into(),
        args,
    }
}

fn settings(spec: &HeadlessSpec) -> Value {
    match &spec.session_start_hook {
        Some(cmd) => json!({"hooks": {"SessionStart": [{"hooks": [
            {"type": "command", "command": cmd, "timeout": spec.hook_timeout_secs}
        ]}]}}),
        None => json!({}),
    }
}

/// Reads the single JSON result printed by `--output-format json`.
pub fn parse_output(stdout: &str) -> Option<RunUsage> {
    let v: Value = serde_json::from_str(stdout.trim()).ok()?;
    if v["type"] != "result" {
        return None;
    }
    let u = &v["usage"];
    let n = |x: &Value| x.as_u64().unwrap_or(0);
    let model = v["modelUsage"]
        .as_object()
        .and_then(|m| m.keys().next().cloned());
    Some(RunUsage {
        input_tokens: n(&u["input_tokens"]) + n(&u["cache_read_input_tokens"]),
        cached_input_tokens: n(&u["cache_read_input_tokens"]),
        cache_write_tokens: n(&u["cache_creation_input_tokens"]),
        output_tokens: n(&u["output_tokens"]),
        turns: v["num_turns"].as_u64().map(|t| t as u32),
        tool_calls: None,
        cost_usd: v["total_cost_usd"].as_f64(),
        model,
        is_error: v["is_error"].as_bool().unwrap_or(true),
        final_text: v["result"].as_str().map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(hook: Option<&str>) -> HeadlessSpec {
        HeadlessSpec {
            prompt: "do it".into(),
            model: Some("sonnet".into()),
            session_start_hook: hook.map(str::to_owned),
            hook_timeout_secs: 2,
            reasoning_effort: None,
        }
    }

    #[test]
    fn command_is_isolated_and_prompt_last() {
        let c = command(&spec(None));
        assert_eq!(c.program, "claude");
        for flag in ["--no-session-persistence", "--strict-mcp-config", "-p"] {
            assert!(c.args.iter().any(|a| a == flag), "{flag}");
        }
        assert_eq!(
            c.args[c.args.len() - 2..],
            ["--".to_string(), "do it".into()]
        );
        let i = c.args.iter().position(|a| a == "--settings").unwrap();
        assert_eq!(c.args[i + 1], "{}");
    }

    #[test]
    fn hook_goes_into_settings_with_timeout() {
        let c = command(&spec(Some("cat /x/oracle.json")));
        let i = c.args.iter().position(|a| a == "--settings").unwrap();
        let s: Value = serde_json::from_str(&c.args[i + 1]).unwrap();
        let h = &s["hooks"]["SessionStart"][0]["hooks"][0];
        assert_eq!(h["command"], "cat /x/oracle.json");
        assert_eq!(h["timeout"], 2);
    }

    #[test]
    fn parses_result() {
        let out = r#"{"type":"result","is_error":false,"num_turns":3,"result":"done",
            "total_cost_usd":0.0123,
            "usage":{"input_tokens":2,"cache_creation_input_tokens":100,
                     "cache_read_input_tokens":900,"output_tokens":40},
            "modelUsage":{"claude-sonnet-x":{}}}"#;
        let u = parse_output(out).unwrap();
        assert_eq!(u.input_tokens, 902);
        assert_eq!(u.cached_input_tokens, 900);
        assert_eq!(u.cache_write_tokens, 100);
        assert_eq!(u.output_tokens, 40);
        assert_eq!(u.turns, Some(3));
        assert_eq!(u.cost_usd, Some(0.0123));
        assert_eq!(u.model.as_deref(), Some("claude-sonnet-x"));
        assert!(!u.is_error);
        assert_eq!(u.final_text.as_deref(), Some("done"));
    }

    #[test]
    fn rejects_other_output() {
        assert!(parse_output("not json").is_none());
        assert!(parse_output(r#"{"type":"system"}"#).is_none());
    }
}
