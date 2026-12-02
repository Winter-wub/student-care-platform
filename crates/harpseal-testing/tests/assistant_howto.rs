//! The Assistant, phase P1 (how-to answers), at the Deployment seam: off
//! by default, the notice, a question answered in steps from the help
//! articles the Staff member may read, and the dock.

mod assistant_support;

use assistant_support::*;
use harpseal::modules::assistant::{HelpArticle, Role};
use harpseal::{Module, ModuleRegistrar, Permission};
use serde_json::json;

#[tokio::test]
async fn off_by_default_and_says_so() {
    let s = boot_with(Vec::new(), false).await;
    let b = s.staff("Asker").await;
    let page = b.get("/admin/assistant").await;
    assert_eq!(page.status, 200);
    assert!(page.body.contains("ผู้ช่วย AI ปิดอยู่"), "{}", page.body);
    assert!(!page.body.contains("name=\"q\""));
    let home = b.get("/admin").await;
    assert!(!home.body.contains("as-dock"), "no dock while off");
    // A question while off is refused, and nothing reaches the model.
    let r = hx_post(&b, "/admin/assistant/ask", "q=hi").await;
    assert!(r.body.contains("role=\"alert\""), "{}", r.body);
    assert!(s.model.requests().is_empty());
}

#[tokio::test]
async fn without_the_permission_there_is_no_assistant() {
    let s = boot().await;
    let b = s.staff("Viewer").await;
    assert_eq!(b.get("/admin/assistant").await.status, 403);
    assert!(!b.get("/admin").await.body.contains("as-dock"));
    assert_eq!(
        hx_post(&b, "/admin/assistant/ask", "q=hi").await.status,
        403
    );
}

#[tokio::test]
async fn the_notice_comes_first() {
    let s = boot().await;
    let b = s.staff("Asker").await;
    let page = b.get("/admin/assistant").await;
    assert!(page.body.contains("ก่อนใช้ผู้ช่วย AI"), "{}", page.body);
    assert!(!page.body.contains("name=\"q\""));
    let r = hx_post(&b, "/admin/assistant/ask", "q=hi").await;
    assert!(
        r.body.contains("role=\"alert\""),
        "refused before the notice"
    );
    assert_eq!(
        b.post("/admin/assistant/notice", "back=%2Fadmin%2Fassistant")
            .await
            .status,
        303
    );
    let page = b.get("/admin/assistant").await;
    assert!(page.body.contains("name=\"q\""), "{}", page.body);
    // The dock is on every other page, and not on the Assistant's own.
    assert!(b.get("/admin").await.body.contains("as-dock"));
    assert!(!page.body.contains("class=\"as-dock\""));
}

/// Every form of the Assistant posts as it is rendered, the way a browser
/// sends it without HTMX: no `X-CSRF-Token` header, only the form's own
/// fields. Without its `_csrf` field the guard answers "แบบฟอร์มหมดอายุ"
/// (the notice on a Deployment, 2 Dec: nobody got past it).
#[tokio::test]
async fn every_form_posts_as_rendered() {
    let s = boot().await;
    let b = s.staff("Asker").await;
    let none: Vec<String> = Vec::new();
    let page = b.get("/admin/assistant").await;
    assert_eq!(forms_without_csrf(&page.body), none);
    let panel = b.get("/admin/assistant/panel?path=%2Fadmin").await;
    assert_eq!(forms_without_csrf(&panel.body), none);
    let r = submit(&b, &page.body, "/admin/assistant/notice", "").await;
    assert_eq!(r.status, 303, "{}", r.body);

    s.model.tool("read_help", json!({"id": "core.roster"}));
    s.model.text("ไปที่ [นำเข้ารายชื่อ](/admin/roster)");
    let page = b.get("/admin/assistant").await;
    assert!(page.body.contains("name=\"q\""), "{}", page.body);
    assert_eq!(forms_without_csrf(&page.body), none);
    let r = submit(&b, &page.body, "/admin/assistant/ask", "q=hi").await;
    assert_eq!(r.status, 303, "{}", r.body);
    // The next step, without HTMX: the form inside `noscript`.
    let page = b.get("/admin/assistant").await;
    assert!(page.body.contains("<noscript>"), "{}", page.body);
    assert_eq!(forms_without_csrf(&page.body), none);
    let r = submit(&b, &page.body, "/admin/assistant/step", "").await;
    assert!(
        r.status.is_success() || r.status.is_redirection(),
        "{}",
        r.body
    );
    assert!(!r.body.contains("แบบฟอร์มหมดอายุ"), "{}", r.body);
    assert_eq!(s.model.requests().len(), 1, "the step reached the model");

    let page = b.get("/admin/assistant").await;
    assert_eq!(forms_without_csrf(&page.body), none);
    let r = submit(&b, &page.body, "/admin/assistant/new", "").await;
    assert_eq!(r.status, 303, "{}", r.body);
}

#[tokio::test]
async fn answers_in_steps_from_an_article() {
    let s = boot().await;
    let b = s.ready("Importer").await;
    s.model.tool("read_help", json!({"id": "core.roster"}));
    s.model
        .text("ไปที่ [นำเข้ารายชื่อ](/admin/roster) แล้ว:\n- อัปโหลดไฟล์\n- กดยืนยัน");
    let c = ask(&b, "นำเข้ารายชื่อนักศึกษายังไง").await;

    let first = step(&b, &c).await;
    assert_eq!(first.status, 200);
    assert!(
        first.body.contains("อ่านคู่มือ: นำเข้ารายชื่อนักศึกษา"),
        "{}",
        first.body
    );
    assert!(
        first.body.contains("hx-post=\"/admin/assistant/step\""),
        "asks for the next step"
    );

    let second = step(&b, &c).await;
    assert!(
        second
            .body
            .contains("<a href=\"/admin/roster\">นำเข้ารายชื่อ</a>"),
        "{}",
        second.body
    );
    assert!(second.body.contains("<li>กดยืนยัน</li>"));
    assert!(!second.body.contains("hx-post"), "done");
    // Nothing more to do.
    assert_eq!(step(&b, &c).await.body, "");

    let reqs = s.model.requests();
    assert_eq!(reqs.len(), 2);
    let sys = system(&reqs[0]);
    assert!(sys.contains("core.roster: นำเข้ารายชื่อนักศึกษา"), "{sys}");
    assert!(sys.contains("Always answer in Thai"));
    let tools: Vec<_> = reqs[0].tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(tools, ["search_help", "read_help"]);
    // The article reached the model as the tool's result.
    let result = reqs[1].messages.last().unwrap();
    assert_eq!(result.role, Role::Tool);
    assert!(
        result.content.contains("แบบเต็ม (full)"),
        "{}",
        result.content
    );
    // The page shows the conversation again.
    let page = b.get(&format!("/admin/assistant?c={c}")).await;
    assert!(page.body.contains("นำเข้ารายชื่อนักศึกษายังไง"));
    assert!(page.body.contains("อ่านคู่มือ: นำเข้ารายชื่อนักศึกษา"));
    // Two model calls, priced.
    assert_eq!(
        s.app
            .count("SELECT count(*) FROM assistant_call WHERE ok = 1")
            .await,
        2
    );
    assert_eq!(
        s.app
            .count("SELECT sum(cost_micro_usd) FROM assistant_call")
            .await,
        2 * (100 + 30)
    );
}

#[tokio::test]
async fn articles_follow_the_permissions() {
    let s = boot().await;
    let b = s.ready("Asker").await;
    s.model.tool("read_help", json!({"id": "core.roster"}));
    s.model.tool("search_help", json!({"query": "นำเข้ารายชื่อ"}));
    s.model.text("ไม่พบ");
    let c = ask(&b, "นำเข้ารายชื่อยังไง").await;
    assert!(step(&b, &c).await.body.contains("ไม่พบบทความ"));
    step(&b, &c).await;
    step(&b, &c).await;
    let reqs = s.model.requests();
    assert!(
        !system(&reqs[0]).contains("core.roster"),
        "not in the table of contents"
    );
    assert!(system(&reqs[0]).contains("core.assistant"));
    let read = &reqs[1].messages.last().unwrap().content;
    assert!(read.contains("no such article"), "{read}");
    let found = &reqs[2].messages.last().unwrap().content;
    assert!(!found.contains("core.roster"), "{found}");
}

/// A Module with a lesson for everyone and one for `lessons.secret` only.
struct Lessons;

impl Module for Lessons {
    fn name(&self) -> &'static str {
        "lessons"
    }
    fn register(&self, r: &mut ModuleRegistrar) {
        r.permission(Permission::new("lessons.secret", "Secret lessons"))
            .help_article(
                HelpArticle::new("lessons.fees", "ส่งใบแจ้งค่าธรรมเนียม", "ขั้นตอนลับของเดโม")
                    .summary("บทเรียนสมมติ")
                    .path("/admin/fees"),
            )
            .help_article(
                HelpArticle::new("lessons.hidden", "บทลับ", "ห้ามเห็น").permission("lessons.secret"),
            );
    }
}

#[tokio::test]
async fn a_module_registers_its_lessons() {
    let s = boot_with(vec![with(Lessons)], true).await;
    let b = s.ready("Asker").await;
    s.model.tool("search_help", json!({"query": "ค่าธรรมเนียม"}));
    s.model.text("ตอบ");
    let c = ask(&b, "ส่งใบแจ้งค่าธรรมเนียมยังไง").await;
    assert!(step(&b, &c).await.body.contains("ค้นคู่มือ: ค่าธรรมเนียม"));
    step(&b, &c).await;
    let reqs = s.model.requests();
    let sys = system(&reqs[0]);
    assert!(
        sys.contains("lessons.fees: ส่งใบแจ้งค่าธรรมเนียม (บทเรียนสมมติ)"),
        "{sys}"
    );
    assert!(!sys.contains("lessons.hidden"));
    let found = &reqs[1].messages.last().unwrap().content;
    assert!(found.contains("lessons.fees"), "{found}");
}

#[tokio::test]
async fn nobody_steps_another_staff_members_conversation() {
    let s = boot().await;
    let a = s.ready("Asker").await;
    let c = ask(&a, "สวัสดี").await;
    let other = s.ready("Importer").await;
    assert_eq!(step(&other, &c).await.status, 404);
    assert!(s.model.requests().is_empty());
    let page = other.get(&format!("/admin/assistant?c={c}")).await;
    assert!(!page.body.contains("สวัสดี"));
}

#[tokio::test]
async fn a_failing_model_is_said_and_counted() {
    let s = boot().await;
    let b = s.ready("Asker").await;
    s.model.fail();
    let c = ask(&b, "สวัสดี").await;
    let r = step(&b, &c).await;
    assert!(r.body.contains("ผู้ช่วย AI ไม่ตอบ"), "{}", r.body);
    assert_eq!(
        s.app
            .count("SELECT count(*) FROM assistant_call WHERE ok = 0")
            .await,
        1
    );
}

#[tokio::test]
async fn without_js_the_forms_still_work() {
    let s = boot().await;
    let b = s.ready("Asker").await;
    s.model.text("คำตอบ **สั้น**");
    let r = b.post("/admin/assistant/ask", "q=hello").await;
    assert_eq!(r.status, 303);
    let to = r.header("location").unwrap().to_string();
    let page = b.get(&to).await;
    assert!(page.body.contains("<noscript>"), "{}", page.body);
    let c = to.split("c=").nth(1).unwrap();
    assert_eq!(
        b.post("/admin/assistant/step", &format!("c={c}"))
            .await
            .status,
        303
    );
    assert!(b.get(&to).await.body.contains("คำตอบ <strong>สั้น</strong>"));
}
