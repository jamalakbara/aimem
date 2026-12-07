//! Claude Code hook input and output mapping.

use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
pub struct CaptureNotification {
    pub session_id: String,
    pub transcript_path: PathBuf,
}

pub fn parse_capture_notification(input: &[u8]) -> Option<CaptureNotification> {
    #[derive(Deserialize)]
    struct Payload {
        hook_event_name: String,
        #[serde(flatten)]
        capture: CaptureNotification,
    }

    let payload: Payload = serde_json::from_slice(input).ok()?;
    matches!(payload.hook_event_name.as_str(), "Stop" | "SessionEnd").then_some(payload.capture)
}

#[derive(Deserialize)]
pub struct ContextRequest {
    pub session_id: String,
    pub cwd: PathBuf,
    pub transcript_path: Option<PathBuf>,
    pub prompt: Option<String>,
    pub source: Option<String>,
}

pub fn parse_context_request(input: &[u8]) -> Option<ContextRequest> {
    #[derive(Deserialize)]
    struct Payload {
        hook_event_name: String,
        #[serde(flatten)]
        session: ContextRequest,
    }

    let payload: Payload = serde_json::from_slice(input).ok()?;
    let mut session = payload.session;
    match payload.hook_event_name.as_str() {
        "SessionStart" => session.prompt = None,
        "UserPromptSubmit" => {
            session.prompt.as_ref()?;
        }
        _ => return None,
    }
    Some(session)
}

/// A synthetic SessionStart request for replaying the briefing hook.
pub fn replay_session_start(cwd: &std::path::Path) -> serde_json::Value {
    serde_json::json!({
        "hook_event_name": "SessionStart",
        "session_id": "eval-replay",
        "cwd": cwd,
        "source": "startup"
    })
}

pub fn briefing_output(status: &str, context: Option<&str>, per_prompt: bool) -> serde_json::Value {
    let mut output = serde_json::json!({"systemMessage": status});
    if let Some(context) = context {
        output["hookSpecificOutput"] = serde_json::json!({
            "hookEventName": if per_prompt { "UserPromptSubmit" } else { "SessionStart" },
            "additionalContext": context,
        });
    }
    output
}
