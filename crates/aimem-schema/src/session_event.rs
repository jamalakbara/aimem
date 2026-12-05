//! `SessionEvent`: one normalized unit read from an agent transcript or hook
//! (docs/03 §12, docs/06 §2). Produced by adapters, consumed by capture.

use serde::{Deserialize, Serialize};

/// The agent a session belongs to (docs/03 §4 `session.agent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Agent {
    ClaudeCode,
    Codex,
}

/// Who produced the event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    /// A tool call (`text` empty, `tool.args_summary` set) or a tool result
    /// (`text` holds the output, `tool.call_id` links it to the call).
    Tool,
    System,
}

/// Tool details for `role = tool` events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolInfo {
    /// Tool name. Known on calls; absent on results (pair via `call_id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Agent-assigned id linking a call to its result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    /// Compact, truncated arguments of a call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args_summary: Option<String>,
    /// The result reported an error.
    #[serde(default, skip_serializing_if = "is_false")]
    pub error: bool,
}

/// Where the event came from inside the transcript (used by evidence,
/// docs/03 §3 `locator`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locator {
    /// Byte offset of the start of the source line in the transcript file.
    /// Absent for events that come only from hook input (no transcript
    /// position yet); never fabricated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub byte_offset: Option<u64>,
    /// Index of the content block within that line (0 when not applicable).
    pub block: u32,
    /// The agent's id for the source entry, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionEvent {
    pub session_id: String,
    pub agent: Agent,
    /// Timestamp as written by the agent (RFC 3339), when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ts: Option<String>,
    pub role: Role,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<ToolInfo>,
    pub locator: Locator,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_names_match_docs_03() {
        let e = SessionEvent {
            session_id: "s".into(),
            agent: Agent::ClaudeCode,
            ts: None,
            role: Role::Tool,
            text: String::new(),
            tool: Some(ToolInfo {
                name: Some("Bash".into()),
                call_id: Some("c1".into()),
                args_summary: Some("{}".into()),
                error: false,
            }),
            locator: Locator {
                byte_offset: Some(7),
                block: 1,
                entry_id: None,
            },
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["agent"], "claude-code");
        assert_eq!(v["role"], "tool");
        assert!(v.get("ts").is_none());
        assert!(v["tool"].get("error").is_none());
        assert_eq!(v["locator"]["byte_offset"], 7);
        let back: SessionEvent = serde_json::from_value(v).unwrap();
        assert_eq!(back, e);
    }
}
