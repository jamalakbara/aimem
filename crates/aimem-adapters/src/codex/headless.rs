//! `codex exec` for evaluation runs (see [`crate::headless`]).

use crate::headless::{
    HeadlessCommand, HeadlessSpec, RunUsage, SandboxLogin, jwt_exp, rfc3339_utc_secs,
};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Layout of an isolated home for one Codex eval run. With `HOME` and
/// `CODEX_HOME` pointing here Codex loads no user plugins, skills, MCP
/// servers, memories or session history, and an agent that looks under
/// `~/.codex` finds nothing (the pilot saw a memory-off run search the
/// real history). Pure: the harness creates the dirs and copies the login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Isolation {
    /// Directory to create (mode 0700) before the run.
    pub codex_home: PathBuf,
    /// Login file to copy in (mode 0600) from the user's Codex home, and
    /// remove after the run.
    pub auth_file: PathBuf,
    /// Environment for the agent process.
    pub env: Vec<(String, String)>,
}

/// The login file inside a Codex home.
pub const AUTH_FILE: &str = "auth.json";

/// How long after `last_refresh` Codex is assumed not to refresh the
/// login on its own. Codex 0.172 refreshes ChatGPT logins about 8 days
/// after the last refresh; one day less leaves room (D55).
pub const REFRESH_AFTER_SECS: u64 = 7 * 86_400;

/// Stands in for the refresh token in the sandbox copy: Codex will not
/// load a login without one, and this one cannot rotate anything.
pub const NO_REFRESH_TOKEN: &str = "aimem-eval-no-refresh";

/// The sandbox copy of a Codex login: `auth.json` with the refresh token
/// replaced by [`NO_REFRESH_TOKEN`], so Codex cannot refresh (and so
/// rotate) the user's login. Valid until the earlier of the access token's
/// expiry and [`REFRESH_AFTER_SECS`] after `last_refresh` (when Codex
/// would try, and fail, to refresh). An API key in the file is left out
/// of the copy, and an API-key-only login is refused: eval runs use the
/// ChatGPT login, never a long-lived key (D55).
pub fn sandbox_login(raw: &str) -> Result<SandboxLogin, String> {
    let mut v: Value =
        serde_json::from_str(raw).map_err(|_| "Codex login file is not JSON".to_owned())?;
    let valid_until = match v["tokens"]["access_token"].as_str() {
        Some(access) => {
            let exp = jwt_exp(access).ok_or("Codex access token has no readable exp")?;
            let last = v["last_refresh"]
                .as_str()
                .and_then(rfc3339_utc_secs)
                .ok_or("Codex login has no readable last_refresh")?;
            exp.min(last.saturating_add(REFRESH_AFTER_SECS))
        }
        None => {
            return Err(
                "Codex login has no ChatGPT tokens (API-key logins are not used for eval)".into(),
            );
        }
    };
    if let Some(o) = v.as_object_mut() {
        o.insert("OPENAI_API_KEY".into(), Value::Null);
    }
    // `get_mut`, not indexing: indexing would add `"tokens": null`.
    if let Some(t) = v.get_mut("tokens").and_then(Value::as_object_mut) {
        t.insert("refresh_token".into(), NO_REFRESH_TOKEN.into());
    }
    Ok(SandboxLogin {
        contents: v.to_string(),
        valid_until,
    })
}

pub fn isolation(root: &Path) -> Isolation {
    let codex_home = root.join(".codex");
    Isolation {
        auth_file: codex_home.join(AUTH_FILE),
        env: vec![
            ("HOME".into(), root.to_string_lossy().into_owned()),
            (
                "CODEX_HOME".into(),
                codex_home.to_string_lossy().into_owned(),
            ),
        ],
        codex_home,
    }
}

pub fn command(spec: &HeadlessSpec) -> HeadlessCommand {
    let mut args: Vec<String> = [
        "exec",
        "--json",
        "--ephemeral",
        "--ignore-user-config",
        "--skip-git-repo-check",
        "--sandbox",
        "workspace-write",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if let Some(m) = &spec.model {
        args.extend(["--model".into(), m.clone()]);
    }
    if let Some(e) = &spec.reasoning_effort {
        args.extend([
            "-c".into(),
            format!("model_reasoning_effort={}", toml_str(e)),
        ]);
    }
    if let Some(cmd) = &spec.session_start_hook {
        // Codex skips untrusted hooks; the bypass covers every enabled hook,
        // which is why user config is ignored above (D53).
        args.push("--dangerously-bypass-hook-trust".into());
        args.extend([
            "-c".into(),
            format!(
                "hooks.SessionStart=[{{hooks=[{{type=\"command\",command={},timeout={}}}]}}]",
                toml_str(cmd),
                spec.hook_timeout_secs
            ),
        ]);
    }
    args.extend(["--".into(), spec.prompt.clone()]);
    HeadlessCommand {
        program: "codex".into(),
        args,
    }
}

/// A TOML basic string. JSON string escapes with ASCII output are valid TOML.
fn toml_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f || !c.is_ascii() => {
                if (c as u32) > 0xffff {
                    out.push_str(&format!("\\U{:08X}", c as u32));
                } else {
                    out.push_str(&format!("\\u{:04X}", c as u32));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Reads the JSONL events printed by `codex exec --json`: usage from every
/// `turn.completed`, the last agent message as the final text.
pub fn parse_output(stdout: &str) -> Option<RunUsage> {
    let mut usage = RunUsage::default();
    let mut seen = false;
    let mut turns = 0u32;
    let mut tool_calls = 0u32;
    for line in stdout.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        match v["type"].as_str() {
            Some("turn.completed") => {
                seen = true;
                turns += 1;
                let u = &v["usage"];
                let n = |x: &Value| x.as_u64().unwrap_or(0);
                usage.input_tokens += n(&u["input_tokens"]);
                usage.cached_input_tokens += n(&u["cached_input_tokens"]);
                usage.cache_write_tokens += n(&u["cache_write_input_tokens"]);
                usage.output_tokens += n(&u["output_tokens"]);
            }
            Some("turn.failed") | Some("error") => {
                seen = true;
                usage.is_error = true;
            }
            Some("item.completed") => match v["item"]["type"].as_str() {
                Some("agent_message") => {
                    usage.final_text = v["item"]["text"].as_str().map(str::to_owned);
                }
                Some("command_execution" | "file_change" | "mcp_tool_call") => tool_calls += 1,
                _ => {}
            },
            _ => {}
        }
    }
    usage.turns = Some(turns);
    usage.tool_calls = Some(tool_calls);
    seen.then_some(usage)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(hook: Option<&str>) -> HeadlessSpec {
        HeadlessSpec {
            prompt: "do it".into(),
            model: None,
            session_start_hook: hook.map(str::to_owned),
            hook_timeout_secs: 2,
            reasoning_effort: Some("medium".into()),
        }
    }

    #[test]
    fn command_is_isolated_and_prompt_last() {
        let c = command(&spec(None));
        assert_eq!(c.program, "codex");
        for flag in ["--ephemeral", "--ignore-user-config", "--json"] {
            assert!(c.args.iter().any(|a| a == flag), "{flag}");
        }
        assert!(
            !c.args
                .iter()
                .any(|a| a == "--dangerously-bypass-hook-trust")
        );
        assert!(
            c.args
                .iter()
                .any(|a| a == "model_reasoning_effort=\"medium\"")
        );
        assert_eq!(
            c.args[c.args.len() - 2..],
            ["--".to_string(), "do it".into()]
        );
    }

    // {"alg":"none"} . {"exp":1800000000,"sub":"x"} . (no signature)
    const ACCESS: &str = "eyJhbGciOiJub25lIn0.eyJleHAiOjE4MDAwMDAwMDAsInN1YiI6IngifQ.";

    #[test]
    fn login_valid_until_the_earlier_of_expiry_and_refresh() {
        let auth = |last: &str| {
            serde_json::json!({"auth_mode": "chatgpt", "OPENAI_API_KEY": null,
                "tokens": {"access_token": ACCESS, "refresh_token": "r"}, "last_refresh": last})
            .to_string()
        };
        // last_refresh 2026-12-03T14:44:07Z = 1796309047; +7d < exp.
        let l = sandbox_login(&auth("2026-12-03T14:44:07.1Z")).unwrap();
        assert_eq!(l.valid_until, 1_796_309_047 + REFRESH_AFTER_SECS);
        let copy: Value = serde_json::from_str(&l.contents).unwrap();
        assert_eq!(copy["tokens"]["refresh_token"], NO_REFRESH_TOKEN);
        assert_eq!(copy["tokens"]["access_token"], ACCESS);
        assert_eq!(copy["last_refresh"], "2026-12-03T14:44:07.1Z");
        // Refreshed long ago but token still valid: refresh time wins;
        // refreshed recently: the token's exp wins.
        let l = sandbox_login(&auth("2027-01-14T00:00:00Z")).unwrap();
        assert_eq!(l.valid_until, 1_800_000_000);
    }

    #[test]
    fn api_keys_are_never_copied_and_bad_logins_are_refused() {
        let both = serde_json::json!({"OPENAI_API_KEY": "sk-secret",
            "tokens": {"access_token": ACCESS, "refresh_token": "r"},
            "last_refresh": "2026-12-03T14:44:07Z"})
        .to_string();
        let l = sandbox_login(&both).unwrap();
        assert!(!l.contents.contains("sk-secret"));
        for raw in [
            "sk-secret",
            r#"{"OPENAI_API_KEY":"sk-secret"}"#,
            r#"{"OPENAI_API_KEY":null}"#,
            r#"{"tokens":{"access_token":"secret"},"last_refresh":"2026-12-03T14:44:07Z"}"#,
            &format!(r#"{{"tokens":{{"access_token":"{ACCESS}"}}}}"#),
        ] {
            let e = sandbox_login(raw).unwrap_err();
            assert!(!e.contains("secret"), "{e}");
        }
    }

    #[test]
    fn hook_is_trusted_for_this_run_and_quoted() {
        let c = command(&spec(Some(r#"cat "/x y/o.json" # ü"#)));
        assert!(
            c.args
                .iter()
                .any(|a| a == "--dangerously-bypass-hook-trust")
        );
        let hook = c.args.iter().find(|a| a.starts_with("hooks.")).unwrap();
        assert_eq!(
            hook,
            concat!(
                r#"hooks.SessionStart=[{hooks=[{type="command",command="cat \"/x y/o.json\" # "#,
                "\\u00FC",
                r#"",timeout=2}]}]"#
            )
        );
    }

    #[test]
    fn parses_events() {
        let out = concat!(
            "{\"type\":\"thread.started\",\"thread_id\":\"t\"}\n",
            "Reading additional input from stdin...\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"first\"}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"command_execution\",\"command\":\"ls\"}}\n",
            "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":100,\"cached_input_tokens\":60,\"cache_write_input_tokens\":0,\"output_tokens\":7}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"done\"}}\n",
            "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":50,\"cached_input_tokens\":0,\"output_tokens\":3}}\n",
        );
        let u = parse_output(out).unwrap();
        assert_eq!(
            (u.input_tokens, u.cached_input_tokens, u.output_tokens),
            (150, 60, 10)
        );
        assert_eq!(u.turns, Some(2));
        assert_eq!(u.tool_calls, Some(1));
        assert_eq!(u.final_text.as_deref(), Some("done"));
        assert!(!u.is_error);
        assert!(u.cost_usd.is_none());
    }

    #[test]
    fn no_turn_means_no_usage() {
        assert!(parse_output("garbage\n").is_none());
    }
}
