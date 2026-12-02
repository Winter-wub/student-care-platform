//! The Assistant's data tools (phase P2) at the Deployment seam: off until
//! `assistant.data_enabled`, offered and run only for the Permissions the
//! Staff member holds, Students named to the model by pseudonym and put
//! back in the answer, tables drawn by the server, and an audit row per
//! read.

mod assistant_support;

use assistant_support::*;
use harpseal::modules::announcements::Announcements;
use harpseal::modules::assistant::{Assistant, Role};
use harpseal::{DeploymentConfig, RequestCtx, Statement};
use harpseal_testing::{Harness, ScriptedModel, TestApp};
use serde_json::json;

const DATA_CONFIG: &str = r#"
name = "Seal Bay University (assistant data)"
default_locale = "th"
utc_offset = "+07:00"

[roles]
Officer = ["assistant.use", "kernel.student.view", "announcements.view"]
Counter = ["assistant.use", "kernel.student.view"]
Asker = ["assistant.use"]

[roster.attributes.year_level]
column = "ชั้นปี"
type = "integer"
label = { th = "ชั้นปี" }
"#;

struct World {
    h: Harness,
    app: TestApp,
    model: ScriptedModel,
}

async fn sql(h: &Harness, q: &str) {
    h.db().execute(Statement::new(q.to_string())).await.unwrap();
}

/// Four Students (6501-6503 in year 3, 6504 left), 6501 and 6502 on LINE;
/// announcement `a1` reached 6501 and 6502, 6501 acknowledged.
async fn world(data_on: bool) -> World {
    let h = Harness::new();
    let model = ScriptedModel::new();
    let d = h
        .builder()
        .config(DeploymentConfig::from_toml(DATA_CONFIG).unwrap())
        .module(Announcements)
        .module(Assistant::new(model.clone()))
        .build()
        .unwrap();
    let app = h.boot(d).await;
    let ctx = RequestCtx::default();
    let d = app.deployment();
    d.save_setting_as_system("assistant.enabled", "1", &ctx)
        .await
        .unwrap();
    if data_on {
        d.save_setting_as_system("assistant.data_enabled", "1", &ctx)
            .await
            .unwrap();
    }
    for (n, name, year, status) in [
        (1, "สมชาย ใจดี", 3, "active"),
        (2, "สมหญิง รักเรียน", 3, "active"),
        (3, "มานี มีนา", 3, "active"),
        (4, "ปิติ ออกแล้ว", 2, "left"),
    ] {
        sql(&h, &format!(
            "INSERT INTO student (id, student_code, display_name, email, locale, status, attributes, \
             created_at, updated_at) VALUES ('s{n}', '650{n}', '{name}', 's{n}@sealbay.example', 'th', \
             '{status}', '{{\"year_level\":{year}}}', 1, 1)")).await;
    }
    for n in [1, 2] {
        sql(&h, &format!(
            "INSERT INTO channel_account (id, channel, external_id, first_seen_at, flow_state, updated_at) \
             VALUES ('a{n}', 'fake', 'u{n}', 1, 'linked', 1)")).await;
        sql(&h, &format!(
            "INSERT INTO link (id, student_id, channel_account_id, channel, status, method, linked_at, \
             updated_at) VALUES ('l{n}', 's{n}', 'a{n}', 'fake', 'active', 'email_otp', 1, 1)")).await;
    }
    sql(
        &h,
        "INSERT INTO announcement (id, status, require_ack, created_at, updated_at, sent_at, \
             snapshot_round) VALUES ('a1', 'sent', 1, 1, 1, 1793836800000, 0)",
    )
    .await;
    sql(
        &h,
        "INSERT INTO announcement_text (announcement_id, locale, title, body) \
             VALUES ('a1', 'th', 'สอบกลางภาค', 'รายละเอียด')",
    )
    .await;
    for (n, acked) in [(1, "5"), (2, "NULL")] {
        sql(&h, &format!(
            "INSERT INTO announcement_delivery (id, announcement_id, round, student_id, link_id, \
             channel, channel_account_id, status, acked_at) VALUES ('d{n}', 'a1', 0, 's{n}', 'l{n}', \
             'fake', 'a{n}', 'sent', {acked})")).await;
    }
    World { h, app, model }
}

async fn ready<'a>(w: &'a World, role: &str) -> harpseal_testing::Browser<'a> {
    let email = format!("{}@sealbay.example", role.to_lowercase());
    w.h.create_staff(&email, PASSWORD, &[role]).await;
    let b = w.app.browser();
    b.login(&email, PASSWORD).await;
    b.get("/admin/assistant").await;
    b.post("/admin/assistant/notice", "back=%2Fadmin%2Fassistant")
        .await;
    b
}

fn tool_names(w: &World) -> Vec<String> {
    w.model.requests()[0]
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect()
}

#[tokio::test]
async fn no_data_tools_until_switched_on() {
    let w = world(false).await;
    let b = ready(&w, "Officer").await;
    w.model.text("ไม่ได้");
    let c = ask(&b, "ปี 3 มีกี่คน").await;
    step(&b, &c).await;
    assert_eq!(tool_names(&w), ["search_help", "read_help"]);
    assert!(system(&w.model.requests()[0]).contains("You cannot see or change any data"));
}

#[tokio::test]
async fn tools_follow_the_permissions() {
    let w = world(true).await;
    let b = ready(&w, "Counter").await;
    // The model asks for a tool this Staff member may not use: not run.
    w.model.tool("announcement_acks", json!({"id": "a1"}));
    w.model.text("ไม่มีสิทธิ์");
    let c = ask(&b, "ประกาศสอบกลางภาครับทราบกี่คน").await;
    let r = step(&b, &c).await;
    assert!(!r.body.contains("อ่านการรับทราบประกาศ"), "{}", r.body);
    step(&b, &c).await;
    let names = tool_names(&w);
    assert!(names.contains(&"count_students".to_string()));
    assert!(!names.contains(&"announcement_acks".to_string()));
    let reqs = w.model.requests();
    let result = &reqs[1].messages.last().unwrap().content;
    assert!(result.contains("unknown tool"), "{result}");
    assert_eq!(
        w.app
            .count("SELECT count(*) FROM audit_log WHERE action = 'assistant.read'")
            .await,
        0
    );
}

#[tokio::test]
async fn counts_by_year_and_link() {
    let w = world(true).await;
    let b = ready(&w, "Counter").await;
    w.model
        .tool("count_students", json!({"group_by": "year_level"}));
    w.model.tool(
        "count_students",
        json!({"group_by": "link", "filters": {"year_level": "3"}}),
    );
    w.model.tool("count_students", json!({"group_by": "phone"}));
    w.model.text("ปี 3 มี 3 คน ผูกบัญชีแล้ว 2 คน");
    let c = ask(&b, "ปี 3 มีกี่คน ผูกไลน์กี่คน").await;
    let first = step(&b, &c).await;
    assert!(
        first.body.contains("<th scope=\"col\">กลุ่ม</th>"),
        "{}",
        first.body
    );
    step(&b, &c).await;
    step(&b, &c).await;
    step(&b, &c).await;
    let reqs = w.model.requests();
    let read = |i: usize| reqs[i].messages.last().unwrap().content.clone();
    assert!(
        read(1).contains(r#""groups":[{"count":3,"value":"3"}]"#),
        "{}",
        read(1)
    );
    assert!(
        read(2).contains(r#"{"count":2,"value":"linked"}"#),
        "{}",
        read(2)
    );
    assert!(
        read(2).contains(r#"{"count":1,"value":"not linked"}"#),
        "{}",
        read(2)
    );
    assert!(read(3).contains("unknown attribute `phone`"), "{}", read(3));
    assert_eq!(
        w.app
            .count("SELECT count(*) FROM audit_log WHERE action = 'assistant.read'")
            .await,
        3
    );
}

#[tokio::test]
async fn students_reach_the_model_as_pseudonyms() {
    let w = world(true).await;
    let b = ready(&w, "Counter").await;
    w.model.tool("find_students", json!({"query": "สม"}));
    w.model.text("พบ 2 คน: S1 และ S2 (ปี 3)");
    let c = ask(&b, "หานักศึกษาชื่อสม").await;
    let first = step(&b, &c).await;
    // Staff see the real rows, drawn by the server, and the full list's page.
    assert!(
        first.body.contains("<td data-label=\"ชื่อ\">สมชาย ใจดี</td>"),
        "{}",
        first.body
    );
    assert!(first.body.contains("href=\"/admin/students?q="));
    let answer = step(&b, &c).await;
    assert!(
        answer
            .body
            .contains("สมชาย ใจดี (6501) และ สมหญิง รักเรียน (6502)"),
        "{}",
        answer.body
    );
    // The model read neither names nor ids.
    let reqs = w.model.requests();
    let read = reqs[1].messages.last().unwrap();
    assert_eq!(read.role, Role::Tool);
    assert!(
        read.content.contains(r#""student":"S1""#),
        "{}",
        read.content
    );
    assert!(
        !read.content.contains("สมชาย") && !read.content.contains("6501"),
        "{}",
        read.content
    );
    for m in &reqs[1].messages {
        assert!(!m.content.contains("6501"), "{:?}", m.role);
    }
    // The page shows it again the same way.
    let page = b.get(&format!("/admin/assistant?c={c}")).await;
    assert!(page.body.contains("สมชาย ใจดี (6501)"));
    let audit = w
        .app
        .query("SELECT after FROM audit_log WHERE action = 'assistant.read'")
        .await;
    let after = format!("{:?}", audit.rows[0][0]);
    assert!(
        after.contains("find_students") || after.contains("\\\"rows\\\":2"),
        "{after}"
    );
}

#[tokio::test]
async fn names_go_to_the_model_when_pseudonyms_are_off() {
    let w = world(true).await;
    let ctx = RequestCtx::default();
    w.app
        .deployment()
        .save_setting_as_system("assistant.pseudonymize", "0", &ctx)
        .await
        .unwrap();
    let b = ready(&w, "Counter").await;
    w.model.tool("find_students", json!({"query": "มานี"}));
    w.model.text("ok");
    let c = ask(&b, "หามานี").await;
    step(&b, &c).await;
    step(&b, &c).await;
    let reqs = w.model.requests();
    let read = &reqs[1].messages.last().unwrap().content;
    assert!(read.contains("มานี มีนา (6503)"), "{read}");
}

#[tokio::test]
async fn announcement_acknowledgements() {
    let w = world(true).await;
    let b = ready(&w, "Officer").await;
    w.model
        .tool("list_announcements", json!({"title": "กลางภาค"}));
    w.model.tool("announcement_acks", json!({"id": "a1"}));
    w.model.text("รับทราบ 1 จาก 2 คน (50%) ยังไม่รับทราบ: S1");
    let c = ask(&b, "ประกาศสอบกลางภาครับทราบกี่เปอร์เซ็นต์").await;
    assert!(step(&b, &c).await.body.contains("สอบกลางภาค"));
    let acks = step(&b, &c).await;
    assert!(
        acks.body
            .contains("<td data-label=\"ยังไม่รับทราบ\">สมหญิง รักเรียน</td>"),
        "{}",
        acks.body
    );
    assert!(acks.body.contains("href=\"/admin/announcements/a1/acks\""));
    let answer = step(&b, &c).await;
    assert!(
        answer.body.contains("ยังไม่รับทราบ: สมหญิง รักเรียน (6502)"),
        "{}",
        answer.body
    );
    let reqs = w.model.requests();
    let listed = &reqs[1].messages.last().unwrap().content;
    assert!(listed.contains(r#""rate":"50%""#), "{listed}");
    let read = &reqs[2].messages.last().unwrap().content;
    assert!(
        read.contains(r#""acked":1"#) && read.contains(r#""students":2"#),
        "{read}"
    );
    assert!(read.contains(r#""not_acked":["S1"]"#), "{read}");
}

#[tokio::test]
async fn missing_data_and_building_with_assistant_alone() {
    let w = world(true).await;
    sql(&w.h, "UPDATE student SET email = NULL WHERE id = 's3'").await;
    let b = ready(&w, "Counter").await;
    w.model.tool("students_missing_data", json!({}));
    w.model.text("1 คน");
    let c = ask(&b, "ใครข้อมูลไม่ครบ").await;
    let r = step(&b, &c).await;
    assert!(r.body.contains("ไม่มีอีเมล"), "{}", r.body);
    // The Assistant alone (no Announcements) builds and offers no
    // announcement tools.
    let h = Harness::new();
    h.builder()
        .config(config())
        .module(Assistant::new(ScriptedModel::new()))
        .build()
        .expect("builds without Announcements");
}

#[tokio::test]
async fn pseudonyms_never_reach_staff_unreplaced() {
    let w = world(true).await;
    let b = ready(&w, "Counter").await;
    w.model.tool("find_students", json!({"query": "สม"}));
    // The model names a Student by pseudonym in its next call's arguments.
    w.model.tool("find_students", json!({"query": "S2"}));
    w.model
        .text("- **S1** ปี 3\n- S2: ผูกบัญชีแล้ว\n1. [S1](/admin/students)");
    let c = ask(&b, "หานักศึกษาชื่อสม").await;
    step(&b, &c).await;
    let second = step(&b, &c).await;
    // The pseudonym in the arguments was looked up as the Student's id.
    assert!(
        second
            .body
            .contains("<td data-label=\"ชื่อ\">สมหญิง รักเรียน</td>"),
        "{}",
        second.body
    );
    assert!(!second.body.contains("S2"), "{}", second.body);
    let answer = step(&b, &c).await;
    for leak in ["S1", "S2"] {
        assert!(!answer.body.contains(leak), "{leak} in {}", answer.body);
    }
    assert!(
        answer.body.contains("<strong>สมชาย ใจดี (6501)</strong>"),
        "{}",
        answer.body
    );
    assert!(
        answer
            .body
            .contains("<a href=\"/admin/students\">สมชาย ใจดี (6501)</a>")
    );
    let page = b.get(&format!("/admin/assistant?c={c}")).await;
    let log = &page.body[page.body.find("assistant-log").unwrap()..];
    assert!(!log.contains(">S1") && !log.contains(" S2"), "{log}");
}
