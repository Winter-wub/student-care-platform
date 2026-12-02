//! The Kernel's data tools (phase P2), all on `kernel.student.view`:
//! counting Students by a roster attribute or by Link, finding Students
//! by id or name, and the Students with missing data. They read through
//! the Students pages' own queries (`kernel::students`) or a fixed query
//! here; the model only fills in arguments, checked against `[roster]`.

use async_trait::async_trait;
use serde_json::{Map, Value as Json, json};

use super::data::{AssistantTool, ToolContext, ToolHandler, ToolOutput, ToolTable};
use crate::kernel::students::{ListRow, Missing, search_with};
use crate::port_types::{Statement, Value};
use crate::{ModuleRegistrar, Result};

const VIEW: &str = "kernel.student.view";
/// Students named to the model by one call.
const MODEL_ROWS: usize = 20;

/// Registers the Kernel's tools.
pub(crate) fn register(r: &mut ModuleRegistrar) {
    r.assistant_tool(AssistantTool::new(
        "count_students",
        VIEW,
        "Count Students, optionally grouped by a roster attribute (e.g. year_level) or by \
         whether they linked a chat account (group_by \"link\"), and filtered by attribute \
         values. Status defaults to active. Use for 'how many students …' questions.",
        json!({
            "type": "object",
            "properties": {
                "group_by": { "type": "string", "description": "a roster attribute key, or \"link\"" },
                "status": { "type": "string", "enum": ["active", "left", "all"] },
                "filters": { "type": "object", "description": "attribute key → value",
                             "additionalProperties": { "type": "string" } }
            },
            "additionalProperties": false
        }),
        Count,
    ))
    .assistant_tool(AssistantTool::new(
        "find_students",
        VIEW,
        "Find Students whose student id or name contains the query. Returns at most 20, \
         as pseudonyms, with status, roster attributes and linked chat accounts.",
        json!({
            "type": "object",
            "properties": { "query": { "type": "string" } },
            "required": ["query"],
            "additionalProperties": false
        }),
        Find,
    ))
    .assistant_tool(AssistantTool::new(
        "students_missing_data",
        VIEW,
        "List the Students with missing data (no email, an invalid email, an empty required \
         attribute): how many, and what each lacks.",
        json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        MissingData,
    ));
}

/// Roster attribute keys a tool may name: declared in `[roster]` and safe
/// in a JSON path.
fn attribute(cx: &ToolContext, key: &str) -> Option<String> {
    let safe = !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    (safe && cx.config.roster.attributes.contains_key(key)).then(|| key.to_string())
}

fn keys(cx: &ToolContext) -> Vec<&str> {
    cx.config
        .roster
        .attributes
        .keys()
        .map(String::as_str)
        .collect()
}

struct Count;

#[async_trait]
impl ToolHandler for Count {
    async fn call(&self, cx: &ToolContext, args: &Json) -> Result<ToolOutput> {
        let note = "นับนักศึกษา";
        let status = args["status"].as_str().unwrap_or("active");
        let mut sql = String::from("FROM student WHERE 1 = 1");
        let mut binds: Vec<Value> = Vec::new();
        match status {
            "active" | "left" => {
                sql.push_str(" AND status = ?");
                binds.push(status.into());
            }
            "all" => {}
            _ => {
                return Ok(ToolOutput::refuse(
                    "status must be active, left or all",
                    note,
                ));
            }
        }
        let filters = args["filters"].as_object().cloned().unwrap_or_default();
        for (k, v) in &filters {
            let Some(k) = attribute(cx, k) else {
                let msg = format!("unknown attribute `{k}`; known: {:?}", keys(cx));
                return Ok(ToolOutput::refuse(msg, note));
            };
            sql.push_str(&format!(
                " AND CAST(json_extract(attributes, '$.{k}') AS TEXT) = ?"
            ));
            binds.push(
                v.as_str()
                    .map_or_else(|| v.to_string(), str::to_string)
                    .into(),
            );
        }
        let group = match args["group_by"].as_str().unwrap_or("") {
            "" => None,
            "link" => Some(
                "CASE WHEN EXISTS (SELECT 1 FROM link l WHERE l.student_id = student.id \
                 AND l.status = 'active') THEN 'linked' ELSE 'not linked' END"
                    .to_string(),
            ),
            k => match attribute(cx, k) {
                Some(k) => Some(format!("CAST(json_extract(attributes, '$.{k}') AS TEXT)")),
                None => {
                    let msg = format!("unknown attribute `{k}`; known: {:?}", keys(cx));
                    return Ok(ToolOutput::refuse(msg, note));
                }
            },
        };
        let select = match &group {
            Some(g) => format!("SELECT {g} AS g, count(*) AS n {sql} GROUP BY g ORDER BY g"),
            None => format!("SELECT '' AS g, count(*) AS n {sql}"),
        };
        let mut q = Statement::new(select);
        q.params.extend(binds);
        let rows = cx.services.db.query(q).await?;
        let groups: Vec<(String, i64)> = (0..rows.len())
            .map(|i| {
                let g = rows.get(i, "g").and_then(Value::as_text).unwrap_or("(ว่าง)");
                let n = rows.get(i, "n").and_then(Value::as_i64).unwrap_or(0);
                (g.to_string(), n)
            })
            .collect();
        let total: i64 = groups.iter().map(|(_, n)| n).sum();
        let for_model = json!({
            "status": status,
            "filters": filters,
            "total": total,
            "groups": group.as_ref().map(|_| groups.iter().map(|(g, n)| json!({"value": g, "count": n})).collect::<Vec<_>>()),
        });
        let mut out = ToolOutput::new(for_model, note);
        if group.is_some() {
            let rows = groups
                .iter()
                .map(|(g, n)| vec![g.clone(), n.to_string()])
                .collect();
            out = out.table(ToolTable::new(vec!["กลุ่ม".into(), "จำนวน".into()], rows));
        }
        Ok(out)
    }
}

fn linked(r: &ListRow) -> Vec<&str> {
    r.links
        .iter()
        .filter(|(_, s)| s == "active")
        .map(|(c, _)| c.as_str())
        .collect()
}

fn attributes(cx: &ToolContext, a: &Map<String, Json>) -> Json {
    let kept: Map<String, Json> = a
        .iter()
        .filter(|(k, _)| cx.config.roster.attributes.contains_key(k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    Json::Object(kept)
}

fn missing_label(m: &Missing) -> String {
    match m {
        Missing::NoEmail => "ไม่มีอีเมล".into(),
        Missing::InvalidEmail => "อีเมลไม่ถูกต้อง".into(),
        Missing::Attribute(k) => format!("ไม่มี {k}"),
    }
}

struct Find;

#[async_trait]
impl ToolHandler for Find {
    async fn call(&self, cx: &ToolContext, args: &Json) -> Result<ToolOutput> {
        let q = args["query"].as_str().unwrap_or("").trim();
        let note = format!("ค้นนักศึกษา: {q}");
        if q.chars().count() < 2 {
            return Ok(ToolOutput::refuse(
                "query needs at least 2 characters",
                note,
            ));
        }
        let found = search_with(&cx.services, q, 1, Some(&cx.config.roster), false).await?;
        let students: Vec<Json> = found
            .rows
            .iter()
            .take(MODEL_ROWS)
            .map(|r| {
                json!({
                    "student": cx.alias(&r.code, &r.name),
                    "status": r.status,
                    "attributes": attributes(cx, &r.attributes),
                    "linked": linked(r),
                })
            })
            .collect();
        let rows = found
            .rows
            .iter()
            .map(|r| {
                vec![
                    r.code.clone(),
                    r.name.clone(),
                    r.status.clone(),
                    linked(r).join(", "),
                ]
            })
            .collect();
        let columns = ["รหัส", "ชื่อ", "สถานะ", "ผูกบัญชี"].map(String::from).to_vec();
        let href = format!("/admin/students?q={}", super::pages_parts::urlencode(q));
        Ok(
            ToolOutput::new(json!({ "total": found.total, "students": students }), note)
                .table(ToolTable::new(columns, rows))
                .link("เปิดในหน้านักศึกษา", href),
        )
    }
}

struct MissingData;

#[async_trait]
impl ToolHandler for MissingData {
    async fn call(&self, cx: &ToolContext, _args: &Json) -> Result<ToolOutput> {
        let found = search_with(&cx.services, "", 1, Some(&cx.config.roster), true).await?;
        let labels = |r: &ListRow| r.missing.iter().map(missing_label).collect::<Vec<_>>();
        let students: Vec<Json> = found
            .rows
            .iter()
            .take(MODEL_ROWS)
            .map(|r| json!({ "student": cx.alias(&r.code, &r.name), "missing": labels(r) }))
            .collect();
        let rows = found
            .rows
            .iter()
            .map(|r| vec![r.code.clone(), r.name.clone(), labels(r).join(", ")])
            .collect();
        let columns = ["รหัส", "ชื่อ", "ข้อมูลที่ขาด"].map(String::from).to_vec();
        Ok(ToolOutput::new(
            json!({ "total": found.total, "students": students }),
            "อ่านรายชื่อนักศึกษาที่ข้อมูลไม่ครบ",
        )
        .table(ToolTable::new(columns, rows))
        .link("เปิดในหน้านักศึกษา", "/admin/students?missing=1"))
    }
}
