//! A Module's link in the back office's top bar (#240): shown behind its
//! Permission, with a count, hidden when its source says so, and never in
//! the way of the page when the source fails.

use axum::routing::get;
use harpseal::{
    AppState, BuildError, CatalogEntry, CurrentStaff, DeploymentConfig, Error, Module,
    ModuleRegistrar, Permission, TopBarLink, ui,
};
use harpseal_testing::{Browser, Harness, TestApp};

const PASSWORD: &str = "kelp forest at dawn";

const CONFIG: &str = r#"
name = "Seal Bay University"
default_locale = "th"
utc_offset = "+07:00"

[roles]
Officer = ["desk.use"]
Viewer = ["kernel.student.view"]
"#;

/// A Module with one page and one top-bar link, whose answer depends on
/// who is asking.
struct Desk;

const TEXTS: &[CatalogEntry] = &[CatalogEntry::new("desk.page", "th", "โต๊ะช่วยเหลือ")];

async fn link(_: AppState, staff: CurrentStaff) -> harpseal::Result<Option<TopBarLink>> {
    let link = TopBarLink::new("/admin/desk", "ขอความช่วยเหลือ").short_label("ช่วย");
    match staff.email.split('@').next().unwrap_or_default() {
        "three" => Ok(Some(link.count(3))),
        "none" => Ok(Some(link)),
        "hidden" => Ok(None),
        _ => Err(Error::Invalid("no such table".into())),
    }
}

async fn page(
    axum::extract::State(s): axum::extract::State<AppState>,
    staff: CurrentStaff,
) -> axum::response::Html<String> {
    let body = maud::html! { p id="desk-body" { "desk" } };
    axum::response::Html(ui::back_office(&s, &staff, "desk", body).into_string())
}

impl Module for Desk {
    fn name(&self) -> &'static str {
        "desk"
    }
    fn register(&self, r: &mut ModuleRegistrar) {
        r.permission(Permission::new("desk.use", "Use the desk"))
            .messages(TEXTS)
            .back_office_page("desk.use", "/desk", "desk.page", 10, get(page))
            .top_bar_link("desk.use", link);
    }
}

async fn boot() -> (Harness, TestApp) {
    let h = Harness::new();
    let d = h
        .builder()
        .config(DeploymentConfig::from_toml(CONFIG).unwrap())
        .module(Desk)
        .build()
        .unwrap();
    let app = h.boot(d).await;
    for who in ["three", "none", "hidden", "broken"] {
        h.create_staff(&format!("{who}@sealbay.example"), PASSWORD, &["Officer"])
            .await;
    }
    h.create_staff("viewer@sealbay.example", PASSWORD, &["Viewer"])
        .await;
    (h, app)
}

async fn as_who<'a>(app: &'a TestApp, who: &str) -> Browser<'a> {
    let b = app.browser();
    b.login(&format!("{who}@sealbay.example"), PASSWORD).await;
    b
}

/// The page's `<header class="bar">`, where the link belongs.
fn bar(body: &str) -> &str {
    let from = body.find("<header class=\"bar\"").expect("a brand bar");
    body[from..].split("</header>").next().unwrap()
}

#[tokio::test]
async fn the_link_is_in_the_top_bar_with_both_labels_and_its_count() {
    let (_h, app) = boot().await;
    let body = as_who(&app, "three").await.get("/admin/desk").await.body;
    let bar = bar(&body);
    assert!(bar.contains("href=\"/admin/desk\""), "{bar}");
    assert!(bar.contains("ขอความช่วยเหลือ"), "{bar}");
    assert!(bar.contains("ช่วย</span>"), "the short label: {bar}");
    assert!(bar.contains("class=\"bar-count\">3</span>"), "{bar}");
}

#[tokio::test]
async fn a_count_of_zero_draws_no_badge() {
    let (_h, app) = boot().await;
    let body = as_who(&app, "none").await.get("/admin/desk").await.body;
    let bar = bar(&body);
    assert!(bar.contains("href=\"/admin/desk\""), "{bar}");
    assert!(!bar.contains("bar-count"), "{bar}");
}

#[tokio::test]
async fn it_is_on_the_core_pages_too() {
    let (_h, app) = boot().await;
    let body = as_who(&app, "three").await.get("/admin").await.body;
    assert!(bar(&body).contains("class=\"bar-count\">3</span>"));
}

#[tokio::test]
async fn a_source_that_answers_none_hides_the_link() {
    let (_h, app) = boot().await;
    let body = as_who(&app, "hidden").await.get("/admin/desk").await.body;
    assert!(!bar(&body).contains("bar-link"));
}

#[tokio::test]
async fn a_source_that_fails_hides_the_link_and_the_page_still_renders() {
    let (_h, app) = boot().await;
    let r = as_who(&app, "broken").await.get("/admin/desk").await;
    assert_eq!(r.status, 200);
    assert!(r.body.contains("id=\"desk-body\""));
    assert!(!bar(&r.body).contains("bar-link"));
    assert!(!r.body.contains("no such table"));
}

#[tokio::test]
async fn staff_without_the_permission_do_not_see_it() {
    let (_h, app) = boot().await;
    let body = as_who(&app, "viewer").await.get("/admin").await.body;
    assert!(!bar(&body).contains("bar-link"));
}

struct Unguarded;

impl Module for Unguarded {
    fn name(&self) -> &'static str {
        "desk"
    }
    fn register(&self, r: &mut ModuleRegistrar) {
        r.top_bar_link("desk.nobody", link);
    }
}

#[test]
fn build_refuses_a_link_behind_an_undeclared_permission() {
    let h = Harness::new();
    let got = h.builder().module(Unguarded).build();
    assert!(
        matches!(
            got,
            Err(BuildError::UnguardedTopBarLink {
                module: "desk",
                permission: "desk.nobody"
            })
        ),
        "an UnguardedTopBarLink"
    );
}
