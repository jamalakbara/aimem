//! Local extraction from already filtered session events.

use aimem_providers::{ChatProvider, ChatRequest, Message, Role as MessageRole, Usage};
use aimem_schema::{Locator, Role, SessionEvent};
use serde::Deserialize;

#[derive(Debug)]
pub enum ExtractError {
    Template,
    Provider,
    InputTooLarge,
    Response(Usage),
}

#[derive(Deserialize)]
struct Reply {
    records: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Candidate {
    #[serde(rename = "type")]
    kind: String,
    title: String,
    body: String,
    evidence: String,
}

pub struct Note {
    pub kind: &'static str,
    pub title: String,
    pub body: String,
    pub excerpt: String,
    pub origin: &'static str,
    pub locator: Locator,
}

pub fn extract(
    provider: &impl ChatProvider,
    template: &str,
    events: &[SessionEvent],
) -> Result<(Vec<Note>, Usage), ExtractError> {
    let (before, after) = template
        .split_once("{{TRANSCRIPT}}")
        .ok_or(ExtractError::Template)?;
    if after.contains("{{TRANSCRIPT}}") {
        return Err(ExtractError::Template);
    }
    let events: Vec<_> = events
        .iter()
        .cloned()
        .map(|mut event| {
            event.text = aimem_redact::clean(&event.text);
            event
        })
        .collect();
    let transcript = events
        .iter()
        .filter_map(|event| {
            let role = origin(event.role)?;
            let label = if role == "agent" { "assistant" } else { role };
            Some(format!("[{label}] {}\n", event.text))
        })
        .collect::<String>();
    if transcript.trim().is_empty() {
        return Ok((Vec::new(), Usage::default()));
    }
    if before.len() + transcript.len() + after.len() > 256 * 1024 {
        return Err(ExtractError::InputTooLarge);
    }
    let response = provider
        .chat(&ChatRequest {
            messages: vec![Message {
                role: MessageRole::User,
                content: format!("{before}{transcript}{after}"),
            }],
            json: true,
            max_output_tokens: 2048,
            temperature: 0.0,
        })
        .map_err(|_| ExtractError::Provider)?;
    let reply: Reply =
        serde_json::from_str(&response.text).map_err(|_| ExtractError::Response(response.usage))?;
    let notes = reply
        .records
        .into_iter()
        .filter_map(|candidate| serde_json::from_value(candidate).ok())
        .filter_map(|candidate| validate(candidate, &events))
        .collect();
    Ok((notes, response.usage))
}

fn origin(role: Role) -> Option<&'static str> {
    match role {
        Role::User => Some("user"),
        Role::Assistant => Some("agent"),
        Role::Tool => Some("tool"),
        Role::System => None,
    }
}

fn validate(candidate: Candidate, events: &[SessionEvent]) -> Option<Note> {
    let kind = match candidate.kind.as_str() {
        "decision" => "decision",
        "constraint" | "fact" => "fact",
        "convention" => "preference",
        _ => return None,
    };
    let title = candidate.title.trim();
    let body = candidate.body.trim();
    let excerpt = candidate.evidence.trim();
    if title.is_empty()
        || title.chars().count() > 120
        || body.is_empty()
        || body.split_whitespace().count() > 300
        || excerpt.is_empty()
        || excerpt.chars().count() > 512
        || [title, body, excerpt]
            .iter()
            .any(|s| aimem_redact::clean(s) != *s)
    {
        return None;
    }
    let mut matches = events
        .iter()
        .filter(|event| origin(event.role).is_some() && event.text.contains(excerpt));
    let event = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    Some(Note {
        kind,
        title: title.to_owned(),
        body: body.to_owned(),
        excerpt: excerpt.to_owned(),
        origin: origin(event.role)?,
        locator: event.locator.clone(),
    })
}
