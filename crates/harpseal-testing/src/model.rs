//! [`ScriptedModel`]: a [`ChatModel`] that answers from a script, for
//! tests of the Assistant. Nothing leaves the process.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use harpseal::modules::assistant::{ChatModel, ChatReply, ChatRequest, Price, ToolCall, Usage};
use harpseal::{Error, Result};
use serde_json::Value as Json;

/// The id it reports.
pub const SCRIPTED_MODEL: &str = "scripted";
/// Tokens every scripted answer reports using.
pub const SCRIPTED_USAGE: (u64, u64) = (1_000, 100);
/// Its price: Workers AI's Gemma 4 26B (micro-USD per million tokens).
pub const SCRIPTED_PRICE: Price = Price::new(100_000, 300_000);

#[derive(Default)]
struct State {
    answers: VecDeque<core::result::Result<(String, Vec<ToolCall>), String>>,
    requests: Vec<ChatRequest>,
}

/// Answers each request with the next scripted answer, in order; an empty
/// script is an error. Clones share the script.
#[derive(Clone, Default)]
pub struct ScriptedModel(Arc<Mutex<State>>);

fn lock(m: &Mutex<State>) -> MutexGuard<'_, State> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl ScriptedModel {
    /// An empty script.
    pub fn new() -> Self {
        Self::default()
    }

    /// Next, answer `text`.
    pub fn text(&self, text: &str) -> &Self {
        lock(&self.0)
            .answers
            .push_back(Ok((text.into(), Vec::new())));
        self
    }

    /// Next, call `name` with `arguments`.
    pub fn tool(&self, name: &str, arguments: Json) -> &Self {
        let n = lock(&self.0).answers.len();
        let call = ToolCall::new(format!("call_{n}"), name, arguments);
        lock(&self.0)
            .answers
            .push_back(Ok((String::new(), vec![call])));
        self
    }

    /// Next, fail as an unreachable provider would.
    pub fn fail(&self) -> &Self {
        lock(&self.0)
            .answers
            .push_back(Err("scripted failure".into()));
        self
    }

    /// Every request so far.
    pub fn requests(&self) -> Vec<ChatRequest> {
        lock(&self.0).requests.clone()
    }

    /// Answers not used yet.
    pub fn left(&self) -> usize {
        lock(&self.0).answers.len()
    }
}

#[async_trait]
impl ChatModel for ScriptedModel {
    fn id(&self) -> String {
        SCRIPTED_MODEL.into()
    }

    async fn chat(&self, req: &ChatRequest) -> Result<ChatReply> {
        let mut s = lock(&self.0);
        s.requests.push(req.clone());
        let usage = Usage::new(SCRIPTED_USAGE.0, SCRIPTED_USAGE.1);
        match s.answers.pop_front() {
            Some(Ok((text, calls))) => Ok(ChatReply::new(
                SCRIPTED_MODEL,
                text,
                calls,
                usage,
                SCRIPTED_PRICE,
            )),
            Some(Err(e)) => Err(Error::Platform(e)),
            None => Err(Error::Platform("the script is empty".into())),
        }
    }
}
