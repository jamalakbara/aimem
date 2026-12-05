//! OpenAI-compatible `/chat/completions` client.

use crate::{ChatProvider, ChatRequest, Completion, ProviderError, Role, Usage};
use serde_json::{Value, json};
use std::time::Duration;

/// Client for any endpoint that speaks the OpenAI chat-completions shape.
pub struct OpenAiCompat {
    /// Base URL up to the version, e.g. `https://api.openai.com/v1`.
    base_url: String,
    api_key: String,
    model: String,
    agent: ureq::Agent,
}

impl OpenAiCompat {
    pub fn new(base_url: &str, api_key: &str, model: &str, timeout: Duration) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_owned(),
            api_key: api_key.trim().to_owned(),
            model: model.trim().to_owned(),
            agent: ureq::AgentBuilder::new().timeout(timeout).build(),
        }
    }
}

impl ChatProvider for OpenAiCompat {
    fn chat(&self, req: &ChatRequest) -> Result<Completion, ProviderError> {
        let body = request_body(&self.model, req);
        let resp = self
            .agent
            .post(&format!("{}/chat/completions", self.base_url))
            .set("Authorization", &format!("Bearer {}", self.api_key))
            .send_json(body);
        let value: Value = match resp {
            Ok(r) => r
                .into_json()
                .map_err(|e| ProviderError::BadResponse(e.to_string()))?,
            Err(ureq::Error::Status(status, r)) => {
                let text = r.into_string().unwrap_or_default();
                return Err(ProviderError::Api {
                    status,
                    message: error_message(&text),
                });
            }
            Err(e) => return Err(ProviderError::Transport(e.to_string())),
        };
        parse_response(&value)
    }
}

/// Builds the JSON body (pure, for tests).
pub(crate) fn request_body(model: &str, req: &ChatRequest) -> Value {
    let messages: Vec<Value> = req
        .messages
        .iter()
        .map(|m| {
            let role = match m.role {
                Role::System => "system",
                Role::User => "user",
            };
            json!({"role": role, "content": m.content})
        })
        .collect();
    let mut body = json!({
        "model": model,
        "messages": messages,
        "max_completion_tokens": req.max_output_tokens,
        "temperature": req.temperature,
    });
    if req.json {
        body["response_format"] = json!({"type": "json_object"});
    }
    body
}

/// Reads text, model and usage from a reply (pure, for tests).
pub(crate) fn parse_response(v: &Value) -> Result<Completion, ProviderError> {
    let text = v["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| ProviderError::BadResponse("no choices[0].message.content".into()))?;
    let u = &v["usage"];
    let n = |x: &Value| x.as_u64().unwrap_or(0);
    Ok(Completion {
        text: text.to_owned(),
        model: v["model"].as_str().unwrap_or_default().to_owned(),
        usage: Usage {
            input_tokens: n(&u["prompt_tokens"]),
            cached_input_tokens: n(&u["prompt_tokens_details"]["cached_tokens"]),
            output_tokens: n(&u["completion_tokens"]),
        },
    })
}

/// The provider's error message, never the request (which holds the key).
fn error_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
        .unwrap_or_else(|| body.chars().take(200).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Message;

    fn req(json: bool) -> ChatRequest {
        ChatRequest {
            messages: vec![
                Message {
                    role: Role::System,
                    content: "sys".into(),
                },
                Message {
                    role: Role::User,
                    content: "hi".into(),
                },
            ],
            json,
            max_output_tokens: 100,
            temperature: 0.0,
        }
    }

    #[test]
    fn body_has_model_messages_and_json_mode() {
        let b = request_body("m1", &req(true));
        assert_eq!(b["model"], "m1");
        assert_eq!(b["messages"][0]["role"], "system");
        assert_eq!(b["messages"][1]["content"], "hi");
        assert_eq!(b["response_format"]["type"], "json_object");
        assert!(
            request_body("m1", &req(false))
                .get("response_format")
                .is_none()
        );
    }

    #[test]
    fn parses_text_and_usage() {
        let v = json!({
            "model": "gpt-x-2026",
            "choices": [{"message": {"content": "{\"a\":1}"}}],
            "usage": {"prompt_tokens": 1200, "completion_tokens": 80,
                      "prompt_tokens_details": {"cached_tokens": 200}}
        });
        let c = parse_response(&v).unwrap();
        assert_eq!(c.text, "{\"a\":1}");
        assert_eq!(c.model, "gpt-x-2026");
        assert_eq!(
            c.usage,
            Usage {
                input_tokens: 1200,
                cached_input_tokens: 200,
                output_tokens: 80
            }
        );
    }

    #[test]
    fn missing_content_is_bad_response() {
        assert!(matches!(
            parse_response(&json!({"choices": []})),
            Err(ProviderError::BadResponse(_))
        ));
    }

    #[test]
    fn error_message_prefers_provider_message() {
        assert_eq!(
            error_message(r#"{"error":{"message":"bad key"}}"#),
            "bad key"
        );
        assert_eq!(error_message("plain"), "plain");
    }

    #[test]
    fn cost_per_million() {
        let u = Usage {
            input_tokens: 1_000_000,
            cached_input_tokens: 0,
            output_tokens: 500_000,
        };
        assert!((u.cost_usd(0.15, 0.60, None) - 0.45).abs() < 1e-9);
        let cached = Usage {
            cached_input_tokens: 1_000_000,
            ..u
        };
        assert!((cached.cost_usd(0.15, 0.60, Some(0.075)) - 0.375).abs() < 1e-9);
    }
}
