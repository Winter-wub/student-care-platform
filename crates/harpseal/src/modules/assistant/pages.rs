//! Routes under `/admin/assistant` (Permission `assistant.use`): the
//! page, the dock's panel, accepting the notice, a new conversation, a
//! question and a step. HTMX requests get fragments; without JS every
//! POST answers with a redirect back to the page.

use std::sync::Arc;

use axum::Form;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use maud::{Markup, html};
use serde::Deserialize;

use super::model::ChatModel;
use super::pages_parts::{self, Gate};
use super::store::{self, NewMessage};
use super::turn::{self, Step};
use super::view;
use super::{NOTICE_VERSION, PAGE, limits};
use crate::{AppState, CurrentStaff, RequestCtx};

/// Longest question, in characters.
const MAX_QUESTION: usize = 1_000;
/// Conversations listed on the page.
const RECENT: i64 = 20;

type Model = Option<Arc<dyn ChatModel>>;

#[derive(Debug, Default, Deserialize)]
pub(super) struct Shown {
    #[serde(default)]
    c: String,
    #[serde(default)]
    path: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct AskForm {
    #[serde(default)]
    q: String,
    #[serde(default)]
    c: String,
    #[serde(default)]
    page: String,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct BackForm {
    #[serde(default)]
    back: String,
}

fn htmx(h: &HeaderMap) -> bool {
    h.contains_key("hx-request")
}

fn fragment(m: Markup) -> Response {
    (StatusCode::OK, Html(m.into_string())).into_response()
}

fn see(to: &str) -> Response {
    crate::auth::redirect(&HeaderMap::new(), to, None)
}

fn back_office_path(p: &str) -> Option<&str> {
    let ok = (p == "/admin" || p.starts_with("/admin/")) && !p.contains("//");
    ok.then_some(p)
}

fn tr<'a>(s: &'a AppState, staff: &'a CurrentStaff) -> impl Fn(&str) -> String + 'a {
    move |k| s.catalog.t(&staff.locale, k)
}

fn error(s: &AppState, staff: &CurrentStaff, e: &crate::Error) -> Response {
    crate::ui::service_error(s, staff, e)
}

/// `GET /admin/assistant[?c=<conversation>]`.
async fn page(
    State(s): State<AppState>,
    staff: CurrentStaff,
    Query(q): Query<Shown>,
    model: Model,
) -> Response {
    match page_body(&s, &staff, &q, model.is_some(), false).await {
        Ok(body) => {
            let title = tr(&s, &staff)("assistant.title");
            let page = crate::ui::back_office(&s, &staff, &title, body);
            (StatusCode::OK, Html(page.into_string())).into_response()
        }
        Err(e) => error(&s, &staff, &e),
    }
}

/// `GET /admin/assistant/panel?path=<page>`: the dock's content.
async fn panel(
    State(s): State<AppState>,
    staff: CurrentStaff,
    Query(q): Query<Shown>,
    model: Model,
) -> Response {
    match page_body(&s, &staff, &q, model.is_some(), true).await {
        Ok(body) => fragment(body),
        Err(e) => error(&s, &staff, &e),
    }
}

async fn page_body(
    s: &AppState,
    staff: &CurrentStaff,
    q: &Shown,
    has_model: bool,
    compact: bool,
) -> crate::Result<Markup> {
    let t = tr(s, staff);
    let page = back_office_path(&q.path);
    let usage = match compact {
        true => None,
        false => pages_parts::usage(s, staff).await?,
    };
    let head = html! {
        @if !compact { h1 { (t("assistant.title")) } p class="muted" { (t("assistant.lead")) } }
        @if compact { p class="as-full" { a href=(PAGE) { (t("assistant.open_full")) } } }
    };
    let back = match compact {
        true => page.unwrap_or(PAGE),
        false => PAGE,
    };
    let main = match pages_parts::gate(s, staff, has_model).await? {
        Gate::Closed(key) => html! { div class="card" { p role="status" { (t(key)) } } },
        Gate::Notice => pages_parts::notice(&t, back, staff.csrf_token()),
        Gate::Open => {
            let recent = store::recent(&s.services, &staff.id, RECENT).await?;
            let current = match q.c.as_str() {
                "" => recent.first().cloned(),
                c => store::conversation(&s.services, &staff.id, c).await?,
            };
            let (msgs, aliases, proposals) = match &current {
                Some(c) => (
                    store::messages(&s.services, &c.id).await?,
                    store::aliases(&s.services, &c.id).await?,
                    super::proposals::for_conversation(&s.services, &c.id).await?,
                ),
                None => (Vec::new(), Vec::new(), Vec::new()),
            };
            let cards = view::Cards {
                proposals: &proposals,
                now: s.services.now_ms(),
                aliases: &aliases,
                csrf: staff.csrf_token(),
            };
            html! {
                form method="post" action=(format!("{PAGE}/new")) class="as-new" {
                    (view::csrf_field(staff.csrf_token()))
                    input type="hidden" name="back" value=(back);
                    button type="submit" class="secondary" { (t("assistant.new")) }
                }
                (pages_parts::chat(&t, current.as_ref(), &msgs, &aliases, &cards, page, staff.csrf_token()))
                @if !compact { (history(&t, &recent, current.as_ref().map(|c| c.id.as_str()))) }
            }
        }
    };
    Ok(html! { (head) (main) @if let Some(u) = usage { (u) } })
}

fn history(
    t: &dyn Fn(&str) -> String,
    recent: &[store::Conversation],
    current: Option<&str>,
) -> Markup {
    html! {
        section class="as-history" {
            h2 { (t("assistant.history")) }
            @if recent.is_empty() { p class="muted" { (t("assistant.history_empty")) } }
            ul class="list" {
                @for c in recent {
                    li {
                        a href=(format!("{PAGE}?c={}", c.id))
                            aria-current=[(current == Some(c.id.as_str())).then_some("page")] {
                            (c.title)
                        }
                    }
                }
            }
        }
    }
}

/// `POST /admin/assistant/notice`: accepts the notice.
pub(super) async fn notice(
    State(s): State<AppState>,
    staff: CurrentStaff,
    Form(f): Form<BackForm>,
) -> Response {
    if let Err(e) = store::accept_notice(&s.services, &staff.id, NOTICE_VERSION).await {
        return error(&s, &staff, &e);
    }
    see(back_office_path(&f.back).unwrap_or(PAGE))
}

/// `POST /admin/assistant/new`: the next question starts a new
/// conversation (nothing is stored until it is asked).
pub(super) async fn new_conversation(headers: HeaderMap, Form(f): Form<BackForm>) -> Response {
    let to = back_office_path(&f.back).unwrap_or(PAGE);
    match htmx(&headers) && to != PAGE {
        // In the dock: an empty conversation, in place.
        true => fragment(html! { (view::conv_field("", true)) }),
        false => see(&format!("{PAGE}?c=new")),
    }
}

/// The question handler, with the Module's model.
pub(super) fn ask_with(
    model: Model,
) -> impl Fn(State<AppState>, CurrentStaff, HeaderMap, Form<AskForm>) -> AskFuture + Clone + Send + Sync
{
    move |state, staff, headers, form| Box::pin(ask(state, staff, headers, form, model.clone()))
}

/// The step handler, with the Module's model.
pub(super) fn step_with(
    model: Model,
) -> impl Fn(State<AppState>, CurrentStaff, RequestCtx, HeaderMap, Form<AskForm>) -> AskFuture
+ Clone
+ Send
+ Sync {
    move |state, staff, ctx, headers, form| {
        Box::pin(step(state, staff, ctx, headers, form, model.clone()))
    }
}

/// What the two handlers return.
pub(super) type AskFuture = std::pin::Pin<Box<dyn Future<Output = Response> + Send>>;

/// The page handler and the panel, with the Module's model.
pub(super) fn shown_with(
    model: Model,
    panel_only: bool,
) -> impl Fn(State<AppState>, CurrentStaff, Query<Shown>) -> AskFuture + Clone + Send + Sync {
    move |state, staff, q| match panel_only {
        true => Box::pin(panel(state, staff, q, model.clone())),
        false => Box::pin(page(state, staff, q, model.clone())),
    }
}

fn alert(text: &str) -> Response {
    fragment(html! { p class="as-msg as-error" role="alert" { (text) } })
}

async fn ask(
    State(s): State<AppState>,
    staff: CurrentStaff,
    headers: HeaderMap,
    Form(f): Form<AskForm>,
    model: Model,
) -> Response {
    let t = tr(&s, &staff);
    let q = f.q.trim();
    let refuse = |key: &str| match htmx(&headers) {
        true => alert(&t(key)),
        false => see(PAGE),
    };
    if q.is_empty() {
        return refuse("assistant.blank");
    }
    if q.chars().count() > MAX_QUESTION {
        return refuse("assistant.too_long");
    }
    let run = async {
        if !matches!(
            pages_parts::gate(&s, &staff, model.is_some()).await?,
            Gate::Open
        ) {
            return Ok(Err("assistant.stop.off"));
        }
        let settings = s.settings();
        let stop = limits::may_ask(&s.services, &settings, &staff.id, model.is_some()).await?;
        if let Some(stop) = stop {
            return Ok(Err(stop.key()));
        }
        let existing = match f.c.as_str() {
            "" | "new" => None,
            c => store::conversation(&s.services, &staff.id, c).await?,
        };
        let (conv, created) = match existing {
            Some(c) => (c.id, false),
            None => {
                let title: String = q.chars().take(60).collect();
                (store::create(&s.services, &staff.id, &title).await?, true)
            }
        };
        store::append(&s.services, &conv, NewMessage::plain("user", q)).await?;
        Ok::<_, crate::Error>(Ok((conv, created)))
    };
    let (conv, created) = match run.await {
        Ok(Ok(v)) => v,
        Ok(Err(key)) => return refuse(key),
        Err(e) => return error(&s, &staff, &e),
    };
    if !htmx(&headers) {
        return see(&format!("{PAGE}?c={conv}"));
    }
    let page = back_office_path(&f.page);
    fragment(html! {
        (view::question(q))
        (view::pending(&conv, page, &t("assistant.thinking"), &t("assistant.continue"), staff.csrf_token()))
        @if created { (view::conv_field(&conv, true)) }
    })
}

async fn step(
    State(s): State<AppState>,
    staff: CurrentStaff,
    ctx: RequestCtx,
    headers: HeaderMap,
    Form(f): Form<AskForm>,
    model: Model,
) -> Response {
    let t = tr(&s, &staff);
    let conv = match store::conversation(&s.services, &staff.id, &f.c).await {
        Ok(Some(c)) => c,
        Ok(None) => return (StatusCode::NOT_FOUND, Html(String::new())).into_response(),
        Err(e) => return error(&s, &staff, &e),
    };
    let page = back_office_path(&f.page);
    let outcome = match &model {
        Some(m) => turn::step(&s, &staff, m.as_ref(), &conv, page, &ctx).await,
        None => Ok(Step::Answer(t(limits::Stop::NoModel.key()))),
    };
    let outcome = match outcome {
        Ok(o) => o,
        Err(e) => return error(&s, &staff, &e),
    };
    if !htmx(&headers) {
        return see(&format!("{PAGE}?c={}", conv.id));
    }
    let shown = async {
        let a = store::aliases(&s.services, &conv.id).await?;
        let p = super::proposals::for_conversation(&s.services, &conv.id).await?;
        Ok::<_, crate::Error>((a, p))
    };
    let (aliases, proposals) = match shown.await {
        Ok(v) => v,
        Err(e) => return error(&s, &staff, &e),
    };
    let cards = view::Cards {
        proposals: &proposals,
        now: s.services.now_ms(),
        aliases: &aliases,
        csrf: staff.csrf_token(),
    };
    match outcome {
        Step::Idle => fragment(html! {}),
        Step::Answer(text) => fragment(view::answer(&text, &aliases)),
        Step::Progress(notes) => fragment(html! {
            (view::notes(&notes, &cards))
            (view::pending(&conv.id, page, &t("assistant.thinking"), &t("assistant.continue"), staff.csrf_token()))
        }),
    }
}
