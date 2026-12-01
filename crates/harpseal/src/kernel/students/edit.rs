//! `GET|POST /admin/students/{id}/edit` and `POST .../override`
//! ("ใช้ค่าจากทะเบียน"). Invalid input re-renders the form (422) with a
//! message per field and writes nothing.

use axum::Form;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use maud::{Markup, html};

use super::form::{FormErrors, FormMap, attr_input, parse_edit, rendered};
use super::read::{self, StudentRow};
use super::view::View;
use super::{attribute_field, service};
use crate::config::AttributeType;
use crate::{Actor, AppState, CurrentStaff, Error, RequestCtx};

pub(super) async fn form(
    State(s): State<AppState>,
    staff: CurrentStaff,
    Path(id): Path<String>,
) -> Response {
    let v = View::new(&s, &staff);
    match read::student(&s.services, &id).await {
        Ok(Some(row)) => {
            let values = rendered(&s.config.roster, &row.fields);
            render(&v, &row, &values, &FormErrors::new(), StatusCode::OK)
        }
        Ok(None) => v.not_found(),
        Err(e) => v.error(&e),
    }
}

pub(super) async fn submit(
    State(s): State<AppState>,
    staff: CurrentStaff,
    ctx: RequestCtx,
    Path(id): Path<String>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Response {
    let v = View::new(&s, &staff);
    let row = match read::student(&s.services, &id).await {
        Ok(Some(row)) => row,
        Ok(None) => return v.not_found(),
        Err(e) => return v.error(&e),
    };
    let values: FormMap = pairs.into_iter().collect();
    let detail = format!("/admin/students/{id}");
    let edit = format!("{detail}/edit");
    // The form must have been rendered from what is stored now; otherwise
    // its untouched fields would write back stale values.
    let version = values.get("version").cloned().unwrap_or_default();
    if version != row.version() {
        return v.redirect(&edit, false, "kernel.students.conflict");
    }
    let fields = match parse_edit(&s.config.roster, &row.fields, &values) {
        Ok(f) => f,
        Err(errors) => {
            return render(&v, &row, &values, &errors, StatusCode::UNPROCESSABLE_ENTITY);
        }
    };
    let actor = Actor::staff(&staff);
    let saved =
        service::update_with_status(&s.deployment, &id, &fields, Some(&version), &actor, &ctx);
    match saved.await {
        Ok((changed, ..)) if changed.is_empty() => {
            v.redirect(&detail, true, "kernel.students.no_change")
        }
        // Left by the attribute: say so, and when a notice did not arrive.
        Ok((_, Some("left"), c)) if c.revoked > c.notified => {
            v.redirect(&detail, true, "kernel.students.saved_left_unnotified")
        }
        Ok((_, Some("left"), _)) => v.redirect(&detail, true, "kernel.students.saved_left"),
        Ok(_) => v.redirect(&detail, true, "kernel.students.saved"),
        Err(Error::Conflict(_)) => v.redirect(&edit, false, "kernel.students.conflict"),
        Err(Error::Invalid(_)) => v.not_found(),
        Err(e) => v.error(&e),
    }
}

/// "ใช้ค่าจากทะเบียน": the button sits inside the edit form and names the
/// field in `field`; the other fields are ignored.
pub(super) async fn clear(
    State(s): State<AppState>,
    staff: CurrentStaff,
    ctx: RequestCtx,
    Path(id): Path<String>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Response {
    let v = View::new(&s, &staff);
    let field = pairs
        .into_iter()
        .rev()
        .find(|(k, _)| k == "field")
        .map(|(_, f)| f)
        .unwrap_or_default();
    let edit = format!("/admin/students/{id}/edit");
    let actor = Actor::staff(&staff);
    match service::clear_override(&s.deployment, &id, &field, &actor, &ctx).await {
        Ok(()) => v.redirect(&edit, true, "kernel.students.override_cleared"),
        Err(Error::Conflict(_)) => v.redirect(&edit, false, "kernel.students.conflict"),
        Err(Error::Invalid(_)) => v.not_found(),
        Err(e) => v.error(&e),
    }
}

/// One labelled field: override badge, the input, its error and, when
/// overridden, the "ใช้ค่าจากทะเบียน" button.
struct Field<'a> {
    input: String,
    override_key: String,
    label: &'a str,
    control: Markup,
}

fn render(
    v: &View<'_>,
    row: &StudentRow,
    values: &FormMap,
    errors: &FormErrors,
    status: StatusCode,
) -> Response {
    let value = |k: &str| values.get(k).cloned().unwrap_or_default();
    let text_input = |name: &str, kind: &str| {
        let err = errors.contains_key(name);
        html! {
            input id=(name) name=(name) type=(kind) value=(value(name))
                aria-invalid=[err.then_some("true")]
                aria-describedby=[err.then(|| format!("{name}-error"))];
        }
    };
    let (t_name, t_email, t_locale, t_status) = (
        v.t("kernel.students.name"),
        v.t("kernel.students.email"),
        v.t("kernel.students.locale"),
        v.t("kernel.students.status"),
    );
    let mut locales: Vec<String> = vec!["th".into(), "en".into()];
    for l in [v.s.config.default_locale.0.clone(), value("locale")] {
        if !l.is_empty() && !locales.contains(&l) {
            locales.push(l);
        }
    }
    let current_locale = value("locale");
    let mut fields = vec![
        Field {
            input: "display_name".into(),
            override_key: "display_name".into(),
            label: &t_name,
            control: text_input("display_name", "text"),
        },
        Field {
            input: "email".into(),
            override_key: "email".into(),
            label: &t_email,
            control: text_input("email", "email"),
        },
        Field {
            input: "status".into(),
            override_key: "status".into(),
            label: &t_status,
            control: html! { p id="status" { (v.status_chip(&row.status)) } },
        },
        Field {
            input: "locale".into(),
            override_key: "locale".into(),
            label: &t_locale,
            control: html! {
                select id="locale" name="locale"
                    aria-invalid=[errors.contains_key("locale").then_some("true")]
                    aria-describedby=[errors.contains_key("locale").then_some("locale-error")] {
                    @for l in &locales {
                        option value=(l) selected[*l == current_locale] { (l) }
                    }
                }
            },
        },
    ];
    for (key, spec) in v.s.config.roster.attributes_in_order() {
        let name = attr_input(key);
        let control = match spec.kind {
            AttributeType::Enum => {
                let cur = value(&name);
                let err = errors.contains_key(&name);
                html! {
                    select id=(name) name=(name) aria-invalid=[err.then_some("true")]
                        aria-describedby=[err.then(|| format!("{name}-error"))] {
                        @if spec.may_be_empty() || cur.is_empty() { option value="" { "-" } }
                        // A stored value no longer listed stays as it is.
                        @if !cur.is_empty() && !spec.values.contains(&cur) {
                            option value=(cur) selected { (cur) }
                        }
                        @for opt in &spec.values {
                            option value=(opt) selected[*opt == cur] { (v.value_label(spec, opt)) }
                        }
                    }
                }
            }
            AttributeType::Date => text_input(&name, "date"),
            AttributeType::Integer | AttributeType::Number => html! {
                (text_input(&name, "text"))
                @if let Some(range) = spec.range_text() { " " span class="muted" { (range) } }
            },
            _ => text_input(&name, "text"),
        };
        // `optional_when` / `required_when`: when the field may be empty.
        let control = match condition_hint(v, spec) {
            Some(hint) => html! { (control) p class="muted" { (hint) } },
            None => control,
        };
        // `left_when`: which values make the Student left, and what follows.
        let control = match left_hint(v, key) {
            Some(hint) => {
                html! { (control) p class="muted" id=(format!("{name}-left")) { (hint) } }
            }
            None => control,
        };
        fields.push(Field {
            input: name,
            override_key: attribute_field(key),
            label: v.label(key, spec),
            control,
        });
    }
    let title = format!(
        "{} · {}",
        v.t("kernel.students.edit"),
        row.fields.display_name
    );
    let clear_action = format!("/admin/students/{}/override", row.id);
    let body = html! {
        h1 { (title) }
        @if !errors.is_empty() {
            div class="flash err" role="alert" { (v.t("kernel.students.fix_errors")) }
        }
        form method="post" action=(format!("/admin/students/{}/edit", row.id)) class="card" {
            (v.staff.csrf_field())
            input type="hidden" name="version" value=(row.version());
            // Enter in a field submits the first submit button: make it Save.
            button class="sr-default" type="submit" tabindex="-1" aria-hidden="true" { (v.t("kernel.students.save")) }
            p class="muted" { (v.t("kernel.students.override_help")) }
            div class="field" {
                label { (v.t("kernel.students.code")) }
                p class="code" { span class="id" { (row.code) } " " span class="muted" { "(" (v.t("kernel.students.code_readonly")) ")" } }
            }
            @for f in &fields {
                @let overridden = row.overrides.contains(&f.override_key);
                div class="field" {
                    label for=(f.input) {
                        (f.label)
                        @if overridden { " " span class="chip override" { (v.t("kernel.students.override")) } }
                    }
                    (f.control)
                    @if let Some(key) = errors.get(&f.input) {
                        // Tied to its input (#129); the summary above announces.
                        p class="field-error" id=(format!("{}-error", f.input)) { (v.t(key)) }
                    }
                    @if overridden {
                        button class="link" type="submit" formaction=(clear_action)
                            name="field" value=(f.override_key) formnovalidate {
                            (v.t("kernel.students.use_roster"))
                        }
                    }
                }
            }
            div class="actions" {
                button type="submit" { (v.t("kernel.students.save")) }
                a class="btn secondary" href=(format!("/admin/students/{}", row.id)) { (v.t("kernel.students.cancel")) }
            }
        }
    };
    v.page(status, &title, body)
}

/// "เว้นว่างได้เมื่อ …" / "ต้องกรอกเมื่อ …" for an attribute required only
/// for some Students.
fn condition_hint(v: &View<'_>, spec: &crate::config::AttributeSpec) -> Option<String> {
    let roster = &v.s.config.roster;
    let text = spec.condition_text(roster, &v.staff.locale, &v.s.config.default_locale)?;
    let key = if spec.optional_when.is_empty() {
        "kernel.students.required_when"
    } else {
        "kernel.students.optional_when"
    };
    Some(crate::kernel::text::fill(
        &v.t(key),
        &[("condition", &text)],
    ))
}

/// "ถ้าเลือก … บัญชีแชท…จะถูกยกเลิกการผูก" under the attribute `[roster]
/// left_when` names: its values make the Student left.
fn left_hint(v: &View<'_>, key: &str) -> Option<String> {
    let roster = &v.s.config.roster;
    roster.left_when.get(key)?;
    let text = roster.left_when_text(&v.staff.locale, &v.s.config.default_locale)?;
    Some(crate::kernel::text::fill(
        &v.t("kernel.students.left_when_hint"),
        &[("condition", &text)],
    ))
}
