//! Setup for the Assistant tests: a Deployment with the Assistant on a
//! [`ScriptedModel`], Staff Roles with and without its Permissions, and
//! HTMX requests as the dock sends them.

#![allow(dead_code)]

use axum::body::Body;
use harpseal::modules::assistant::{Assistant, ChatRequest, Role};
use harpseal::{Deployment, DeploymentConfig, Module, RequestCtx};
use harpseal_testing::{Browser, Harness, ScriptedModel, TestApp, TestResponse};
use http::Request;

pub const PASSWORD: &str = "kelp forest at dawn";

pub const CONFIG: &str = r#"
name = "Seal Bay University (assistant)"
default_locale = "th"
utc_offset = "+07:00"

[roles]
Manager = ["assistant.use", "assistant.manage", "kernel.roster.import", "kernel.setting.edit"]
Importer = ["assistant.use", "kernel.roster.import"]
Asker = ["assistant.use"]
Viewer = ["kernel.student.view"]
"#;

pub fn config() -> DeploymentConfig {
    DeploymentConfig::from_toml(CONFIG).expect("CONFIG is valid")
}

pub struct Setup {
    pub h: Harness,
    pub app: TestApp,
    pub model: ScriptedModel,
}

impl Setup {
    pub fn d(&self) -> &Deployment {
        self.app.deployment()
    }

    /// Saves setting `key` as the system would.
    pub async fn set(&self, key: &str, value: &str) {
        self.d()
            .save_setting_as_system(key, value, &RequestCtx::default())
            .await
            .expect("setting saves");
    }

    /// A Staff member holding `role`, signed in.
    pub async fn staff(&self, role: &str) -> Browser<'_> {
        let email = format!("{}@sealbay.example", role.to_lowercase());
        self.h.create_staff(&email, PASSWORD, &[role]).await;
        let b = self.app.browser();
        assert_eq!(b.login(&email, PASSWORD).await.status, 303);
        b
    }

    /// [`Setup::staff`] who accepted the notice, on the Assistant's page.
    pub async fn ready(&self, role: &str) -> Browser<'_> {
        let b = self.staff(role).await;
        assert_eq!(b.get("/admin/assistant").await.status, 200);
        assert_eq!(
            b.post("/admin/assistant/notice", "back=%2Fadmin%2Fassistant")
                .await
                .status,
            303
        );
        b
    }
}

/// Boots with the Assistant on a fresh [`ScriptedModel`] plus `extra`
/// Modules, the switch on unless `off`.
pub async fn boot_with(
    extra: Vec<Box<dyn FnOnce(harpseal::DeploymentBuilder) -> harpseal::DeploymentBuilder>>,
    on: bool,
) -> Setup {
    let h = Harness::new();
    let model = ScriptedModel::new();
    let mut b = h
        .builder()
        .config(config())
        .module(Assistant::new(model.clone()));
    for f in extra {
        b = f(b);
    }
    let d = b.build().expect("the Deployment builds");
    let app = h.boot(d).await;
    let s = Setup { h, app, model };
    if on {
        s.set("assistant.enabled", "1").await;
    }
    s
}

/// Boots with the Assistant on, and nothing else.
pub async fn boot() -> Setup {
    boot_with(Vec::new(), true).await
}

/// A builder step adding Module `m`.
pub fn with(
    m: impl Module + 'static,
) -> Box<dyn FnOnce(harpseal::DeploymentBuilder) -> harpseal::DeploymentBuilder> {
    Box::new(move |b| b.module(m))
}

/// `POST path` as HTMX sends it: the CSRF header, `HX-Request`.
pub async fn hx_post(b: &Browser<'_>, path: &str, form: &str) -> TestResponse {
    let token = b.csrf().unwrap_or_default();
    let req = Request::post(path)
        .header("content-type", "application/x-www-form-urlencoded")
        .header("x-csrf-token", token)
        .header("hx-request", "true")
        .body(Body::from(form.to_string()))
        .expect("valid request");
    b.send(req).await
}

/// The conversation id the first question's fragment swapped in.
pub fn conv_of(fragment: &str) -> String {
    let k = "id=\"assistant-c\" name=\"c\" value=\"";
    let at = fragment
        .find(k)
        .expect("the fragment carries the conversation")
        + k.len();
    fragment[at..at + fragment[at..].find('"').unwrap()].to_string()
}

/// Asks `q` in a new conversation; returns its id.
pub async fn ask(b: &Browser<'_>, q: &str) -> String {
    let r = hx_post(
        b,
        "/admin/assistant/ask",
        &format!("q={}&page=%2Fadmin", harpseal_testing::urlencode(q)),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(
        r.body.contains("hx-post=\"/admin/assistant/step\""),
        "{}",
        r.body
    );
    conv_of(&r.body)
}

/// One step of conversation `c`.
pub async fn step(b: &Browser<'_>, c: &str) -> TestResponse {
    hx_post(b, "/admin/assistant/step", &format!("c={c}&page=%2Fadmin")).await
}

/// The system message of request `r`.
pub fn system(r: &ChatRequest) -> &str {
    let m = &r.messages[0];
    assert_eq!(m.role, Role::System);
    &m.content
}

/// The `action` of every `<form method="post">` in `body` that carries no
/// `_csrf` field: such a form, posted as it is (no HTMX, or before HTMX
/// loads), is refused as "form expired".
pub fn forms_without_csrf(body: &str) -> Vec<String> {
    body.split("<form")
        .skip(1)
        .filter(|f| {
            f.split('>')
                .next()
                .unwrap_or("")
                .contains("method=\"post\"")
        })
        .map(|f| f.split("</form>").next().unwrap_or(f))
        .filter(|f| !f.contains("name=\"_csrf\""))
        .map(|f| attr(f, "action").unwrap_or_default())
        .collect()
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let k = format!("{name}=\"");
    let at = tag.find(&k)? + k.len();
    Some(tag[at..at + tag[at..].find('"')?].to_string())
}

/// Posts the `<form method="post">` of `page` whose action is `action`
/// the way a browser does without HTMX: only the hidden fields the form
/// renders (`extra` appended), no CSRF token added.
pub async fn submit(b: &Browser<'_>, page: &str, action: &str, extra: &str) -> TestResponse {
    let k = format!("action=\"{action}\"");
    let at = page
        .find(&k)
        .unwrap_or_else(|| panic!("no form for {action}: {page}"));
    let form = &page[at..at + page[at..].find("</form>").expect("closed form")];
    let mut fields: Vec<String> = form
        .split("<input")
        .skip(1)
        .filter(|i| i.contains("type=\"hidden\""))
        .filter_map(|i| {
            let i = i.split('>').next()?;
            Some(format!(
                "{}={}",
                attr(i, "name")?,
                harpseal_testing::urlencode(&attr(i, "value").unwrap_or_default())
            ))
        })
        .collect();
    if !extra.is_empty() {
        fields.push(extra.to_string());
    }
    b.post_raw(action, &fields.join("&")).await
}
