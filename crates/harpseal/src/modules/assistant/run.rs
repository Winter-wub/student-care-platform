//! Runs one data tool call (phase P2): the Permission check again, the
//! [`ToolContext`] with this conversation's pseudonyms, the handler, the
//! limit on what the model reads, the new pseudonyms kept, and the
//! `assistant.read` audit row.

use std::sync::Mutex;

use serde_json::json;

use super::action::{MAX_CHANGES, Prepared};
use super::data::{Aliases, MAX_MODEL_CHARS, ToolContext};
use super::model::ToolCall;
use super::tools::Outcome;
use super::{PSEUDONYMS_KEY, proposals, store};
use crate::audit::{self, Actor, Target};
use crate::{CurrentStaff, PageState, RequestCtx, Result, SettingValue};

/// Runs `call` of conversation `conv` for `staff`; `None` when no data
/// tool has that name.
pub(crate) async fn data_call(
    s: &PageState,
    staff: &CurrentStaff,
    conv: &str,
    call: &ToolCall,
    ctx: &RequestCtx,
) -> Result<Option<Outcome>> {
    let t = |k: &str| s.catalog.t(&staff.locale, k);
    let parts = s.deployment().assistant_parts();
    let Some((_, tool)) = parts.tools.iter().find(|(_, t)| t.name == call.name) else {
        return Ok(None);
    };
    if !staff.can(tool.permission) {
        return Ok(Some(Outcome {
            for_model: json!({ "error": "this Staff member may not use this tool" }),
            note: t("assistant.data.denied"),
            display: None,
        }));
    }
    let cx = context(s, staff, conv).await?;
    let args = resolve(&call.arguments, &cx);
    let out = match tool.handler.call(&cx, &args).await {
        Ok(out) => out,
        Err(_) => {
            return Ok(Some(Outcome {
                for_model: json!({ "error": "the tool failed; say so and stop" }),
                note: t("assistant.data.failed"),
                display: None,
            }));
        }
    };
    let added = cx
        .aliases
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .added;
    store::add_aliases(&s.services, conv, &added).await?;
    let after = json!({ "arguments": call.arguments, "rows": out.rows, "conversation": conv });
    let target = Target::new("assistant_tool", tool.name);
    let actor = Actor::Staff(staff.id.clone());
    audit::record(
        &s.services,
        &actor,
        "assistant.read",
        Some(&target),
        None,
        Some(after),
        ctx,
    )
    .await?;
    let for_model = match out.for_model.to_string().chars().count() > MAX_MODEL_CHARS {
        true => json!({ "error": "too much data for one answer; ask with narrower filters" }),
        false => out.for_model,
    };
    let display = (out.table.is_some() || out.link.is_some()).then(|| {
        json!({ "table": out.table, "link": out.link.map(|(l, h)| json!([l, h])) }).to_string()
    });
    Ok(Some(Outcome {
        for_model,
        note: out.note,
        display,
    }))
}

/// The context a handler gets, with conversation `conv`'s pseudonyms.
async fn context(s: &PageState, staff: &CurrentStaff, conv: &str) -> Result<ToolContext> {
    let settings = s.settings();
    let pseudonymize = !matches!(
        settings.get(PSEUDONYMS_KEY).await,
        Ok(SettingValue::Bool(false))
    );
    Ok(ToolContext {
        services: s.services.clone(),
        config: s.config.clone(),
        settings,
        staff_id: staff.id.clone(),
        permissions: staff.permissions().to_vec(),
        pseudonymize,
        aliases: Mutex::new(Aliases {
            known: store::aliases(&s.services, conv).await?,
            added: Vec::new(),
        }),
    })
}

/// Runs action `call`'s `prepare` and stores the proposal for Staff to
/// confirm; `None` when no action has that name. Nothing is changed here.
pub(crate) async fn action_call(
    s: &PageState,
    staff: &CurrentStaff,
    conv: &str,
    call: &ToolCall,
) -> Result<Option<Outcome>> {
    let t = |k: &str| s.catalog.t(&staff.locale, k);
    let parts = s.deployment().assistant_parts();
    let Some((_, action)) = parts.actions.iter().find(|(_, a)| a.name == call.name) else {
        return Ok(None);
    };
    let refuse = |why: &str, note: String| Outcome {
        for_model: json!({ "error": why }),
        note,
        display: None,
    };
    if !staff.can(action.permission) {
        let why = "this Staff member may not do this";
        return Ok(Some(refuse(why, t("assistant.data.denied"))));
    }
    let cx = context(s, staff, conv).await?;
    let args = resolve(&call.arguments, &cx);
    let prepared = match action.handler.prepare(&cx, &args).await {
        Ok(p) => p,
        Err(_) => {
            let why = "preparing the change failed; say so and stop";
            return Ok(Some(refuse(why, t("assistant.data.failed"))));
        }
    };
    let added = cx
        .aliases
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .added;
    store::add_aliases(&s.services, conv, &added).await?;
    let p = match prepared {
        Prepared::Refused(why) => return Ok(Some(refuse(&why, "เสนอรายการไม่ได้".into()))),
        Prepared::Ready(p) => p,
    };
    if p.changes.len() > MAX_CHANGES {
        let why = "too many changes at once; tell the Staff member to use the bulk page";
        return Ok(Some(refuse(why, "เสนอรายการไม่ได้".into())));
    }
    let id = proposals::create(&s.services, conv, &staff.id, action.name, &p).await?;
    Ok(Some(Outcome {
        for_model: json!({
            "proposal": id,
            "status": "shown to the Staff member as a card to confirm; nothing has changed yet",
            "details": p.for_model,
        }),
        note: format!("เสนอให้ยืนยัน: {}", p.title),
        display: Some(json!({ "proposal": id }).to_string()),
    }))
}

/// `args` with every string that is exactly one of the conversation's
/// pseudonyms (`"S3"`) replaced by that Student's id: the model names
/// Students by pseudonym, the handlers look them up by id.
fn resolve(args: &serde_json::Value, cx: &ToolContext) -> serde_json::Value {
    use serde_json::Value as Json;
    let a = cx.aliases.lock().unwrap_or_else(|e| e.into_inner());
    let known = &a.known;
    fn walk(v: &Json, known: &[(String, String, String)]) -> Json {
        match v {
            Json::String(s) => match known.iter().find(|(alias, _, _)| alias == s.trim()) {
                Some((_, code, _)) => Json::String(code.clone()),
                None => v.clone(),
            },
            Json::Array(items) => Json::Array(items.iter().map(|i| walk(i, known)).collect()),
            Json::Object(m) => {
                Json::Object(m.iter().map(|(k, x)| (k.clone(), walk(x, known))).collect())
            }
            other => other.clone(),
        }
    }
    walk(args, known)
}
