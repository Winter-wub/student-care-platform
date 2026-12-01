//! The Announcements Module's data tools for the Assistant (phase P2),
//! on `announcements.view`: the latest announcements with their reach and
//! acknowledgements, and one announcement's acknowledgement rate with the
//! Students who have not acknowledged yet. Counted as the detail page
//! counts them ([`super::stats`]): distinct Students with a delivery row,
//! and those whose row has `acked_at`.

use async_trait::async_trait;
use serde_json::{Value as Json, json};

use super::store;
use crate::modules::assistant::{AssistantTool, ToolContext, ToolHandler, ToolOutput, ToolTable};
use crate::port_types::{Statement, Value};
use crate::{ModuleRegistrar, Result};

const VIEW: &str = "announcements.view";
/// Students named to the model by one call.
const MODEL_ROWS: usize = 20;
/// Announcements listed or searched.
const LATEST: usize = 15;

/// Registers the tools.
pub(crate) fn register(r: &mut ModuleRegistrar) {
    r.assistant_tool(AssistantTool::new(
        "list_announcements",
        VIEW,
        "List the latest announcements (newest first), optionally only those whose title \
         contains `title`: id, title, status, when sent, Students reached, how many \
         acknowledged and the acknowledgement rate.",
        json!({
            "type": "object",
            "properties": { "title": { "type": "string" } },
            "additionalProperties": false
        }),
        List,
    ))
    .assistant_tool(AssistantTool::new(
        "announcement_acks",
        VIEW,
        "One announcement's acknowledgements: reached, acknowledged, the rate, and the \
         Students who have not acknowledged yet (pseudonyms). Give its id from \
         list_announcements.",
        json!({
            "type": "object",
            "properties": { "id": { "type": "string" } },
            "required": ["id"],
            "additionalProperties": false
        }),
        Acks,
    ));
}

fn rate(acked: i64, students: i64) -> String {
    match students {
        0 => "-".into(),
        n => format!("{:.0}%", acked as f64 * 100.0 / n as f64),
    }
}

fn date(cx: &ToolContext, ms: Option<i64>) -> String {
    let offset = cx.config.utc_offset_minutes().unwrap_or(0);
    ms.map_or_else(|| "-".into(), |ms| crate::ui::thai_date(ms, offset))
}

struct List;

#[async_trait]
impl ToolHandler for List {
    async fn call(&self, cx: &ToolContext, args: &Json) -> Result<ToolOutput> {
        let title = args["title"].as_str().unwrap_or("").trim().to_lowercase();
        let (all, _, _) = store::list(&cx.services, 1).await?;
        let picked: Vec<_> = all
            .into_iter()
            .filter(|l| title.is_empty() || l.title.to_lowercase().contains(&title))
            .take(LATEST)
            .collect();
        let for_model: Vec<Json> = picked
            .iter()
            .map(|l| {
                json!({
                    "id": l.row.id,
                    "title": crate::modules::assistant::untrusted(&l.title),
                    "status": l.row.status,
                    "sent": date(cx, l.row.sent_at),
                    "asks_ack": l.row.require_ack,
                    "students": l.students,
                    "acked": l.acked,
                    "rate": rate(l.acked, l.students),
                })
            })
            .collect();
        let rows = picked
            .iter()
            .map(|l| {
                vec![
                    l.title.clone(),
                    date(cx, l.row.sent_at),
                    l.students.to_string(),
                    l.acked.to_string(),
                    rate(l.acked, l.students),
                ]
            })
            .collect();
        let columns = ["หัวข้อ", "ส่งเมื่อ", "ผู้รับ", "รับทราบ", "อัตรา"].map(String::from);
        Ok(
            ToolOutput::new(json!({ "announcements": for_model }), "อ่านรายการประกาศ")
                .table(ToolTable::new(columns.to_vec(), rows))
                .link("เปิดหน้าประกาศ", "/admin/announcements"),
        )
    }
}

struct Acks;

#[async_trait]
impl ToolHandler for Acks {
    async fn call(&self, cx: &ToolContext, args: &Json) -> Result<ToolOutput> {
        let id = args["id"].as_str().unwrap_or("").trim();
        let note = "อ่านการรับทราบประกาศ";
        let Some(row) = store::load(&cx.services, id).await? else {
            return Ok(ToolOutput::refuse(
                "no announcement with that id; call list_announcements",
                note,
            ));
        };
        let title = store::texts(&cx.services, id)
            .await?
            .pick(&crate::Locale::th())
            .0
            .to_string();
        let db = &cx.services.db;
        let totals = db
            .query(
                Statement::new(
                    "SELECT count(DISTINCT student_id) AS students, count(DISTINCT CASE WHEN \
                     acked_at IS NOT NULL THEN student_id END) AS acked \
                     FROM announcement_delivery WHERE announcement_id = ?",
                )
                .bind(id),
            )
            .await?;
        let n = |c: &str| totals.get(0, c).and_then(Value::as_i64).unwrap_or(0);
        let (students, acked) = (n("students"), n("acked"));
        let waiting = db
            .query(
                Statement::new(
                    "SELECT s.student_code AS code, s.display_name AS name \
                     FROM announcement_delivery d JOIN student s ON s.id = d.student_id \
                     WHERE d.announcement_id = ? GROUP BY s.id \
                     HAVING count(d.acked_at) = 0 ORDER BY s.student_code",
                )
                .bind(id),
            )
            .await?;
        let text = |i: usize, c: &str| {
            waiting
                .get(i, c)
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string()
        };
        let names: Vec<(String, String)> = (0..waiting.len())
            .map(|i| (text(i, "code"), text(i, "name")))
            .collect();
        let not_acked: Vec<String> = names
            .iter()
            .take(MODEL_ROWS)
            .map(|(c, n)| cx.alias(c, n))
            .collect();
        let for_model = json!({
            "id": id,
            "title": crate::modules::assistant::untrusted(&title),
            "asks_ack": row.require_ack,
            "sent": date(cx, row.sent_at),
            "students": students,
            "acked": acked,
            "rate": rate(acked, students),
            "not_acked_total": names.len(),
            "not_acked": not_acked,
        });
        let rows = names.into_iter().map(|(c, n)| vec![c, n]).collect();
        let columns = vec!["รหัส".to_string(), "ยังไม่รับทราบ".to_string()];
        Ok(ToolOutput::new(for_model, format!("{note}: {title}"))
            .table(ToolTable::new(columns, rows))
            .link("เปิดหน้าผู้รับทราบ", format!("/admin/announcements/{id}/acks")))
    }
}
