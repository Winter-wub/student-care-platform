//! The Assistant's tables (migration `0001_assistant`): conversations,
//! their messages, the model calls' usage and the notice.

use crate::port_types::{Rows, Statement, Value};
use crate::{Result, Services};

/// One conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Conversation {
    pub(crate) id: String,
    pub(crate) title: String,
    /// Model calls since the last question.
    pub(crate) steps: i64,
    pub(crate) updated_at: i64,
}

/// One stored message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stored {
    pub(crate) seq: i64,
    pub(crate) role: String,
    pub(crate) content: String,
    /// JSON array of the calls an assistant message made.
    pub(crate) tool_calls: Option<String>,
    pub(crate) tool_call_id: Option<String>,
    /// What Staff see of a tool step.
    pub(crate) note: Option<String>,
    /// The table and link of a data tool step (JSON).
    pub(crate) display: Option<String>,
}

fn text(r: &Rows, i: usize, c: &str) -> String {
    r.get(i, c)
        .and_then(Value::as_text)
        .unwrap_or("")
        .to_string()
}

fn opt(r: &Rows, i: usize, c: &str) -> Option<String> {
    r.get(i, c).and_then(Value::as_text).map(str::to_string)
}

fn int(r: &Rows, i: usize, c: &str) -> i64 {
    r.get(i, c).and_then(Value::as_i64).unwrap_or(0)
}

fn conversation_at(r: &Rows, i: usize) -> Conversation {
    Conversation {
        id: text(r, i, "id"),
        title: text(r, i, "title"),
        steps: int(r, i, "steps"),
        updated_at: int(r, i, "updated_at"),
    }
}

const CONVERSATION: &str = "SELECT id, title, steps, updated_at FROM assistant_conversation";

/// A new conversation of `staff` titled `title`.
pub(crate) async fn create(s: &Services, staff: &str, title: &str) -> Result<String> {
    let id = s.new_id()?;
    let now = s.now_ms();
    let q = Statement::new(
        "INSERT INTO assistant_conversation (id, staff_id, title, steps, created_at, updated_at) \
         VALUES (?, ?, ?, 0, ?, ?)",
    )
    .bind(id.as_str())
    .bind(staff)
    .bind(title)
    .bind(now)
    .bind(now);
    s.db.execute(q).await?;
    Ok(id)
}

/// Conversation `id`, only if `staff` owns it.
pub(crate) async fn conversation(
    s: &Services,
    staff: &str,
    id: &str,
) -> Result<Option<Conversation>> {
    let q = Statement::new(format!("{CONVERSATION} WHERE id = ? AND staff_id = ?"))
        .bind(id)
        .bind(staff);
    let r = s.db.query(q).await?;
    Ok((!r.is_empty()).then(|| conversation_at(&r, 0)))
}

/// The `limit` most recent conversations of `staff`, newest first.
pub(crate) async fn recent(s: &Services, staff: &str, limit: i64) -> Result<Vec<Conversation>> {
    let q = Statement::new(format!(
        "{CONVERSATION} WHERE staff_id = ? ORDER BY updated_at DESC, id DESC LIMIT ?"
    ))
    .bind(staff)
    .bind(limit);
    let r = s.db.query(q).await?;
    Ok((0..r.len()).map(|i| conversation_at(&r, i)).collect())
}

/// Every message of conversation `id`, in order.
pub(crate) async fn messages(s: &Services, id: &str) -> Result<Vec<Stored>> {
    let q = Statement::new(
        "SELECT seq, role, content, tool_calls, tool_call_id, note, display FROM assistant_message \
         WHERE conversation_id = ? ORDER BY seq",
    )
    .bind(id);
    let r = s.db.query(q).await?;
    Ok((0..r.len())
        .map(|i| Stored {
            seq: int(&r, i, "seq"),
            role: text(&r, i, "role"),
            content: text(&r, i, "content"),
            tool_calls: opt(&r, i, "tool_calls"),
            tool_call_id: opt(&r, i, "tool_call_id"),
            note: opt(&r, i, "note"),
            display: opt(&r, i, "display"),
        })
        .collect())
}

/// A message to append.
pub(crate) struct NewMessage<'a> {
    pub(crate) role: &'a str,
    pub(crate) content: &'a str,
    pub(crate) tool_calls: Option<String>,
    pub(crate) tool_call_id: Option<&'a str>,
    pub(crate) note: Option<&'a str>,
    pub(crate) display: Option<String>,
}

impl<'a> NewMessage<'a> {
    pub(crate) fn plain(role: &'a str, content: &'a str) -> Self {
        Self {
            role,
            content,
            tool_calls: None,
            tool_call_id: None,
            note: None,
            display: None,
        }
    }
}

/// Appends `m` to conversation `id` (next `seq`) and touches it; a
/// question (`user`) also starts the step count over.
pub(crate) async fn append(s: &Services, id: &str, m: NewMessage<'_>) -> Result<()> {
    let now = s.now_ms();
    let insert = Statement::new(
        "INSERT INTO assistant_message \
         (id, conversation_id, seq, role, content, tool_calls, tool_call_id, note, display, \
         created_at) SELECT ?, ?, coalesce(max(seq), 0) + 1, ?, ?, ?, ?, ?, ?, ? \
         FROM assistant_message WHERE conversation_id = ?",
    )
    .bind(s.new_id()?)
    .bind(id)
    .bind(m.role)
    .bind(m.content)
    .bind(m.tool_calls)
    .bind(m.tool_call_id)
    .bind(m.note)
    .bind(m.display)
    .bind(now)
    .bind(id);
    let touch = match m.role {
        "user" => "UPDATE assistant_conversation SET updated_at = ?, steps = 0 WHERE id = ?",
        _ => "UPDATE assistant_conversation SET updated_at = ? WHERE id = ?",
    };
    let touch = Statement::new(touch).bind(now).bind(id);
    s.db.batch(vec![insert, touch]).await?;
    Ok(())
}

/// Takes step `steps + 1` of conversation `id` if nobody took it first.
pub(crate) async fn claim_step(s: &Services, id: &str, steps: i64) -> Result<bool> {
    let q = Statement::new(
        "UPDATE assistant_conversation SET steps = steps + 1 WHERE id = ? AND steps = ?",
    )
    .bind(id)
    .bind(steps);
    Ok(s.db.execute(q).await?.rows_affected == 1)
}

/// Records one model call.
pub(crate) async fn record_call(
    s: &Services,
    staff: &str,
    model: &str,
    ok: bool,
    tokens: (u64, u64),
    cost_micro_usd: u64,
) -> Result<()> {
    let n = |v: u64| i64::try_from(v).unwrap_or(i64::MAX);
    let q = Statement::new(
        "INSERT INTO assistant_call \
         (id, staff_id, at, model, ok, input_tokens, output_tokens, cost_micro_usd) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(s.new_id()?)
    .bind(staff)
    .bind(s.now_ms())
    .bind(model)
    .bind(ok)
    .bind(n(tokens.0))
    .bind(n(tokens.1))
    .bind(n(cost_micro_usd));
    s.db.execute(q).await?;
    Ok(())
}

/// Calls since `since_ms`: (count, input tokens, output tokens, cost).
pub(crate) async fn usage_since(s: &Services, since_ms: i64) -> Result<(i64, i64, i64, i64)> {
    let q = Statement::new(
        "SELECT count(*) AS n, coalesce(sum(input_tokens), 0) AS i, \
         coalesce(sum(output_tokens), 0) AS o, coalesce(sum(cost_micro_usd), 0) AS c \
         FROM assistant_call WHERE at >= ?",
    )
    .bind(since_ms);
    let r = s.db.query(q).await?;
    Ok((
        int(&r, 0, "n"),
        int(&r, 0, "i"),
        int(&r, 0, "o"),
        int(&r, 0, "c"),
    ))
}

/// Questions `staff` asked since `since_ms`.
pub(crate) async fn questions_since(s: &Services, staff: &str, since_ms: i64) -> Result<i64> {
    let q = Statement::new(
        "SELECT count(*) AS n FROM assistant_message m \
         JOIN assistant_conversation c ON c.id = m.conversation_id \
         WHERE c.staff_id = ? AND m.role = 'user' AND m.created_at >= ?",
    )
    .bind(staff)
    .bind(since_ms);
    Ok(int(&s.db.query(q).await?, 0, "n"))
}

/// Whether `staff` accepted notice `version`.
pub(crate) async fn notice_accepted(s: &Services, staff: &str, version: i64) -> Result<bool> {
    let q =
        Statement::new("SELECT 1 AS ok FROM assistant_notice WHERE staff_id = ? AND version >= ?")
            .bind(staff)
            .bind(version);
    Ok(!s.db.query(q).await?.is_empty())
}

/// Records that `staff` accepted notice `version`.
pub(crate) async fn accept_notice(s: &Services, staff: &str, version: i64) -> Result<()> {
    let q = Statement::new(
        "INSERT INTO assistant_notice (staff_id, version, accepted_at) VALUES (?, ?, ?) \
         ON CONFLICT (staff_id) DO UPDATE SET version = excluded.version, \
         accepted_at = excluded.accepted_at",
    )
    .bind(staff)
    .bind(version)
    .bind(s.now_ms());
    s.db.execute(q).await?;
    Ok(())
}

/// Deletes conversations untouched since `before_ms` (their messages
/// first) and call rows older than `calls_before_ms`; returns how many
/// conversations went.
pub(crate) async fn prune(s: &Services, before_ms: i64, calls_before_ms: i64) -> Result<u64> {
    let old = "SELECT id FROM assistant_conversation WHERE updated_at < ?";
    let r =
        s.db.batch(vec![
            Statement::new(format!(
                "DELETE FROM assistant_message WHERE conversation_id IN ({old})"
            ))
            .bind(before_ms),
            Statement::new(format!(
                "DELETE FROM assistant_alias WHERE conversation_id IN ({old})"
            ))
            .bind(before_ms),
            Statement::new(format!(
                "DELETE FROM assistant_proposal WHERE conversation_id IN ({old})"
            ))
            .bind(before_ms),
            Statement::new("DELETE FROM assistant_conversation WHERE updated_at < ?")
                .bind(before_ms),
            Statement::new("DELETE FROM assistant_call WHERE at < ?").bind(calls_before_ms),
        ])
        .await?;
    Ok(r.get(3).map_or(0, |e| e.rows_affected))
}

/// The pseudonyms of conversation `id`: (alias, student id, name).
pub(crate) async fn aliases(s: &Services, id: &str) -> Result<Vec<(String, String, String)>> {
    let q = Statement::new(
        "SELECT alias, student_code, name FROM assistant_alias WHERE conversation_id = ? \
         ORDER BY length(alias), alias",
    )
    .bind(id);
    let r = s.db.query(q).await?;
    Ok((0..r.len())
        .map(|i| {
            (
                text(&r, i, "alias"),
                text(&r, i, "student_code"),
                text(&r, i, "name"),
            )
        })
        .collect())
}

/// Keeps new pseudonyms of conversation `id`.
pub(crate) async fn add_aliases(
    s: &Services,
    id: &str,
    added: &[(String, String, String)],
) -> Result<()> {
    if added.is_empty() {
        return Ok(());
    }
    let stmts = added
        .iter()
        .map(|(alias, code, name)| {
            Statement::new(
                "INSERT OR IGNORE INTO assistant_alias (conversation_id, alias, student_code, name) \
                 VALUES (?, ?, ?, ?)",
            )
            .bind(id)
            .bind(alias.as_str())
            .bind(code.as_str())
            .bind(name.as_str())
        })
        .collect();
    s.db.batch(stmts).await?;
    Ok(())
}
