//! Claude Code hook input mapping. Capture only needs Stop notifications.

use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
pub struct Stop {
    pub session_id: String,
    pub transcript_path: PathBuf,
}

pub fn parse_stop(input: &[u8]) -> Option<Stop> {
    #[derive(Deserialize)]
    struct Payload {
        hook_event_name: String,
        #[serde(flatten)]
        stop: Stop,
    }

    let payload: Payload = serde_json::from_slice(input).ok()?;
    (payload.hook_event_name == "Stop").then_some(payload.stop)
}
