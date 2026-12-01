//! The Kernel's action (phase P3): add or remove a manual Tag on up to
//! [`MAX_CHANGES`] Students (`kernel.student.edit`), through the same
//! `add_manual_tag` / `remove_manual_tag` as the Student pages, so each
//! write is a compare-and-set with its own audit row.

use async_trait::async_trait;
use serde_json::{Value as Json, json};

use super::action::{
    ActionHandler, Applied, ApplyContext, AssistantAction, Change, MAX_CHANGES, Prepared, Proposal,
};
use super::data::ToolContext;
use crate::kernel::students::{add_manual_tag, remove_manual_tag};
use crate::port_types::{Statement, Value};
use crate::{Error, ModuleRegistrar, Result};

const EDIT: &str = "kernel.student.edit";
/// Longest manual Tag name (as the Student pages allow).
const MAX_TAG_CHARS: usize = 64;

/// Registers the action.
pub(crate) fn register(r: &mut ModuleRegistrar) {
    r.assistant_action(AssistantAction::new(
        "tag_students",
        EDIT,
        "Propose adding (or with remove=true, removing) a manual tag on Students given by \
         their student ids (at most 20). Nothing changes until the Staff member confirms the \
         card. Use the student ids the Staff member typed; never guess ids.",
        json!({
            "type": "object",
            "properties": {
                "student_ids": { "type": "array", "items": { "type": "string" }, "maxItems": 20 },
                "tag": { "type": "string" },
                "remove": { "type": "boolean" }
            },
            "required": ["student_ids", "tag"],
            "additionalProperties": false
        }),
        TagStudents,
    ));
}

struct TagStudents;

/// (student.id, code, name, manual Tag names).
type Found = (String, String, String, Vec<String>);

async fn students(cx: &ToolContext, codes: &[String]) -> Result<Vec<Found>> {
    let marks = vec!["?"; codes.len()].join(", ");
    let mut q = Statement::new(format!(
        "SELECT s.id, s.student_code, s.display_name, \
         (SELECT json_group_array(t.name) FROM student_tag st JOIN tag t ON t.id = st.tag_id \
          WHERE st.student_id = s.id AND st.source = 'manual') AS tags \
         FROM student s WHERE s.student_code IN ({marks}) ORDER BY s.student_code"
    ));
    for c in codes {
        q = q.bind(c.as_str());
    }
    let r = cx.services.db.query(q).await?;
    let t = |i: usize, c: &str| {
        r.get(i, c)
            .and_then(Value::as_text)
            .unwrap_or("")
            .to_string()
    };
    Ok((0..r.len())
        .map(|i| {
            let tags: Vec<String> = serde_json::from_str(&t(i, "tags")).unwrap_or_default();
            (t(i, "id"), t(i, "student_code"), t(i, "display_name"), tags)
        })
        .collect())
}

#[async_trait]
impl ActionHandler for TagStudents {
    async fn prepare(&self, cx: &ToolContext, args: &Json) -> Result<Prepared> {
        let tag = args["tag"].as_str().unwrap_or("").trim().to_string();
        if tag.is_empty() || tag.chars().count() > MAX_TAG_CHARS {
            return Ok(Prepared::Refused("tag must be 1-64 characters".into()));
        }
        let remove = args["remove"].as_bool().unwrap_or(false);
        let mut codes: Vec<String> = args["student_ids"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Json::as_str)
                    .map(|c| c.trim().to_string())
                    .collect()
            })
            .unwrap_or_default();
        codes.retain(|c| !c.is_empty());
        codes.sort();
        codes.dedup();
        if codes.is_empty() {
            return Ok(Prepared::Refused("give the student ids".into()));
        }
        if codes.len() > MAX_CHANGES {
            return Ok(Prepared::Refused(format!(
                "at most {MAX_CHANGES} Students at once: tell the Staff member to use the \
                 Students page's bulk actions for more"
            )));
        }
        let found = students(cx, &codes).await?;
        let unknown: Vec<&String> = codes
            .iter()
            .filter(|c| !found.iter().any(|f| &f.1 == *c))
            .collect();
        if !unknown.is_empty() {
            return Ok(Prepared::Refused(format!(
                "no Student with these ids: {unknown:?}"
            )));
        }
        let todo: Vec<&Found> = found
            .iter()
            .filter(|(_, _, _, tags)| tags.contains(&tag) == remove)
            .collect();
        if todo.is_empty() {
            return Ok(Prepared::Refused(
                "nothing would change: every one already is so".into(),
            ));
        }
        let changes = todo
            .iter()
            .map(|(_, code, name, tags)| {
                let before = if tags.is_empty() {
                    "—".to_string()
                } else {
                    tags.join(", ")
                };
                let mut after: Vec<String> = tags.iter().filter(|t| **t != tag).cloned().collect();
                if !remove {
                    after.push(tag.clone());
                    after.sort();
                }
                let after = if after.is_empty() {
                    "—".to_string()
                } else {
                    after.join(", ")
                };
                Change::new(format!("{name} ({code})"), before, after)
            })
            .collect();
        let verb = if remove {
            "ถอดป้าย"
        } else {
            "เพิ่มป้าย"
        };
        let title = format!("{verb} “{tag}” ให้นักศึกษา {} คน", todo.len());
        let ids: Vec<&str> = todo.iter().map(|f| f.0.as_str()).collect();
        let aliases: Vec<String> = todo.iter().map(|f| cx.alias(&f.1, &f.2)).collect();
        Ok(Prepared::Ready(
            Proposal::new(
                title,
                changes,
                json!({ "students": ids, "tag": tag, "remove": remove }),
            )
            .note("ป้ายที่เพิ่มด้วยมือ ไฟล์รายชื่อรอบถัดไปไม่ลบ")
            .for_model(json!({ "students": aliases, "tag": tag, "remove": remove })),
        ))
    }

    async fn apply(&self, cx: &ApplyContext<'_>, payload: &Json) -> Result<Applied> {
        let tag = payload["tag"].as_str().unwrap_or("");
        let remove = payload["remove"].as_bool().unwrap_or(false);
        let ids: Vec<&str> = payload["students"]
            .as_array()
            .map(|a| a.iter().filter_map(Json::as_str).collect())
            .unwrap_or_default();
        let d = cx.deployment;
        crate::auth::roles::require(d.services(), &cx.actor, EDIT).await?;
        let mut done = 0;
        for id in &ids {
            let r = match remove {
                false => add_manual_tag(d, id, tag, &cx.actor, &cx.ctx).await,
                true => match tag_id(d, id, tag).await? {
                    Some(t) => remove_manual_tag(d, id, &t, &cx.actor, &cx.ctx).await,
                    None => Err(Error::Conflict("no such tag".into())),
                },
            };
            match r {
                Ok(()) => done += 1,
                // Changed since the proposal: skip it, keep the others.
                Err(e) if matches!(e.root(), Error::Conflict(_)) => {}
                Err(e) => return Err(e),
            }
        }
        let verb = if remove {
            "ถอดป้าย"
        } else {
            "เพิ่มป้าย"
        };
        let skipped = ids.len() - done;
        let message = match skipped {
            0 => format!("{verb} “{tag}” แล้ว {done} คน"),
            n => format!("{verb} “{tag}” แล้ว {done} คน ข้าม {n} คนที่เปลี่ยนไปแล้ว"),
        };
        Ok(Applied::new(message).link("เปิดหน้านักศึกษา", "/admin/students"))
    }
}

/// The id of the manual Tag `name` on Student `id`.
async fn tag_id(d: &crate::Deployment, id: &str, name: &str) -> Result<Option<String>> {
    let q = Statement::new(
        "SELECT t.id FROM student_tag st JOIN tag t ON t.id = st.tag_id \
         WHERE st.student_id = ? AND t.name = ? AND st.source = 'manual'",
    )
    .bind(id)
    .bind(name);
    let r = d.services().db.query(q).await?;
    Ok(r.get(0, "id").and_then(Value::as_text).map(str::to_string))
}
