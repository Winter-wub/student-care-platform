//! The model port: one chat completion with tools. [`super::WorkersAi`]
//! is the Core's implementation (Cloudflare Workers AI over the
//! [`crate::HttpClient`] port); tests script answers with
//! `harpseal_testing::ScriptedModel`. Another provider is another
//! implementation of [`ChatModel`]; nothing else in the Assistant names
//! one.

use async_trait::async_trait;
use serde_json::Value as Json;

use crate::Result;

/// Who wrote a message of the conversation sent to the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Role {
    /// The Assistant's instructions.
    System,
    /// The Staff member.
    User,
    /// The model.
    Assistant,
    /// The result of a tool the model called.
    Tool,
}

impl Role {
    /// The wire name (`system`, `user`, `assistant`, `tool`).
    pub fn as_str(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::Tool => "tool",
        }
    }
}

/// One tool call the model asked for.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ToolCall {
    /// The id the result must carry back (made up when the model gave none).
    pub id: String,
    /// The tool's name.
    pub name: String,
    /// The arguments, a JSON object (`{}` when the model sent none or
    /// sent text that is not JSON).
    pub arguments: Json,
}

impl ToolCall {
    /// A call of `name` with `arguments`.
    pub fn new(id: impl Into<String>, name: impl Into<String>, arguments: Json) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            arguments,
        }
    }
}

/// One message of the conversation.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ChatMessage {
    /// Who wrote it.
    pub role: Role,
    /// Its text (a tool result is JSON text).
    pub content: String,
    /// The tools an [`Role::Assistant`] message called.
    pub tool_calls: Vec<ToolCall>,
    /// The call a [`Role::Tool`] message answers.
    pub tool_call_id: Option<String>,
}

impl ChatMessage {
    /// A message of `role` with `content` and nothing else.
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
        }
    }

    /// An assistant message that called `calls`.
    pub fn calls(content: impl Into<String>, calls: Vec<ToolCall>) -> Self {
        Self {
            tool_calls: calls,
            ..Self::new(Role::Assistant, content)
        }
    }

    /// The result of call `id`.
    pub fn tool_result(id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            tool_call_id: Some(id.into()),
            ..Self::new(Role::Tool, content)
        }
    }
}

/// A tool the model may call: a name, what it does, and its arguments as
/// a JSON Schema object.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ToolSpec {
    /// `a-z`, `0-9` and `_`.
    pub name: String,
    /// What it does and when to call it (English: the model reads it).
    pub description: String,
    /// JSON Schema of the arguments (`"type": "object"`).
    pub parameters: Json,
}

impl ToolSpec {
    /// A tool spec.
    pub fn new(name: impl Into<String>, description: impl Into<String>, parameters: Json) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            parameters,
        }
    }
}

/// One request: the conversation, the tools offered and the most tokens
/// the answer may take.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ChatRequest {
    /// System message first, then the conversation.
    pub messages: Vec<ChatMessage>,
    /// The tools offered (maybe none).
    pub tools: Vec<ToolSpec>,
    /// The answer's limit in tokens.
    pub max_tokens: u32,
}

impl ChatRequest {
    /// A request.
    pub fn new(messages: Vec<ChatMessage>, tools: Vec<ToolSpec>, max_tokens: u32) -> Self {
        Self {
            messages,
            tools,
            max_tokens,
        }
    }
}

/// Tokens one call used, as the provider counted them (0 when it did not
/// say).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Usage {
    /// Prompt tokens.
    pub input_tokens: u64,
    /// Completion tokens.
    pub output_tokens: u64,
}

impl Usage {
    /// A usage.
    pub fn new(input_tokens: u64, output_tokens: u64) -> Self {
        Self {
            input_tokens,
            output_tokens,
        }
    }
}

/// The price of a model in micro-US-dollars per million tokens (so
/// `$0.10 / M` is `100_000`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Price {
    /// Per million prompt tokens.
    pub input: u64,
    /// Per million completion tokens.
    pub output: u64,
}

impl Price {
    /// A price.
    pub const fn new(input: u64, output: u64) -> Self {
        Self { input, output }
    }

    /// What `usage` cost, in micro-US-dollars, rounded up.
    pub fn cost(&self, usage: Usage) -> u64 {
        let micro = |tokens: u64, per_m: u64| tokens.saturating_mul(per_m).div_ceil(1_000_000);
        micro(usage.input_tokens, self.input)
            .saturating_add(micro(usage.output_tokens, self.output))
    }
}

/// What the model answered.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ChatReply {
    /// The model that answered (the fallback's id when it took over).
    pub model: String,
    /// The answer's text (may be empty when it only called tools).
    pub text: String,
    /// The tools it called, in order.
    pub tool_calls: Vec<ToolCall>,
    /// Tokens used.
    pub usage: Usage,
    /// What the call cost, in micro-US-dollars.
    pub cost_micro_usd: u64,
}

impl ChatReply {
    /// A reply of `model` with `text` and `tool_calls`; `usage` priced at
    /// `price`.
    pub fn new(
        model: impl Into<String>,
        text: impl Into<String>,
        tool_calls: Vec<ToolCall>,
        usage: Usage,
        price: Price,
    ) -> Self {
        Self {
            model: model.into(),
            text: text.into(),
            tool_calls,
            usage,
            cost_micro_usd: price.cost(usage),
        }
    }
}

/// A chat model with tool calling.
#[async_trait]
pub trait ChatModel: Send + Sync + 'static {
    /// The model's id, for the usage page and the audit.
    fn id(&self) -> String;
    /// One completion. A provider failure is an [`crate::Error::Platform`]
    /// that never carries a secret.
    async fn chat(&self, req: &ChatRequest) -> Result<ChatReply>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_rounds_up_per_part() {
        let p = Price::new(100_000, 300_000);
        assert_eq!(p.cost(Usage::new(24_000, 1_500)), 2_400 + 450);
        assert_eq!(p.cost(Usage::new(1, 1)), 2);
        assert_eq!(p.cost(Usage::default()), 0);
    }
}
