//! Actions (phase P3): changes the Assistant may propose, never make. A
//! Module registers an [`AssistantAction`] with
//! [`crate::ModuleRegistrar::assistant_action`]; when the model calls it,
//! the Core runs only [`ActionHandler::prepare`], which checks the
//! arguments and reads what would change, and stores the result as a
//! proposal. Staff see it as a card the server draws from that result
//! (never from the model's text), with "ยืนยัน" and "ยกเลิก". Only their
//! "ยืนยัน" (a CSRF-checked POST by the proposal's owner, within
//! [`PROPOSAL_TTL_MS`], the Permission checked again) runs
//! [`ActionHandler::apply`], as that Staff member, with a [`RequestCtx`]
//! that tags every audit row `"via": "assistant"` and the proposal's id.
//!
//! A proposal lists at most [`MAX_CHANGES`] changes; a larger one is
//! refused (the bulk pages are for that). Nothing deletes.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value as Json;

use super::data::ToolContext;
use crate::{Actor, Deployment, RequestCtx, Result};

/// Most changes one proposal may list.
pub const MAX_CHANGES: usize = 20;
/// How long a proposal waits for "ยืนยัน": 15 minutes.
pub const PROPOSAL_TTL_MS: i64 = 15 * 60_000;

/// An action the Assistant may propose.
#[derive(Clone)]
pub struct AssistantAction {
    pub(crate) name: &'static str,
    pub(crate) permission: &'static str,
    pub(crate) description: &'static str,
    pub(crate) parameters: Json,
    pub(crate) handler: Arc<dyn ActionHandler>,
}

impl core::fmt::Debug for AssistantAction {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AssistantAction")
            .field("name", &self.name)
            .field("permission", &self.permission)
            .finish()
    }
}

impl AssistantAction {
    /// Action `name` (`a-z`, `0-9`, `_`) for Staff holding `permission`;
    /// `description` tells the model when to propose it (in English);
    /// `parameters` is the JSON Schema of its arguments.
    pub fn new(
        name: &'static str,
        permission: &'static str,
        description: &'static str,
        parameters: Json,
        handler: impl ActionHandler,
    ) -> Self {
        Self {
            name,
            permission,
            description,
            parameters,
            handler: Arc::new(handler),
        }
    }
}

/// One change a proposal lists, as Staff read it on the card.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct Change {
    /// What changes (a Student's name and id, "หัวข้อ", …).
    pub what: String,
    /// Its value now ("—" for none).
    pub before: String,
    /// Its value after.
    pub after: String,
}

impl Change {
    /// A change of `what` from `before` to `after`.
    pub fn new(
        what: impl Into<String>,
        before: impl Into<String>,
        after: impl Into<String>,
    ) -> Self {
        Self {
            what: what.into(),
            before: before.into(),
            after: after.into(),
        }
    }
}

/// A ready proposal: the card and what [`ActionHandler::apply`] gets.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Proposal {
    /// The card's title (Thai), e.g. "เพิ่มป้าย ทุนการศึกษา ให้ 3 คน".
    pub title: String,
    /// What changes, read from the database by `prepare`.
    pub changes: Vec<Change>,
    /// A line under the changes (Thai), e.g. "ยังไม่ส่ง ส่งจริงที่หน้าตรวจก่อนส่ง".
    pub note: String,
    /// What `apply` needs (ids, values), stored with the proposal.
    pub payload: Json,
    /// What the model reads about it (counts, aliases; no names).
    pub for_model: Json,
}

impl Proposal {
    /// A proposal titled `title` listing `changes`; `payload` goes to
    /// `apply`.
    pub fn new(title: impl Into<String>, changes: Vec<Change>, payload: Json) -> Self {
        Self {
            title: title.into(),
            changes,
            note: String::new(),
            payload,
            for_model: Json::Null,
        }
    }

    /// With a line under the changes.
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    /// With what the model reads about it.
    pub fn for_model(mut self, v: Json) -> Self {
        self.for_model = v;
        self
    }
}

/// What `prepare` decided.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Prepared {
    /// Nothing to propose: the reason, for the model (an unknown student
    /// id, nothing would change, a bad argument).
    Refused(String),
    /// A proposal for Staff to confirm.
    Ready(Proposal),
}

/// What a confirmed proposal did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Applied {
    /// What Staff read (Thai), e.g. "เพิ่มป้ายแล้ว 3 คน".
    pub message: String,
    /// Where to go next: (label, `/admin/...`), e.g. the review page.
    pub link: Option<(String, String)>,
}

impl Applied {
    /// A result.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            link: None,
        }
    }

    /// With a link (dropped unless under `/admin`).
    pub fn link(mut self, label: impl Into<String>, href: impl Into<String>) -> Self {
        let href = href.into();
        if href == "/admin" || href.starts_with("/admin/") {
            self.link = Some((label.into(), href));
        }
        self
    }
}

/// What `apply` may use: the Deployment, the confirming Staff member as
/// the actor, and the request context that tags the audit rows.
pub struct ApplyContext<'a> {
    /// The Deployment (its services, Channels and the Core's APIs).
    pub deployment: &'a Deployment,
    /// The Staff member who confirmed.
    pub actor: Actor,
    /// Pass it to every write: its audit rows say `"via": "assistant"`.
    pub ctx: RequestCtx,
}

/// What an action does.
#[async_trait]
pub trait ActionHandler: Send + Sync + 'static {
    /// Checks `args` and reads what would change. **Writes nothing.**
    async fn prepare(&self, cx: &ToolContext, args: &Json) -> Result<Prepared>;
    /// Makes the change described by `payload` (from [`Proposal::payload`]),
    /// through the same Core or Module functions as the pages, so their
    /// checks and compare-and-set writes apply.
    async fn apply(&self, cx: &ApplyContext<'_>, payload: &Json) -> Result<Applied>;
}
