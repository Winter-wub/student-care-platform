//! The tools the model may call to answer "how do I …": `search_help`
//! and `read_help`, over the [`Library`] of articles the Staff member may
//! see. The library is built per request from the signed-in Staff
//! member's Permissions, so an article they may not see is not found,
//! whatever the model asks.

use serde_json::{Value as Json, json};

use super::help::{self, HelpArticle, MAX_READ_CHARS};
use super::model::{ToolCall, ToolSpec};
use super::{help_auto, help_core};
use crate::{CurrentStaff, Deployment};

/// Search results returned to the model.
const SEARCH_LIMIT: usize = 5;
/// Longest query echoed in the step note, in characters.
const NOTE_CHARS: usize = 60;

/// The articles one Staff member may see.
pub(crate) struct Library {
    articles: Vec<HelpArticle>,
}

impl Library {
    /// The Core's, the Modules' and the generated articles that `staff`
    /// may see.
    pub(crate) fn for_staff(d: &Deployment, staff: &CurrentStaff) -> Self {
        let registered = d.assistant_parts().help.iter().map(|(_, a)| a.clone());
        let articles = help_auto::articles(d, staff)
            .into_iter()
            .chain(help_core::articles())
            .chain(registered)
            .filter(|a| a.permission.is_none_or(|p| staff.can(p)))
            .collect();
        Self { articles }
    }

    /// The table of contents: one line per article.
    pub(crate) fn toc(&self) -> String {
        self.articles
            .iter()
            .map(|a| match a.summary.is_empty() {
                true => format!("- {}: {}", a.id, a.title),
                false => format!("- {}: {} ({})", a.id, a.title, a.summary),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Article `id`, if visible.
    pub(crate) fn get(&self, id: &str) -> Option<&HelpArticle> {
        self.articles.iter().find(|a| a.id == id)
    }

    fn search(&self, query: &str) -> Vec<&HelpArticle> {
        let all: Vec<&HelpArticle> = self.articles.iter().collect();
        help::search(&all, query, SEARCH_LIMIT)
    }
}

/// The help tools and the data tools `data`, as the model sees them.
pub(crate) fn specs(
    data: &[&super::data::AssistantTool],
    actions: &[&super::action::AssistantAction],
) -> Vec<ToolSpec> {
    let data = data
        .iter()
        .map(|t| ToolSpec::new(t.name, t.description, t.parameters.clone()))
        .chain(
            actions
                .iter()
                .map(|a| ToolSpec::new(a.name, a.description, a.parameters.clone())),
        );
    let mut out = vec![
        ToolSpec::new(
            "search_help",
            "Search the back-office help articles (Thai). Use when no title in the table of \
             contents clearly matches the question. Returns ids, titles and summaries.",
            json!({
                "type": "object",
                "properties": { "query": { "type": "string", "description": "Thai keywords" } },
                "required": ["query"],
                "additionalProperties": false
            }),
        ),
        ToolSpec::new(
            "read_help",
            "Read one help article by its id from the table of contents or a search. Answer \
             only from what articles say.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"],
                "additionalProperties": false
            }),
        ),
    ];
    out.extend(data);
    out
}

/// What one tool call gave: the JSON the model reads and the line Staff
/// see.
pub(crate) struct Outcome {
    pub(crate) for_model: Json,
    pub(crate) note: String,
    /// JSON of the table and link Staff see (data tools only).
    pub(crate) display: Option<String>,
}

fn arg<'a>(call: &'a ToolCall, key: &str) -> &'a str {
    call.arguments
        .get(key)
        .and_then(Json::as_str)
        .unwrap_or("")
        .trim()
}

fn cut(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        out.push('…');
    }
    out
}

/// Runs `call` against `lib`. An unknown tool or a bad argument is an
/// answer the model can read, never an error.
pub(crate) fn run(lib: &Library, call: &ToolCall) -> Outcome {
    match call.name.as_str() {
        "search_help" => {
            let q = arg(call, "query");
            let found: Vec<Json> = lib
                .search(q)
                .iter()
                .map(|a| json!({ "id": a.id, "title": a.title, "summary": a.summary }))
                .collect();
            Outcome {
                for_model: json!({ "results": found }),
                note: format!("ค้นคู่มือ: {}", cut(q, NOTE_CHARS)),
                display: None,
            }
        }
        "read_help" => {
            let id = arg(call, "id");
            match lib.get(id) {
                Some(a) => Outcome {
                    for_model: json!({
                        "id": a.id,
                        "title": a.title,
                        "page": a.path,
                        "text": cut(&a.body, MAX_READ_CHARS),
                    }),
                    note: format!("อ่านคู่มือ: {}", a.title),
                    display: None,
                },
                None => Outcome {
                    for_model: json!({ "error": "no such article; search_help first" }),
                    note: "อ่านคู่มือ: ไม่พบบทความ".into(),
                    display: None,
                },
            }
        }
        other => Outcome {
            for_model: json!({ "error": format!("unknown tool `{other}`") }),
            note: "เครื่องมือที่ไม่รู้จัก".into(),
            display: None,
        },
    }
}
