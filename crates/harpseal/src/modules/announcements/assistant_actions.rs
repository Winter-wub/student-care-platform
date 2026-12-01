//! The Announcements Module's action for the Assistant (phase P3):
//! `draft_announcement` (`announcements.send`). Confirming its card only
//! creates a **draft** through [`super::create_draft`] (the form's checks,
//! audited as the confirming Staff member, tagged as via the Assistant);
//! sending stays on the review page (`/admin/announcements/{id}/review`),
//! where the reach is counted again, exactly as for a draft Staff wrote.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde_json::{Value as Json, json};

use super::{NewAnnouncement, SEND_PERMISSION, create_draft};
use crate::audience::Audience;
use crate::modules::assistant::{
    ActionHandler, Applied, ApplyContext, AssistantAction, Change, Prepared, Proposal, ToolContext,
};
use crate::port_types::{Statement, Value};
use crate::{ModuleRegistrar, Result};

/// Longest title and body (the create form's limits).
const MAX_TITLE: usize = 100;
const MAX_BODY: usize = 2_000;
/// Body characters shown on the card.
const CARD_BODY: usize = 300;

/// Registers the action.
pub(crate) fn register(r: &mut ModuleRegistrar) {
    r.assistant_action(AssistantAction::new(
        "draft_announcement",
        SEND_PERMISSION,
        "Propose a DRAFT announcement in Thai. Confirming only saves the draft; the Staff \
         member then reviews and sends it on the review page. Audience: everyone, or \
         Students with roster attribute values (e.g. {\"year_level\": [\"3\"]}), or listed \
         student ids.",
        json!({
            "type": "object",
            "properties": {
                "title": { "type": "string", "maxLength": 100 },
                "body": { "type": "string", "maxLength": 2000 },
                "require_ack": { "type": "boolean" },
                "everyone": { "type": "boolean" },
                "attributes": { "type": "object",
                    "additionalProperties": { "type": "array", "items": { "type": "string" } } },
                "student_ids": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["title", "body"],
            "additionalProperties": false
        }),
        Draft,
    ));
}

struct Draft;

fn audience(args: &Json) -> Audience {
    let mut a = Audience::default();
    if let Some(m) = args["attributes"].as_object() {
        let attrs: BTreeMap<String, Vec<String>> = m
            .iter()
            .map(|(k, v)| {
                let vals = v.as_array().map_or_else(Vec::new, |a| {
                    a.iter()
                        .map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_string))
                        .collect()
                });
                (k.clone(), vals)
            })
            .collect();
        a.attributes = attrs;
    }
    if let Some(ids) = args["student_ids"].as_array() {
        a.students = ids
            .iter()
            .filter_map(Json::as_str)
            .map(str::to_string)
            .collect();
    }
    if args["everyone"].as_bool() == Some(true) && a.attributes.is_empty() && a.students.is_empty()
    {
        return Audience::everyone();
    }
    a
}

/// Active Students the Audience's attributes and ids select (before the
/// review step counts the reachable ones).
async fn reach(cx: &ToolContext, a: &Audience) -> Result<i64> {
    let mut sql = String::from("SELECT count(*) AS n FROM student WHERE status = 'active'");
    let mut binds: Vec<Value> = Vec::new();
    for (k, vals) in &a.attributes {
        let marks = vec!["?"; vals.len()].join(", ");
        sql.push_str(&format!(
            " AND CAST(json_extract(attributes, '$.{k}') AS TEXT) IN ({marks})"
        ));
        binds.extend(vals.iter().map(|v| Value::from(v.as_str())));
    }
    if !a.students.is_empty() {
        let marks = vec!["?"; a.students.len()].join(", ");
        sql.push_str(&format!(" AND student_code IN ({marks})"));
        binds.extend(a.students.iter().map(|v| Value::from(v.as_str())));
    }
    let mut q = Statement::new(sql);
    q.params.extend(binds);
    let r = cx.services.db.query(q).await?;
    Ok(r.get(0, "n").and_then(Value::as_i64).unwrap_or(0))
}

fn describe(a: &Audience) -> String {
    if !a.has_groups() && a.students.is_empty() {
        return "ทุกคน".into();
    }
    let mut parts: Vec<String> = a
        .attributes
        .iter()
        .map(|(k, v)| format!("{k} = {}", v.join(" หรือ ")))
        .collect();
    if !a.students.is_empty() {
        parts.push(format!("เลือกรายคน {} คน", a.students.len()));
    }
    parts.join(" และ ")
}

#[async_trait]
impl ActionHandler for Draft {
    async fn prepare(&self, cx: &ToolContext, args: &Json) -> Result<Prepared> {
        let title = args["title"].as_str().unwrap_or("").trim().to_string();
        let body = args["body"].as_str().unwrap_or("").trim().to_string();
        if title.is_empty() || title.chars().count() > MAX_TITLE {
            return Ok(Prepared::Refused(format!(
                "title must be 1-{MAX_TITLE} characters"
            )));
        }
        if body.is_empty() || body.chars().count() > MAX_BODY {
            return Ok(Prepared::Refused(format!(
                "body must be 1-{MAX_BODY} characters"
            )));
        }
        let a = audience(args);
        // Empty filters never mean everyone (#120): everyone is asked for.
        let asked_everyone = args["everyone"].as_bool() == Some(true);
        if !asked_everyone && a.attributes.is_empty() && a.students.is_empty() {
            return Ok(Prepared::Refused(
                "say who receives it: everyone, attributes or student_ids".into(),
            ));
        }
        if let Err(e) = a.check(&cx.config.roster) {
            return Ok(Prepared::Refused(format!("audience refused: {e}")));
        }
        if a.students.len() > crate::audience::MAX_STUDENTS {
            return Ok(Prepared::Refused("too many student ids".into()));
        }
        let n = reach(cx, &a).await?;
        let require_ack = args["require_ack"].as_bool().unwrap_or(false);
        let shown: String = body.chars().take(CARD_BODY).collect();
        let shown = if body.chars().count() > CARD_BODY {
            format!("{shown}…")
        } else {
            shown
        };
        let changes = vec![
            Change::new("หัวข้อ", "—", title.clone()),
            Change::new("ข้อความ", "—", shown),
            Change::new("ผู้รับ", "—", format!("{} (ประมาณ {n} คน)", describe(&a))),
            Change::new(
                "ขอให้รับทราบ",
                "—",
                if require_ack {
                    "ใช่"
                } else {
                    "ไม่"
                },
            ),
        ];
        let payload = json!({
            "title": title, "body": body, "require_ack": require_ack,
            "audience": serde_json::to_value(&a).unwrap_or(Json::Null),
        });
        Ok(Prepared::Ready(
            Proposal::new("สร้างร่างประกาศ", changes, payload)
                .note("ยืนยันแล้วจะได้แค่ร่าง ยังไม่ส่ง ต้องเปิดหน้าตรวจก่อนส่งแล้วกดส่งเอง")
                .for_model(json!({ "draft_of": title, "reach_about": n })),
        ))
    }

    async fn apply(&self, cx: &ApplyContext<'_>, payload: &Json) -> Result<Applied> {
        let mut new = NewAnnouncement::new(
            payload["title"].as_str().unwrap_or(""),
            payload["body"].as_str().unwrap_or(""),
        );
        new.require_ack = payload["require_ack"].as_bool().unwrap_or(false);
        new.audience = serde_json::from_value(payload["audience"].clone()).unwrap_or_default();
        let id = create_draft(cx.deployment, &new, &cx.actor, &cx.ctx).await?;
        Ok(Applied::new("บันทึกร่างประกาศแล้ว ยังไม่ส่ง").link(
            "ตรวจและส่งที่หน้านี้",
            format!("/admin/announcements/{id}/review"),
        ))
    }
}
