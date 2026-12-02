//! [`WorkersAi`]: Cloudflare Workers AI through its OpenAI-compatible
//! REST endpoint (`POST {base}/accounts/{account}/ai/v1/chat/completions`,
//! `Authorization: Bearer {token}`), over the [`HttpClient`] port, so the
//! same code runs on a Worker (`fetch`) and natively (dev, tests, demos).
//!
//! The answer is read leniently: the OpenAI shape (`choices[0].message`
//! with `content` and `tool_calls[].function.{name, arguments}`, the
//! arguments a JSON string or an object), wrapped in Cloudflare's
//! `{"result": …}` envelope or not, and the native Workers AI shape
//! (`response`, `tool_calls[].{name, arguments}`). Token counts come from
//! `usage.prompt_tokens` / `completion_tokens`.
//!
//! When the main model fails (an error status, a body that is not an
//! answer, a transport error), the fallback model gets the same request
//! once.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value as Json, json};

use super::model::{ChatMessage, ChatModel, ChatReply, ChatRequest, Price, Role, ToolCall, Usage};
use crate::ports::HttpClient;
use crate::{Error, Result};

/// Cloudflare's API base.
pub const CLOUDFLARE_API: &str = "https://api.cloudflare.com/client/v4";
/// The default model: Gemma 4 26B (function calling, 256K context,
/// multilingual).
pub const DEFAULT_MODEL: &str = "@cf/google/gemma-4-26b-a4b-it";
/// The default fallback: GLM-4.7-Flash (function calling, 131K context,
/// "100+ languages").
pub const DEFAULT_FALLBACK: &str = "@cf/zai-org/glm-4.7-flash";

/// Workers AI prices (developers.cloudflare.com, 1 Dec 2026), micro-USD
/// per million tokens. A model not listed is priced at [`UNKNOWN_PRICE`].
const PRICES: &[(&str, Price)] = &[
    (
        "@cf/google/gemma-4-26b-a4b-it",
        Price::new(100_000, 300_000),
    ),
    ("@cf/zai-org/glm-4.7-flash", Price::new(60_500, 400_000)),
    ("@cf/openai/gpt-oss-120b", Price::new(350_000, 750_000)),
    ("@cf/openai/gpt-oss-20b", Price::new(200_000, 300_000)),
    (
        "@cf/meta/llama-4-scout-17b-16e-instruct",
        Price::new(270_000, 850_000),
    ),
    (
        "@cf/mistralai/mistral-small-3.1-24b-instruct",
        Price::new(351_000, 555_000),
    ),
];
/// The price assumed for a model the price list does not have: high, so the
/// monthly cap errs on the safe side.
pub const UNKNOWN_PRICE: Price = Price::new(1_500_000, 5_000_000);

/// The price of Workers AI model `id`.
pub fn price_of(id: &str) -> Price {
    PRICES
        .iter()
        .find(|(m, _)| *m == id)
        .map_or(UNKNOWN_PRICE, |(_, p)| *p)
}

/// Longest provider error body kept in an [`Error::Platform`].
const MAX_ERROR_BODY: usize = 300;

/// A [`ChatModel`] on Cloudflare Workers AI.
pub struct WorkersAi {
    http: Arc<dyn HttpClient>,
    account_id: String,
    token: String,
    model: String,
    fallback: Option<String>,
    base: String,
}

impl core::fmt::Debug for WorkersAi {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WorkersAi")
            .field("account_id", &self.account_id)
            .field("token", &"<redacted>")
            .field("model", &self.model)
            .field("fallback", &self.fallback)
            .finish()
    }
}

impl WorkersAi {
    /// [`DEFAULT_MODEL`] with [`DEFAULT_FALLBACK`] on account `account_id`,
    /// authorised by API `token` (Workers AI Read and Edit; a secret,
    /// never from TOML).
    pub fn new(
        http: Arc<dyn HttpClient>,
        account_id: impl Into<String>,
        token: impl Into<String>,
    ) -> Self {
        Self {
            http,
            account_id: account_id.into(),
            token: token.into(),
            model: DEFAULT_MODEL.into(),
            fallback: Some(DEFAULT_FALLBACK.into()),
            base: CLOUDFLARE_API.into(),
        }
    }

    /// Another main model (an empty id keeps the current one).
    pub fn model(mut self, id: impl Into<String>) -> Self {
        let id = id.into();
        if !id.trim().is_empty() {
            self.model = id.trim().to_string();
        }
        self
    }

    /// Another fallback model; `None` (or an empty id) turns it off.
    pub fn fallback(mut self, id: Option<String>) -> Self {
        self.fallback = id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        self
    }

    /// Another API base (a mock server in tests).
    pub fn with_base(mut self, base: impl Into<String>) -> Self {
        self.base = base.into().trim_end_matches('/').to_string();
        self
    }

    fn endpoint(&self) -> String {
        format!(
            "{}/accounts/{}/ai/v1/chat/completions",
            self.base, self.account_id
        )
    }

    async fn call(&self, model: &str, req: &ChatRequest) -> Result<ChatReply> {
        let body = serde_json::to_vec(&request_body(model, req))
            .map_err(|e| Error::Platform(format!("workers ai request: {e}")))?;
        let http_req = http::Request::post(self.endpoint())
            .header("authorization", format!("Bearer {}", self.token))
            .header("content-type", "application/json")
            .body(body)
            .map_err(|e| Error::Platform(format!("workers ai request: {e}")))?;
        let resp = self.http.send(http_req).await?;
        let status = resp.status();
        let text = String::from_utf8_lossy(resp.body()).into_owned();
        if !status.is_success() {
            let cut: String = text.chars().take(MAX_ERROR_BODY).collect();
            return Err(Error::Platform(format!(
                "workers ai {model}: {status}: {cut}"
            )));
        }
        let json: Json = serde_json::from_str(&text)
            .map_err(|_| Error::Platform(format!("workers ai {model}: not JSON")))?;
        let reply = parse_reply(model, &json)?;
        // A model that spent the whole answer thinking returns nothing to
        // show: a failure, so the fallback gets the request.
        if reply.text.is_empty() && reply.tool_calls.is_empty() {
            return Err(Error::Platform(format!("workers ai {model}: empty answer")));
        }
        Ok(reply)
    }
}

#[async_trait]
impl ChatModel for WorkersAi {
    fn id(&self) -> String {
        self.model.clone()
    }

    async fn chat(&self, req: &ChatRequest) -> Result<ChatReply> {
        match self.call(&self.model, req).await {
            Ok(r) => Ok(r),
            Err(first) => match &self.fallback {
                Some(f) if *f != self.model => self
                    .call(f, req)
                    .await
                    .map_err(|second| Error::Platform(format!("{first}; fallback: {second}"))),
                _ => Err(first),
            },
        }
    }
}

/// The Chat Completions body.
pub(crate) fn request_body(model: &str, req: &ChatRequest) -> Json {
    let messages: Vec<Json> = req.messages.iter().map(message_json).collect();
    let mut body = json!({
        "model": model,
        "messages": messages,
        "max_tokens": req.max_tokens,
        "temperature": 0.2,
    });
    if !req.tools.is_empty() {
        let tools: Vec<Json> = req
            .tools
            .iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "function": {
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.parameters,
                    }
                })
            })
            .collect();
        body["tools"] = Json::Array(tools);
        body["tool_choice"] = json!("auto");
    }
    body
}

fn message_json(m: &ChatMessage) -> Json {
    let mut out = json!({ "role": m.role.as_str(), "content": m.content });
    if m.role == Role::Assistant && !m.tool_calls.is_empty() {
        let calls: Vec<Json> = m
            .tool_calls
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "type": "function",
                    "function": { "name": c.name, "arguments": c.arguments.to_string() },
                })
            })
            .collect();
        out["tool_calls"] = Json::Array(calls);
    }
    if let Some(id) = &m.tool_call_id {
        out["tool_call_id"] = json!(id);
    }
    out
}

/// Reads an answer in any of the shapes the module docs list.
pub(crate) fn parse_reply(model: &str, json: &Json) -> Result<ChatReply> {
    let root = match json.get("result") {
        Some(r) if r.is_object() => r,
        _ => json,
    };
    let message = root
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"));
    let (text, raw_calls) = match message {
        Some(m) => (m.get("content"), m.get("tool_calls")),
        None => (root.get("response"), root.get("tool_calls")),
    };
    if text.is_none() && raw_calls.is_none() {
        return Err(Error::Platform(format!("workers ai {model}: no answer")));
    }
    let text = text.and_then(Json::as_str).unwrap_or("").trim().to_string();
    let tool_calls = raw_calls
        .and_then(Json::as_array)
        .map(|calls| {
            calls
                .iter()
                .enumerate()
                .filter_map(|(i, c)| call_of(i, c))
                .collect()
        })
        .unwrap_or_default();
    let usage = root.get("usage").or_else(|| json.get("usage"));
    let n = |k: &str| {
        usage
            .and_then(|u| u.get(k))
            .and_then(Json::as_u64)
            .unwrap_or(0)
    };
    let usage = Usage::new(n("prompt_tokens"), n("completion_tokens"));
    Ok(ChatReply::new(
        model,
        text,
        tool_calls,
        usage,
        price_of(model),
    ))
}

fn call_of(i: usize, c: &Json) -> Option<ToolCall> {
    let f = c.get("function").unwrap_or(c);
    let name = f.get("name")?.as_str()?.trim();
    if name.is_empty() {
        return None;
    }
    let arguments = match f.get("arguments") {
        Some(Json::String(s)) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
        Some(v @ Json::Object(_)) => v.clone(),
        _ => json!({}),
    };
    let id = c
        .get("id")
        .and_then(Json::as_str)
        .filter(|s| !s.is_empty())
        .map_or_else(|| format!("call_{i}"), str::to_string);
    Some(ToolCall::new(id, name, arguments))
}

#[cfg(test)]
#[path = "workers_ai_tests.rs"]
mod tests;
