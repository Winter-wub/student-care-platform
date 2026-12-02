//! The Assistant Module: an AI assistant for Staff in the back office
//! (design: the owner's "AI assistant design" note, phase P1). Staff ask
//! in Thai how to use the back office; the model answers from help
//! articles it reads through tools, never from its own guesses.
//!
//! Add it with `.module(Assistant::new(model))`, `model` a [`ChatModel`]
//! such as [`WorkersAi`] (Cloudflare Workers AI over the `HttpClient`
//! port: the same code on a Worker and natively). `Assistant::unconnected()`
//! registers everything but answers "not connected" (a Deployment whose
//! secrets are not set yet).
//!
//! - **Permissions** `assistant.use` (the dock on every back-office page
//!   and `/admin/assistant`) and `assistant.manage` (the settings and the
//!   month's usage).
//! - **Settings** (`/admin/settings`, `assistant.manage`): the switch
//!   `assistant.enabled` (**off** by default), the monthly cap in US
//!   dollars, questions per Staff member per 24 hours, and how long
//!   conversations are kept.
//! - **Knowledge**: [`HelpArticle`]s any Module registers with
//!   [`crate::ModuleRegistrar::help_article`] (a Deployment's lessons),
//!   the Core's own (`help_core`), and the page map and upload columns
//!   generated from the registry (`help_auto`); each may require a
//!   Permission. The model gets a table of contents and two tools,
//!   `search_help` and `read_help`, over the articles the asking Staff
//!   member may see.
//! - **Steps**: one model call per request (`turn`); the page asks for
//!   the next step until the answer comes (HTMX; a button without JS).
//! - **Notice**: before the first question, Staff accept a notice of
//!   what is sent to the model ([`NOTICE_VERSION`]).
//! - **Tables** (migration `0001_assistant`): conversations and messages
//!   (one Staff member's only, deleted after the retention by the daily
//!   Job `assistant.prune`), model calls with tokens and cost (no text),
//!   accepted notices.
//!
//! - **Data tools** (phase P2, off until `assistant.data_enabled`): tools
//!   Modules register with [`crate::ModuleRegistrar::assistant_tool`]
//!   ([`AssistantTool`]), offered and run only for Staff holding their
//!   Permission; Students reach the model as pseudonyms (`S1`, …,
//!   `assistant.pseudonymize`, on by default) and are put back in the
//!   answer; tables are drawn by the server; each call is audited as
//!   `assistant.read`. The Kernel's (`tools_kernel`) count, find and list
//!   Students with missing data; the Announcements Module's list
//!   announcements and acknowledgements.
//!
//! Nothing here changes data.

mod action;
mod actions_kernel;
mod data;
mod help;
mod help_auto;
mod help_core;
mod limits;
mod model;
mod pages;
mod pages_parts;
mod prompt;
mod proposals;
mod registry;
mod run;
mod store;
mod texts;
mod tools;
mod tools_kernel;
mod turn;
mod view;
mod workers_ai;
mod workers_ai_config;

use std::sync::Arc;

use axum::routing::{get, post};

pub use action::{
    ActionHandler, Applied, ApplyContext, AssistantAction, Change, MAX_CHANGES, PROPOSAL_TTL_MS,
    Prepared, Proposal,
};
pub use data::{
    AssistantTool, MAX_MODEL_CHARS, MAX_TABLE_ROWS, MAX_UNTRUSTED_CHARS, ToolContext, ToolHandler,
    ToolOutput, ToolTable, untrusted,
};
pub(crate) use help::Contrib;
pub use help::HelpArticle;
pub use model::{
    ChatMessage, ChatModel, ChatReply, ChatRequest, Price, Role, ToolCall, ToolSpec, Usage,
};
pub(crate) use pages_parts::{dock, dock_on};
pub(crate) use registry::Registered;
pub use workers_ai::{
    CLOUDFLARE_API, DEFAULT_FALLBACK, DEFAULT_MODEL, UNKNOWN_PRICE, WorkersAi, price_of,
};
pub use workers_ai_config::{WORKERS_AI_VARS, WorkersAiConfig};

use crate::manifest::{JobSpec, Permission};
use crate::module::NumberRange;
use crate::{Module, ModuleRegistrar, NavGroup, SettingKind};

/// Module name: prefix of its Permissions, texts, settings and Job.
pub const NAME: &str = "assistant";
/// Use the Assistant.
pub const USE: &str = "assistant.use";
/// Change its settings and see its usage.
pub const MANAGE: &str = "assistant.manage";
/// The switch (off by default).
pub const ENABLED_KEY: &str = "assistant.enabled";
/// Data tools on (phase P2; off by default).
pub const DATA_KEY: &str = "assistant.data_enabled";
/// Actions on (phase P3; off by default): the Assistant may propose
/// changes for Staff to confirm.
pub const ACTIONS_KEY: &str = "assistant.actions_enabled";
/// Students named to the model by pseudonym (on by default).
pub const PSEUDONYMS_KEY: &str = "assistant.pseudonymize";
/// Monthly cap, whole US dollars.
pub const CAP_KEY: &str = "assistant.monthly_cap_usd";
/// Questions per Staff member per 24 hours.
pub const DAILY_KEY: &str = "assistant.daily_per_staff";
/// Days a conversation is kept after its last message.
pub const RETENTION_KEY: &str = "assistant.retention_days";
/// The notice Staff accept before the first question; raise it when the
/// notice says something new, and everyone accepts again.
pub const NOTICE_VERSION: i64 = 1;
/// The back-office page.
pub const PAGE: &str = "/admin/assistant";

const PRUNE: &str = "assistant.prune";
/// Call rows are kept this long (the usage page and the monthly cap).
const CALLS_KEEP_DAYS: i64 = 400;

const PERMISSIONS: &[Permission] = &[
    Permission::new(USE, "Ask the AI assistant").thai("ใช้ผู้ช่วย AI"),
    Permission::new(
        MANAGE,
        "Turn the AI assistant on or off, set its limits and see its usage",
    )
    .thai("เปิดปิดผู้ช่วย AI ตั้งงบและดูการใช้งาน"),
];

/// The built-in Assistant Module.
#[derive(Clone)]
pub struct Assistant {
    model: Option<Arc<dyn ChatModel>>,
}

impl core::fmt::Debug for Assistant {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let model = self.model.as_ref().map(|m| m.id());
        f.debug_struct("Assistant").field("model", &model).finish()
    }
}

impl Assistant {
    /// The Assistant answering with `model`.
    pub fn new(model: impl ChatModel) -> Self {
        Self {
            model: Some(Arc::new(model)),
        }
    }

    /// The Assistant with no model yet: every page says it is not
    /// connected, and nothing is sent anywhere.
    pub fn unconnected() -> Self {
        Self { model: None }
    }
}

impl Module for Assistant {
    fn name(&self) -> &'static str {
        NAME
    }

    fn register(&self, r: &mut ModuleRegistrar) {
        for p in PERMISSIONS {
            r.permission(*p);
        }
        r.migration(
            "0001_assistant",
            include_str!("../../../migrations/assistant/0001_assistant.sql"),
        )
        .migration(
            "0002_data",
            include_str!("../../../migrations/assistant/0002_data.sql"),
        )
        .migration(
            "0003_proposals",
            include_str!("../../../migrations/assistant/0003_proposals.sql"),
        )
        .messages(texts::TEXTS)
        .setting(
            ENABLED_KEY,
            SettingKind::Boolean,
            "0",
            MANAGE,
            "assistant.set.enabled",
            "assistant.set.enabled_help",
        )
        .setting(
            DATA_KEY,
            SettingKind::Boolean,
            "0",
            MANAGE,
            "assistant.set.data",
            "assistant.set.data_help",
        )
        .setting(
            ACTIONS_KEY,
            SettingKind::Boolean,
            "0",
            MANAGE,
            "assistant.set.actions",
            "assistant.set.actions_help",
        )
        .setting(
            PSEUDONYMS_KEY,
            SettingKind::Boolean,
            "1",
            MANAGE,
            "assistant.set.pseudonyms",
            "assistant.set.pseudonyms_help",
        )
        .number_setting(
            CAP_KEY,
            "5",
            NumberRange::new(0, 1_000),
            MANAGE,
            "assistant.set.cap",
            "assistant.set.cap_help",
        )
        .number_setting(
            DAILY_KEY,
            "50",
            NumberRange::new(1, 500),
            MANAGE,
            "assistant.set.daily",
            "assistant.set.daily_help",
        )
        .number_setting(
            RETENTION_KEY,
            "30",
            NumberRange::new(1, 365),
            MANAGE,
            "assistant.set.retention",
            "assistant.set.retention_help",
        )
        .job(JobSpec::scheduled(PRUNE, "23 3 * * *"), prune);
        tools_kernel::register(r);
        actions_kernel::register(r);
        let m = self.model.clone();
        r.back_office_page_in(
            NavGroup::Daily,
            USE,
            "/assistant",
            "assistant.nav",
            90,
            get(pages::shown_with(m.clone(), false)),
        )
        .nav_icon("/assistant", crate::Icon::Message)
        .back_office(
            USE,
            "/assistant/panel",
            get(pages::shown_with(m.clone(), true)),
        )
        .back_office(USE, "/assistant/notice", post(pages::notice))
        .back_office(USE, "/assistant/new", post(pages::new_conversation))
        .back_office(USE, "/assistant/ask", post(pages::ask_with(m.clone())))
        .back_office(USE, "/assistant/step", post(pages::step_with(m)))
        .back_office(
            USE,
            "/assistant/proposals/{id}/confirm",
            post(proposals::confirm),
        )
        .back_office(
            USE,
            "/assistant/proposals/{id}/cancel",
            post(proposals::cancel),
        );
    }
}

/// The daily Job: deletes conversations past the retention.
async fn prune(cx: crate::JobContext, _job: crate::manifest::Job) -> crate::Result<()> {
    let days = match cx.settings().get(RETENTION_KEY).await? {
        crate::SettingValue::Number(n) => n,
        _ => 30,
    };
    let now = cx.services.now_ms();
    let day = 86_400_000;
    store::prune(&cx.services, now - days * day, now - CALLS_KEEP_DAYS * day).await?;
    Ok(())
}

/// The data tools `staff` may call now: none while `assistant.data_enabled`
/// is off, else those whose Permission they hold.
pub(crate) async fn data_tools<'a>(
    s: &'a crate::PageState,
    staff: &crate::CurrentStaff,
) -> Vec<&'a AssistantTool> {
    let on = matches!(
        s.settings().get(DATA_KEY).await,
        Ok(crate::SettingValue::Bool(true))
    );
    match on {
        false => Vec::new(),
        true => s
            .deployment()
            .assistant_parts()
            .tools
            .iter()
            .map(|(_, t)| t)
            .filter(|t| staff.can(t.permission))
            .collect(),
    }
}

/// The actions `staff` may have proposed now: none while
/// `assistant.actions_enabled` is off, else those whose Permission they
/// hold.
pub(crate) async fn actions_for<'a>(
    s: &'a crate::PageState,
    staff: &crate::CurrentStaff,
) -> Vec<&'a AssistantAction> {
    let on = matches!(
        s.settings().get(ACTIONS_KEY).await,
        Ok(crate::SettingValue::Bool(true))
    );
    match on {
        false => Vec::new(),
        true => s
            .deployment()
            .assistant_parts()
            .actions
            .iter()
            .map(|(_, a)| a)
            .filter(|a| staff.can(a.permission))
            .collect(),
    }
}
