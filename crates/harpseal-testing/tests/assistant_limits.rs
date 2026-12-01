//! What stops the Assistant: the questions per 24 hours, the monthly cap,
//! the steps per question, and the retention of conversations; and what
//! `build()` refuses of a help article.

mod assistant_support;

use assistant_support::*;
use harpseal::modules::assistant::{Assistant, HelpArticle};
use harpseal::{BuildError, Module, ModuleRegistrar, Timestamp};
use harpseal_testing::{Harness, START_MS, ScriptedModel};
use serde_json::json;

#[tokio::test]
async fn questions_per_day_are_capped() {
    let s = boot().await;
    s.set("assistant.daily_per_staff", "1").await;
    let b = s.ready("Asker").await;
    ask(&b, "หนึ่ง").await;
    let r = hx_post(&b, "/admin/assistant/ask", "q=%E0%B8%AA%E0%B8%AD%E0%B8%87").await;
    assert!(r.body.contains("ครบจำนวนต่อวัน"), "{}", r.body);
    // 24 hours later it may ask again (signed in again: sessions slide 12 hours).
    s.h.clock().advance_minutes(24 * 60 + 1);
    let b = s.app.browser();
    assert_eq!(b.login("asker@sealbay.example", PASSWORD).await.status, 303);
    assert_eq!(b.get("/admin/assistant").await.status, 200);
    ask(&b, "สาม").await;
}

#[tokio::test]
async fn the_monthly_cap_stops_model_calls() {
    let s = boot().await;
    s.set("assistant.monthly_cap_usd", "0").await;
    let b = s.ready("Asker").await;
    let r = hx_post(&b, "/admin/assistant/ask", "q=hi").await;
    assert!(r.body.contains("ใช้ครบงบ"), "{}", r.body);
    assert!(s.model.requests().is_empty());
}

#[tokio::test]
async fn a_question_takes_at_most_six_steps() {
    let s = boot().await;
    let b = s.ready("Asker").await;
    for _ in 0..8 {
        s.model.tool("search_help", json!({"query": "วน"}));
    }
    let c = ask(&b, "วนไปเรื่อยๆ").await;
    for _ in 0..6 {
        assert!(step(&b, &c).await.body.contains("hx-post"));
    }
    let r = step(&b, &c).await;
    assert!(r.body.contains("ยังหาคำตอบไม่ได้"), "{}", r.body);
    assert_eq!(s.model.requests().len(), 6);
    // A new question starts the count over.
    s.model.text("ตอบ");
    let r = hx_post(&b, "/admin/assistant/ask", &format!("q=again&c={c}")).await;
    assert!(r.body.contains("hx-post"));
    assert!(step(&b, &c).await.body.contains("ตอบ"));
}

#[tokio::test]
async fn managers_see_the_months_usage() {
    let s = boot().await;
    let m = s.ready("Manager").await;
    s.model.text("ตอบ");
    let c = ask(&m, "hi").await;
    step(&m, &c).await;
    let page = m.get("/admin/assistant").await;
    assert!(page.body.contains("การใช้งานเดือนนี้"), "{}", page.body);
    assert!(
        page.body.contains("$0.0001"),
        "130 micro-USD shows as $0.0001"
    );
    let asker = s.ready("Asker").await;
    assert!(
        !asker
            .get("/admin/assistant")
            .await
            .body
            .contains("การใช้งานเดือนนี้")
    );
    let settings = m.get("/admin/settings").await;
    assert!(
        settings.body.contains("เปิดผู้ช่วย AI"),
        "the switch is on /admin/settings"
    );
}

#[tokio::test]
async fn old_conversations_are_deleted() {
    let s = boot().await;
    let b = s.ready("Asker").await;
    s.model.text("ตอบ");
    let c = ask(&b, "เก่า").await;
    step(&b, &c).await;
    // 31 days later, 03:20 in +07:00 (20:20 UTC); the Job runs at 03:23.
    s.h.clock()
        .set_ms(START_MS + 31 * 86_400_000 + (20 * 60 + 20) * 60_000);
    for _ in 0..10 {
        let r = s
            .d()
            .tick(Timestamp(s.h.clock().now_ms()))
            .await
            .expect("tick");
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        s.h.clock().advance_minutes(1);
    }
    assert_eq!(
        s.app
            .count("SELECT count(*) FROM assistant_conversation")
            .await,
        0
    );
    assert_eq!(
        s.app.count("SELECT count(*) FROM assistant_message").await,
        0
    );
    assert_eq!(
        s.app.count("SELECT count(*) FROM assistant_call").await,
        1,
        "calls stay"
    );
}

struct Bad(HelpArticle);

impl Module for Bad {
    fn name(&self) -> &'static str {
        "bad"
    }
    fn register(&self, r: &mut ModuleRegistrar) {
        r.help_article(self.0.clone());
        r.help_article(HelpArticle::new("bad.dup", "t", "b"));
    }
}

fn build(a: HelpArticle) -> Result<harpseal::Deployment, BuildError> {
    let h = Harness::new();
    h.builder()
        .config(config())
        .module(Assistant::new(ScriptedModel::new()))
        .module(Bad(a))
        .build()
}

#[test]
fn build_refuses_bad_articles() {
    let reason = |a: HelpArticle| match build(a) {
        Err(BuildError::InvalidHelpArticle { module, reason, .. }) => {
            assert_eq!(module, "bad");
            reason
        }
        other => panic!("{other:?}"),
    };
    assert!(reason(HelpArticle::new("Bad Id", "t", "b")).contains("id"));
    assert!(reason(HelpArticle::new("bad.dup", "t", "b")).contains("twice"));
    assert!(reason(HelpArticle::new("bad.a", "", "b")).contains("empty"));
    assert!(reason(HelpArticle::new("bad.a", "t", "b").path("https://x")).contains("/admin"));
    assert!(reason(HelpArticle::new("bad.a", "t", "b").permission("nope.x")).contains("nope.x"));
    assert!(build(HelpArticle::new("bad.ok", "t", "b")).is_ok());
}
