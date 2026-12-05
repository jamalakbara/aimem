//! Headless agent runs for evaluation (docs/13, D53): how to start each
//! agent non-interactively and read its usage report. Pure: callers spawn
//! the process (side effects stay with the caller, docs/17 §3).
//!
//! Every run is isolated from the user's setup and leaves no transcript
//! behind for the daemon (Q21): Claude Code gets `--no-session-persistence`,
//! no user settings and no MCP servers; Codex gets `--ephemeral` and
//! `--ignore-user-config`. Hooks are passed per run only.

/// What to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadlessSpec {
    pub prompt: String,
    /// Model override; `None` uses the agent's default.
    pub model: Option<String>,
    /// Shell command registered as the only `SessionStart` hook, if any.
    pub session_start_hook: Option<String>,
    /// Hook `timeout` in seconds (D53).
    pub hook_timeout_secs: u32,
    /// Codex reasoning effort (`low`, `medium`, `high`); ignored for Claude.
    pub reasoning_effort: Option<String>,
}

/// Program and arguments. Run with stdin closed (06 §5.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadlessCommand {
    pub program: String,
    pub args: Vec<String>,
}

/// Usage of one run, as far as the agent reports it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunUsage {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    pub turns: Option<u32>,
    /// Tool actions (commands, file changes, MCP calls), where reported.
    pub tool_calls: Option<u32>,
    /// API-equivalent cost reported by the agent (Claude Code only).
    pub cost_usd: Option<f64>,
    pub model: Option<String>,
    pub is_error: bool,
    pub final_text: Option<String>,
}

/// What a `SessionStart` hook prints to add `text` to the agent's context.
/// The same JSON shape works for Claude Code and Codex (D53c).
pub fn session_start_context(text: &str) -> String {
    serde_json::json!({"hookSpecificOutput": {
        "hookEventName": "SessionStart",
        "additionalContext": text,
    }})
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_start_context_is_json_envelope() {
        let v: serde_json::Value =
            serde_json::from_str(&session_start_context("a \"b\"\nc")).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "SessionStart");
        assert_eq!(v["hookSpecificOutput"]["additionalContext"], "a \"b\"\nc");
    }
}
