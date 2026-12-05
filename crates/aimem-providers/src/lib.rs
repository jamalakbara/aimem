//! LLM providers (docs/07). Only this crate knows LLM wire APIs (02 §5).
//!
//! M0: one chat-completion trait and an OpenAI-compatible client (OpenAI,
//! BytePlus ModelArk and others speak the same `/chat/completions` shape),
//! used by the eval pilot. Embeddings come later.

#[cfg(feature = "openai-compat")]
mod openai_compat;

#[cfg(feature = "openai-compat")]
pub use openai_compat::OpenAiCompat;

/// One chat message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    System,
    User,
}

/// A chat completion request.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatRequest {
    pub messages: Vec<Message>,
    /// Ask the provider for a JSON object reply.
    pub json: bool,
    pub max_output_tokens: u32,
    pub temperature: f32,
}

/// Token counts as reported by the provider.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
}

impl Usage {
    /// Cost in USD for prices given per million tokens. Cached input is
    /// billed at the input price unless `cached_in` is given.
    pub fn cost_usd(&self, price_in: f64, price_out: f64, cached_in: Option<f64>) -> f64 {
        let cached = self.cached_input_tokens.min(self.input_tokens);
        let uncached = self.input_tokens - cached;
        (uncached as f64 * price_in
            + cached as f64 * cached_in.unwrap_or(price_in)
            + self.output_tokens as f64 * price_out)
            / 1_000_000.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    pub text: String,
    /// Model name the provider reports having used.
    pub model: String,
    pub usage: Usage,
}

#[derive(Debug)]
pub enum ProviderError {
    /// Network or HTTP transport failure.
    Transport(String),
    /// The provider answered with an error status.
    Api { status: u16, message: String },
    /// The reply did not have the expected shape.
    BadResponse(String),
}

impl std::fmt::Display for ProviderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(m) => write!(f, "transport error: {m}"),
            Self::Api { status, message } => write!(f, "provider error {status}: {message}"),
            Self::BadResponse(m) => write!(f, "unexpected response: {m}"),
        }
    }
}

impl std::error::Error for ProviderError {}

/// A chat-completion LLM. Implemented by real providers and by test fakes.
pub trait ChatProvider {
    fn chat(&self, req: &ChatRequest) -> Result<Completion, ProviderError>;
}
