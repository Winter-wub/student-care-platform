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
