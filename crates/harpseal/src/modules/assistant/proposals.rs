//! Proposals (phase P3): storing what an action's `prepare` returned,
//! drawing its card, and "ยืนยัน" / "ยกเลิก"
//! (`POST /admin/assistant/proposals/{id}/{confirm|cancel}`).

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use maud::{Markup, html};
use serde_json::{Value as Json, json};

use super::action::{Applied, ApplyContext, Change, MAX_CHANGES, PROPOSAL_TTL_MS, Proposal};
use super::store::{self, NewMessage};
use super::{ACTIONS_KEY, PAGE};
use crate::port_types::{Statement, Value};
use crate::{Actor, AppState, CurrentStaff, Error, RequestCtx, Result, Services, SettingValue};

/// A stored proposal.
#[derive(Debug, Clone)]
pub(crate) struct Stored {
    pub(crate) id: String,
    pub(crate) conversation: String,
    pub(crate) staff: String,
    pub(crate) action: String,
    pub(crate) card: Json,
    pub(crate) payload: Json,
    pub(crate) status: String,
    pub(crate) result: Option<Json>,
    pub(crate) expires_at: i64,
}

/// Stores `p` as a pending proposal of `staff` in conversation `conv`;
/// returns its id. Refused (Invalid) with more than [`MAX_CHANGES`].
pub(crate) async fn create(
    s: &Services,
    conv: &str,
    staff: &str,
    action: &str,
    p: &Proposal,
) -> Result<String> {
    if p.changes.len() > MAX_CHANGES {
        return Err(Error::Invalid(format!("more than {MAX_CHANGES} changes")));
    }
    let id = s.new_id()?;
    let now = s.now_ms();
    let card = json!({ "title": p.title, "changes": p.changes, "note": p.note });
    let q = Statement::new(
        "INSERT INTO assistant_proposal (id, conversation_id, staff_id, action, card, payload, \
         status, created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?, 'pending', ?, ?)",
    )
    .bind(id.as_str())
    .bind(conv)
    .bind(staff)
    .bind(action)
    .bind(card.to_string())
    .bind(p.payload.to_string())
    .bind(now)
    .bind(now + PROPOSAL_TTL_MS);
    s.db.execute(q).await?;
    Ok(id)
}

/// Proposal `id`.
pub(crate) async fn load(s: &Services, id: &str) -> Result<Option<Stored>> {
    let q = Statement::new(
        "SELECT id, conversation_id, staff_id, action, card, payload, status, result, expires_at \
         FROM assistant_proposal WHERE id = ?",
    )
    .bind(id);
    let r = s.db.query(q).await?;
    if r.is_empty() {
        return Ok(None);
    }
    let t = |c: &str| {
        r.get(0, c)
            .and_then(Value::as_text)
            .unwrap_or("")
            .to_string()
    };
    let j = |c: &str| serde_json::from_str(&t(c)).unwrap_or(Json::Null);
    Ok(Some(Stored {
        id: t("id"),
        conversation: t("conversation_id"),
        staff: t("staff_id"),
        action: t("action"),
        card: j("card"),
        payload: j("payload"),
        status: t("status"),
        result: r
            .get(0, "result")
            .and_then(Value::as_text)
            .and_then(|v| serde_json::from_str(v).ok()),
        expires_at: r.get(0, "expires_at").and_then(Value::as_i64).unwrap_or(0),
    }))
}

/// Moves `id` from pending to `status` (compare-and-set); false when
/// someone decided first.
async fn decide(s: &Services, id: &str, status: &str, result: Option<Json>) -> Result<bool> {
    let q = Statement::new(
        "UPDATE assistant_proposal SET status = ?, result = ?, decided_at = ? \
         WHERE id = ? AND status = 'pending'",
    )
    .bind(status)
    .bind(result.map(|r| r.to_string()))
    .bind(s.now_ms())
    .bind(id);
    Ok(s.db.execute(q).await?.rows_affected == 1)
}

/// The card of proposal `p` as of `now`, buttons while it waits.
pub(crate) fn card(p: &Stored, now: i64, aliases: &super::view::Aliases, csrf: &str) -> Markup {
    let put_back = |t: &str| super::view::unalias(t, aliases);
    let title = put_back(p.card["title"].as_str().unwrap_or(""));
    let note = p.card["note"].as_str().unwrap_or("");
    let changes: Vec<Change> =
        serde_json::from_value(p.card["changes"].clone()).unwrap_or_default();
    let waiting = p.status == "pending" && now < p.expires_at;
    let status = match p.status.as_str() {
        "done" => "ยืนยันแล้ว",
        "failed" => "ทำไม่สำเร็จ",
        "cancelled" => "ยกเลิกแล้ว",
        _ if !waiting => "หมดเวลายืนยัน ขอใหม่ได้",
        _ => "รอคุณยืนยัน ยังไม่มีอะไรเปลี่ยน",
    };
    let message = p
        .result
        .as_ref()
        .and_then(|r| r["message"].as_str())
        .unwrap_or("");
    let link = p.result.as_ref().and_then(|r| {
        Some((
            r["link"][0].as_str()?.to_string(),
            r["link"][1].as_str()?.to_string(),
        ))
    });
    let base = format!("{PAGE}/proposals/{}", p.id);
    html! {
        div class="card as-proposal" id=(format!("proposal-{}", p.id)) {
            h3 { (title) }
            table class="rows" {
                thead { tr { th scope="col" { "รายการ" } th scope="col" { "ตอนนี้" } th scope="col" { "จะเป็น" } } }
                tbody {
                    @for c in &changes {
                        tr { td data-label="รายการ" { (put_back(&c.what)) } td data-label="ตอนนี้" { (put_back(&c.before)) } td data-label="จะเป็น" { (put_back(&c.after)) } }
                    }
                }
            }
            @if !note.is_empty() { p class="muted" { (note) } }
            p class="as-proposal-status" role="status" { strong { (status) } }
            @if !message.is_empty() { p { (message) } }
            @if let Some((label, href)) = link { p { a href=(href) { (label) } } }
            @if waiting {
                div class="as-actions" {
                    form method="post" action=(format!("{base}/confirm"))
                        hx-post=(format!("{base}/confirm")) hx-target=(format!("#proposal-{}", p.id)) hx-swap="outerHTML" {
                        (super::view::csrf_field(csrf))
                        button type="submit" { "ยืนยัน" }
                    }
                    form method="post" action=(format!("{base}/cancel"))
                        hx-post=(format!("{base}/cancel")) hx-target=(format!("#proposal-{}", p.id)) hx-swap="outerHTML" {
                        (super::view::csrf_field(csrf))
                        button type="submit" class="secondary" { "ยกเลิก" }
                    }
                }
            }
        }
    }
}

/// [`respond`] with the conversation's pseudonyms.
async fn reply(s: &Services, headers: &HeaderMap, p: &Stored, now: i64, csrf: &str) -> Response {
    let aliases = store::aliases(s, &p.conversation).await.unwrap_or_default();
    respond(headers, p, now, &aliases, csrf)
}

fn respond(
    headers: &HeaderMap,
    p: &Stored,
    now: i64,
    aliases: &super::view::Aliases,
    csrf: &str,
) -> Response {
    match headers.contains_key("hx-request") {
        true => (
            StatusCode::OK,
            Html(card(p, now, aliases, csrf).into_string()),
        )
            .into_response(),
        false => crate::auth::redirect(
            &HeaderMap::new(),
            &format!("{PAGE}?c={}", p.conversation),
            None,
        ),
    }
}

/// `POST /admin/assistant/proposals/{id}/cancel`.
pub(super) async fn cancel(
    State(s): State<AppState>,
    staff: CurrentStaff,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let run = async {
        let Some(p) = load(&s.services, &id)
            .await?
            .filter(|p| p.staff == staff.id)
        else {
            return Ok(None);
        };
        decide(&s.services, &id, "cancelled", None).await?;
        let note = format!("ยกเลิก: {}", p.card["title"].as_str().unwrap_or(""));
        store::append(
            &s.services,
            &p.conversation,
            NewMessage::plain("assistant", &note),
        )
        .await?;
        load(&s.services, &id).await
    };
    match run.await {
        Ok(Some(p)) => {
            reply(
                &s.services,
                &headers,
                &p,
                s.services.now_ms(),
                staff.csrf_token(),
            )
            .await
        }
        Ok(None) => (StatusCode::NOT_FOUND, Html(String::new())).into_response(),
        Err(e) => crate::ui::service_error(&s, &staff, &e),
    }
}

/// `POST /admin/assistant/proposals/{id}/confirm`: only the Staff member
/// it was proposed to, while it waits, with the actions on and the
/// action's Permission still held.
pub(super) async fn confirm(
    State(s): State<AppState>,
    staff: CurrentStaff,
    ctx: RequestCtx,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let services = &s.services;
    let p = match load(services, &id).await {
        Ok(Some(p)) if p.staff == staff.id => p,
        Ok(_) => return (StatusCode::NOT_FOUND, Html(String::new())).into_response(),
        Err(e) => return crate::ui::service_error(&s, &staff, &e),
    };
    let now = services.now_ms();
    let on = matches!(
        s.settings().get(ACTIONS_KEY).await,
        Ok(SettingValue::Bool(true))
    );
    let parts = s.deployment().assistant_parts();
    let action = parts
        .actions
        .iter()
        .map(|(_, a)| a)
        .find(|a| a.name == p.action);
    let refusal = match action {
        _ if p.status != "pending" || now >= p.expires_at => Some(None),
        _ if !on => Some(Some("ผู้ดูแลระบบปิดการสั่งงานผ่านผู้ช่วย AI อยู่")),
        None => Some(Some("ระบบไม่มีคำสั่งนี้แล้ว")),
        Some(a) if !staff.can(a.permission) => Some(Some("คุณไม่มีสิทธิ์ทำรายการนี้แล้ว")),
        Some(_) => None,
    };
    if let Some(reason) = refusal {
        if let Some(reason) = reason {
            let _ = decide(services, &id, "failed", Some(json!({ "message": reason }))).await;
        }
        let p = load(services, &id).await.ok().flatten().unwrap_or(p);
        return reply(services, &headers, &p, now, staff.csrf_token()).await;
    }
    let action = action.expect("checked above");
    // Claim it first: a double click applies once.
    match decide(services, &id, "done", None).await {
        Ok(true) => {}
        Ok(false) => {
            let p = load(services, &id).await.ok().flatten().unwrap_or(p);
            return reply(services, &headers, &p, now, staff.csrf_token()).await;
        }
        Err(e) => return crate::ui::service_error(&s, &staff, &e),
    }
    let apply = ApplyContext {
        deployment: s.deployment(),
        actor: Actor::Staff(staff.id.clone()),
        ctx: ctx.via_assistant(&id),
    };
    let (status, result) = match action.handler.apply(&apply, &p.payload).await {
        Ok(Applied { message, link }) => (
            "done",
            json!({ "message": message, "link": link.map(|(l, h)| json!([l, h])) }),
        ),
        Err(e) => {
            let message = match e.root() {
                Error::Conflict(_) => "ข้อมูลเปลี่ยนไปแล้วตั้งแต่ตอนเสนอ ไม่ได้ทำรายการ ขอใหม่ได้",
                Error::Forbidden { .. } => "คุณไม่มีสิทธิ์ทำรายการนี้",
                _ => "ทำรายการไม่สำเร็จ ไม่มีอะไรเปลี่ยน",
            };
            ("failed", json!({ "message": message }))
        }
    };
    let message = result["message"].as_str().unwrap_or("").to_string();
    let q = Statement::new("UPDATE assistant_proposal SET status = ?, result = ? WHERE id = ?")
        .bind(status)
        .bind(result.to_string())
        .bind(id.as_str());
    let saved = async {
        services.db.execute(q).await?;
        let note = format!("{}: {message}", p.card["title"].as_str().unwrap_or(""));
        store::append(
            services,
            &p.conversation,
            NewMessage::plain("assistant", &note),
        )
        .await
    };
    if let Err(e) = saved.await {
        return crate::ui::service_error(&s, &staff, &e);
    }
    let p = load(services, &id).await.ok().flatten().unwrap_or(p);
    reply(
        services,
        &headers,
        &p,
        services.now_ms(),
        staff.csrf_token(),
    )
    .await
}

/// Every proposal of conversation `conv`.
pub(crate) async fn for_conversation(s: &Services, conv: &str) -> Result<Vec<Stored>> {
    let q =
        Statement::new("SELECT id FROM assistant_proposal WHERE conversation_id = ?").bind(conv);
    let r = s.db.query(q).await?;
    let mut out = Vec::new();
    for i in 0..r.len() {
        if let Some(id) = r.get(i, "id").and_then(Value::as_text)
            && let Some(p) = load(s, id).await?
        {
            out.push(p);
        }
    }
    Ok(out)
}
