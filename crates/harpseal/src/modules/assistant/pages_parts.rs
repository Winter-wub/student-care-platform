//! Pieces the full page and the dock share: the gate (switched off, not
//! connected, notice not accepted), the conversation with its form, the
//! month's usage for managers, and the dock itself in the layout.

use maud::{Markup, html};

use super::store::{self, Conversation, Stored};
use super::view::{self, LOG_ID};
use super::{CAP_KEY, ENABLED_KEY, MANAGE, NOTICE_VERSION, PAGE, limits, turn};
use crate::{CurrentStaff, PageState, Result, SettingValue};

/// What stands between the Staff member and a question.
pub(crate) enum Gate {
    /// They may ask.
    Open,
    /// The catalog key of why not (off, not connected).
    Closed(&'static str),
    /// They must accept the notice first.
    Notice,
}

/// The gate for `staff`.
pub(crate) async fn gate(s: &PageState, staff: &CurrentStaff, has_model: bool) -> Result<Gate> {
    if !limits::enabled(&s.settings()).await {
        return Ok(Gate::Closed(limits::Stop::Off.key()));
    }
    if !has_model {
        return Ok(Gate::Closed(limits::Stop::NoModel.key()));
    }
    match store::notice_accepted(&s.services, &staff.id, NOTICE_VERSION).await? {
        true => Ok(Gate::Open),
        false => Ok(Gate::Notice),
    }
}

/// Whether the layout shows the dock: the Module is registered and on.
pub(crate) async fn dock_on(s: &PageState) -> bool {
    let settings = s.settings();
    settings.spec(ENABLED_KEY).is_some() && limits::enabled(&settings).await
}

/// The dock on every back-office page but the Assistant's own: a
/// disclosure that loads the panel the first time it opens.
pub(crate) fn dock(label: &str, here: &str) -> Markup {
    let src = format!("{PAGE}/panel?path={}", urlencode(here));
    html! {
        details class="as-dock" hx-get=(src) hx-trigger="toggle once"
            hx-target="find .as-dock-body" {
            summary class="as-dock-btn" { (label) }
            div class="as-dock-body" { p class="muted" { "…" } }
        }
    }
}

/// The notice and its accept button.
pub(crate) fn notice(t: &dyn Fn(&str) -> String, back: &str, csrf: &str) -> Markup {
    html! {
        div class="card as-notice" {
            h2 { (t("assistant.notice.title")) }
            @for line in t("assistant.notice.body").lines() { p { (line) } }
            form method="post" action=(format!("{PAGE}/notice")) {
                (view::csrf_field(csrf))
                input type="hidden" name="back" value=(back);
                button type="submit" { (t("assistant.notice.accept")) }
            }
        }
    }
}

/// The conversation `conv` (or none yet) and the question form.
pub(crate) fn chat(
    t: &dyn Fn(&str) -> String,
    conv: Option<&Conversation>,
    msgs: &[Stored],
    aliases: &view::Aliases,
    cards: &view::Cards<'_>,
    page: Option<&str>,
    csrf: &str,
) -> Markup {
    let id = conv.map_or("", |c| c.id.as_str());
    html! {
        div class="as-chat" {
            div id=(LOG_ID) class="as-log" aria-live="polite" {
                (view::log(msgs, aliases, cards))
                @if turn::pending(msgs) && !id.is_empty() {
                    (view::pending(id, page, &t("assistant.thinking"), &t("assistant.continue"), csrf))
                }
            }
            form class="as-form" method="post" action=(format!("{PAGE}/ask"))
                hx-post=(format!("{PAGE}/ask")) hx-target=(format!("#{LOG_ID}"))
                hx-swap="beforeend" hx-on--after-request="if(event.detail.successful)this.reset()" {
                (view::csrf_field(csrf))
                (view::conv_field(id, false))
                input type="hidden" name="page" value=(page.unwrap_or(""));
                label class="visually-hidden" for="assistant-q" { (t("assistant.question_label")) }
                textarea id="assistant-q" name="q" rows="2" maxlength="1000" required
                    placeholder=(t("assistant.placeholder")) {}
                div class="as-actions" {
                    button type="submit" { (t("assistant.ask")) }
                }
            }
            p class="as-warn muted" { (t("assistant.warning")) }
        }
    }
}

/// The month's usage, for Staff holding `assistant.manage`.
pub(crate) async fn usage(s: &PageState, staff: &CurrentStaff) -> Result<Option<Markup>> {
    let t = |k: &str| s.catalog.t(&staff.locale, k);
    if !staff.can(MANAGE) {
        return Ok(None);
    }
    let (calls, input, output, cost) =
        store::usage_since(&s.services, limits::month_start(s.services.now_ms())).await?;
    let cap = match s.settings().get(CAP_KEY).await? {
        SettingValue::Number(n) => n,
        _ => 0,
    };
    let usd = format!("{}.{:04}", cost / 1_000_000, (cost % 1_000_000) / 100);
    Ok(Some(html! {
        section class="card as-usage" {
            h2 { (t("assistant.usage.title")) }
            dl class="cols" {
                div { dt { (t("assistant.usage.calls")) } dd { (crate::ui::number(calls)) } }
                div { dt { (t("assistant.usage.tokens")) }
                      dd { (crate::ui::number(input)) " / " (crate::ui::number(output)) } }
                div { dt { (t("assistant.usage.cost")) } dd { "$" (usd) } }
                div { dt { (t("assistant.usage.cap")) } dd { "$" (cap) } }
            }
        }
    }))
}

/// Percent-encodes everything but ASCII letters, digits and `-._~/`.
pub(crate) fn urlencode(s: &str) -> String {
    s.bytes()
        .map(
            |b| match b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
                true => (b as char).to_string(),
                false => format!("%{b:02X}"),
            },
        )
        .collect()
}
