//! One step of a conversation: at most one model call per request, so a
//! Worker request stays short and Staff see each step as it happens
//! ("ค้นคู่มือ…", "อ่านคู่มือ…"). The page asks for the next step until the
//! model answers in text.
//!
//! A step runs only when the last message is a question or a tool result,
//! and only after it takes the conversation's step counter by
//! compare-and-set ([`store::claim_step`]): a double submit runs it once.

use serde_json::Value as Json;

use super::model::{ChatMessage, ChatModel, ChatRequest, Role, ToolCall};
use super::store::{self, Conversation, NewMessage, Stored};
use super::tools::{self, Library};
use super::{limits, prompt};
use crate::{CurrentStaff, PageState, Result};

/// Model calls per question before the Assistant gives up.
pub(crate) const MAX_STEPS: i64 = 6;
/// Messages of history sent with each call.
const MAX_HISTORY: usize = 12;
/// Tool calls run per step (the rest are answered "not run").
const MAX_CALLS: usize = 4;
/// The answer's limit, in tokens, reasoning included. Workers AI
/// generates about 40 tokens a second (1 Dec 2026), so 800 keeps a step
/// under the native client's 30-second timeout; the prompt asks for short
/// answers.
const MAX_TOKENS: u32 = 800;

/// What a step did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// Nothing to do: answered already, or another request took the step.
    Idle,
    /// Tools ran; the page asks for the next step. What Staff see of each:
    /// the note and the JSON of its table and link.
    Progress(Vec<(String, Option<String>)>),
    /// The model answered (or the Assistant gave up, saying why).
    Answer(String),
}

/// Whether conversation messages `msgs` wait for a step.
pub(crate) fn pending(msgs: &[Stored]) -> bool {
    msgs.last()
        .is_some_and(|m| m.role == "user" || m.role == "tool")
}

/// Runs the next step of `conv` for `staff`.
pub(crate) async fn step(
    s: &PageState,
    staff: &CurrentStaff,
    model: &dyn ChatModel,
    conv: &Conversation,
    page: Option<&str>,
    ctx: &crate::RequestCtx,
) -> Result<Step> {
    let services = &s.services;
    let msgs = store::messages(services, &conv.id).await?;
    if !pending(&msgs) {
        return Ok(Step::Idle);
    }
    let t = |k: &str| s.catalog.t(&staff.locale, k);
    if conv.steps >= MAX_STEPS {
        return give_up(s, conv, t("assistant.gave_up")).await;
    }
    if let Some(stop) = limits::may_call(services, &s.settings()).await? {
        return give_up(s, conv, t(stop.key())).await;
    }
    if !store::claim_step(services, &conv.id, conv.steps).await? {
        return Ok(Step::Idle);
    }
    let lib = Library::for_staff(s.deployment(), staff);
    let data = super::data_tools(s, staff).await;
    let actions = super::actions_for(s, staff).await;
    let today = crate::ui::local_date(s, services.now_ms());
    let cx = prompt::Context {
        org: &s.config.name,
        staff_name: &staff.display_name,
        page,
        today: &today,
        data: !data.is_empty(),
        actions: !actions.is_empty(),
    };
    let mut messages = vec![ChatMessage::new(Role::System, prompt::system(&cx, &lib))];
    messages.extend(history(&msgs));
    let req = ChatRequest::new(messages, tools::specs(&data, &actions), MAX_TOKENS);
    let reply = match model.chat(&req).await {
        Ok(r) => r,
        Err(_) => {
            store::record_call(services, &staff.id, &model.id(), false, (0, 0), 0).await?;
            return give_up(s, conv, t("assistant.failed")).await;
        }
    };
    let tokens = (reply.usage.input_tokens, reply.usage.output_tokens);
    let cost = reply.cost_micro_usd;
    store::record_call(services, &staff.id, &reply.model, true, tokens, cost).await?;
    if reply.tool_calls.is_empty() {
        let text = match reply.text.trim() {
            "" => t("assistant.empty"),
            text => text.to_string(),
        };
        store::append(services, &conv.id, NewMessage::plain("assistant", &text)).await?;
        return Ok(Step::Answer(text));
    }
    let calls: Vec<ToolCall> = reply.tool_calls;
    let calls_json = serde_json::to_string(&calls_json(&calls)).unwrap_or_else(|_| "[]".into());
    let mut m = NewMessage::plain("assistant", &reply.text);
    m.tool_calls = Some(calls_json);
    store::append(services, &conv.id, m).await?;
    let mut notes = Vec::new();
    for (i, call) in calls.iter().enumerate() {
        let offered = data.iter().any(|t| t.name == call.name);
        let action = actions.iter().any(|a| a.name == call.name);
        let out = match (i < MAX_CALLS, offered) {
            (true, _) if action => match super::run::action_call(s, staff, &conv.id, call).await? {
                Some(out) => out,
                None => tools::run(&lib, call),
            },
            (false, _) => tools::Outcome {
                for_model: serde_json::json!({ "error": "too many calls in one step; not run" }),
                note: String::new(),
                display: None,
            },
            (true, true) => match super::run::data_call(s, staff, &conv.id, call, ctx).await? {
                Some(out) => out,
                None => tools::run(&lib, call),
            },
            (true, false) => tools::run(&lib, call),
        };
        let content = out.for_model.to_string();
        let mut m = NewMessage::plain("tool", &content);
        m.tool_call_id = Some(&call.id);
        m.note = (!out.note.is_empty()).then_some(out.note.as_str());
        m.display = out.display.clone();
        store::append(services, &conv.id, m).await?;
        if !out.note.is_empty() || out.display.is_some() {
            notes.push((out.note, out.display));
        }
    }
    Ok(Step::Progress(notes))
}

async fn give_up(s: &PageState, conv: &Conversation, text: String) -> Result<Step> {
    store::append(&s.services, &conv.id, NewMessage::plain("assistant", &text)).await?;
    Ok(Step::Answer(text))
}

fn calls_json(calls: &[ToolCall]) -> Json {
    Json::Array(
        calls
            .iter()
            .map(|c| serde_json::json!({ "id": c.id, "name": c.name, "arguments": c.arguments }))
            .collect(),
    )
}

fn calls_of(json: &str) -> Vec<ToolCall> {
    let parsed: Json = serde_json::from_str(json).unwrap_or(Json::Null);
    parsed
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    let id = c.get("id")?.as_str()?;
                    let name = c.get("name")?.as_str()?;
                    let args = c.get("arguments").cloned().unwrap_or(Json::Null);
                    Some(ToolCall::new(id, name, args))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The last [`MAX_HISTORY`] messages as the model reads them, starting at
/// a question (a tool result without its call would be refused).
fn history(msgs: &[Stored]) -> Vec<ChatMessage> {
    let from = msgs.len().saturating_sub(MAX_HISTORY);
    let tail = &msgs[from..];
    let start = tail.iter().position(|m| m.role == "user").unwrap_or(0);
    tail[start..]
        .iter()
        .map(|m| match m.role.as_str() {
            "user" => ChatMessage::new(Role::User, m.content.clone()),
            "tool" => ChatMessage::tool_result(
                m.tool_call_id.clone().unwrap_or_default(),
                m.content.clone(),
            ),
            _ => match &m.tool_calls {
                Some(j) => ChatMessage::calls(m.content.clone(), calls_of(j)),
                None => ChatMessage::new(Role::Assistant, m.content.clone()),
            },
        })
        .collect()
}
