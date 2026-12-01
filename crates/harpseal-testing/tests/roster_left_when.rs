//! `[roster] left_when`: a Student whose `status` attribute is a listed
//! value (here `dismissed`, พ้นสภาพ) is made left by a roster import or by
//! Staff editing them, and every chat Link is revoked in the same flow, as
//! pressing "เปลี่ยนเป็นพ้นสภาพ" does. The other values change nothing.

mod roster_support;
mod support;

use harpseal::{DeploymentConfig, Message};
use harpseal_testing::{Browser, Harness, TestApp};
use roster_support::{
    CONFIG, HEADERS, confirm, flash, import_text, int, linked_student, previewed, run, run_jobs,
    signed_in,
};
use support::{Chat, REVOKED_NOTICE};

const HEADERS_STATUS: &str = "สถานะ";

/// [`CONFIG`] with a `status` attribute and `left_when` listing `dismissed`.
fn config() -> String {
    let left = CONFIG.replace(
        "tags = { column = \"กลุ่ม\", separator = \";\" }\n",
        "tags = { column = \"กลุ่ม\", separator = \";\" }\n\
         left_when = { status = [\"dismissed\"] }\n",
    );
    assert_ne!(left, CONFIG, "the anchor line moved");
    format!(
        "{left}\n[roster.attributes.status]\ncolumn = \"{HEADERS_STATUS}\"\ntype = \"enum\"\n\
         values = [\"current\", \"suspended\", \"graduated\", \"dismissed\"]\n\
         value_labels = {{ current = {{ th = \"กำลังศึกษา\" }}, suspended = {{ th = \"พักการศึกษา\" }}, \
         graduated = {{ th = \"สำเร็จการศึกษา\" }}, dismissed = {{ th = \"พ้นสภาพ\" }} }}\n\
         label = {{ th = \"สถานะ\" }}\norder = 4\n"
    )
}

async fn boot() -> (Harness, TestApp) {
    let h = Harness::new();
    let config = DeploymentConfig::from_toml(&config()).unwrap();
    let app = h.boot(h.builder().config(config).build().unwrap()).await;
    (h, app)
}

/// A roster line for student `68000000 + n` with `status`.
fn line(n: usize, status: &str) -> String {
    let code = 68_000_000 + n;
    format!("{code},นักศึกษา {n},s{code}@student.sealbay.example,th,ปี1;MSC,MSC,1,3.0,{status}")
}

/// A CSV with the status column.
fn file(lines: &[String]) -> Vec<u8> {
    let mut out = format!("{HEADERS},{HEADERS_STATUS}\r\n");
    for l in lines {
        out.push_str(l);
        out.push_str("\r\n");
    }
    out.into_bytes()
}

/// Students s1..s4 (`68000001`..`68000004`), each with a live Link.
async fn four_linked(h: &Harness) {
    for n in 1..=4 {
        linked_student(
            h,
            &format!("s{n}"),
            &format!("{}", 68_000_000 + n),
            "active",
        )
        .await;
    }
}

async fn status_of(h: &Harness, id: &str) -> String {
    let rows = h
        .db()
        .query(harpseal::Statement::new("SELECT status FROM student WHERE id = ?").bind(id))
        .await
        .unwrap();
    rows.get(0, "status")
        .and_then(|v| v.as_text())
        .unwrap_or_default()
        .to_string()
}

async fn live_links(h: &Harness, id: &str) -> i64 {
    int(
        h,
        "SELECT count(*) FROM link WHERE student_id = ? AND status <> 'revoked'",
        &[id],
    )
    .await
}

fn after(page: &str, marker: &str) -> String {
    let at = page
        .find(marker)
        .unwrap_or_else(|| panic!("no {marker}: {page}"));
    let rest = &page[at + marker.len()..];
    let rest = &rest[rest.find('>').map_or(0, |i| i + 1)..];
    rest[..rest.find('<').unwrap_or(rest.len())]
        .trim()
        .to_string()
}

#[tokio::test]
async fn an_import_that_sets_dismissed_unlinks_that_student_only() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    four_linked(&h).await;
    h.fake_channel().take_sent();

    // 1 dismissed, 2 graduated, 3 suspended, 4 current; 5 is new and
    // dismissed (inserted left, nobody to unlink).
    let lines = [
        line(1, "dismissed"),
        line(2, "graduated"),
        line(3, "suspended"),
        line(4, "current"),
        line(5, "dismissed"),
    ];
    let id = previewed(&b, "term.csv", &file(&lines), "upsert", false).await;

    // The preview says it before confirming.
    let page = b.get(&format!("/admin/roster/{id}")).await.body;
    assert_eq!(
        after(&page, "id=\"roster-dismissed\""),
        "จะยกเลิกการผูกบัญชีแชท: 1 คน (สถานะ: พ้นสภาพ)",
        "{page}"
    );
    // Nothing is written by the preview.
    assert_eq!(status_of(&h, "s1").await, "active");
    assert_eq!(live_links(&h, "s1").await, 1);

    confirm(&b, &id).await;
    run_jobs(&h, &app).await;
    assert_eq!(import_text(&h, &id, "state").await, "done");

    // s1 is left and unlinked; the others keep status and Link.
    assert_eq!(status_of(&h, "s1").await, "left");
    assert_eq!(live_links(&h, "s1").await, 0);
    for kept in ["s2", "s3", "s4"] {
        assert_eq!(status_of(&h, kept).await, "active", "{kept}");
        assert_eq!(live_links(&h, kept).await, 1, "{kept}");
    }
    assert_eq!(
        int(
            &h,
            "SELECT count(*) FROM student WHERE student_code = '68000005' AND status = 'left'",
            &[]
        )
        .await,
        1,
        "a new dismissed Student is stored left"
    );

    // The audit rows say why: the status row names the import and the
    // rule; the Link row is the usual one.
    let rows = h
        .db()
        .query(harpseal::Statement::new(
            "SELECT actor_kind, after FROM audit_log WHERE action = 'student.status' \
             AND target_id = 's1'",
        ))
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.get(0, "actor_kind").unwrap().as_text(), Some("job"));
    let after: serde_json::Value =
        serde_json::from_str(rows.get(0, "after").unwrap().as_text().unwrap()).unwrap();
    assert_eq!(after["status"], "left");
    assert_eq!(after["roster_import"], id.as_str());
    assert_eq!(
        after["left_when"],
        serde_json::json!({ "status": ["dismissed"] })
    );
    assert_eq!(
        int(
            &h,
            "SELECT count(*) FROM audit_log WHERE action = 'link.revoke'",
            &[]
        )
        .await,
        1
    );

    // The account was told, and the result counts it.
    let told: Vec<_> = h
        .fake_channel()
        .sent()
        .into_iter()
        .filter(|s| s.to == harpseal_channel_fake::FakeChannel::account("u-s1"))
        .map(|s| s.message)
        .collect();
    assert!(
        matches!(&told[..], [Message::Text(t)] if t == REVOKED_NOTICE),
        "{told:?}"
    );
    let counts = roster_support::counts(&h, &id).await;
    assert_eq!(counts["result"]["dismissed"], 1);
    assert_eq!(counts["links_revoked"], 1);
    let page = b.get(&format!("/admin/roster/{id}")).await.body;
    assert!(page.contains("data-count=\"dismissed\""), "{page}");
}

#[tokio::test]
async fn a_dismissed_student_cannot_link_again_and_a_changed_status_relinks_nothing() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    four_linked(&h).await;
    let id = previewed(&b, "a.csv", &file(&[line(1, "dismissed")]), "upsert", false).await;
    confirm(&b, &id).await;
    run_jobs(&h, &app).await;
    assert_eq!(status_of(&h, "s1").await, "left");

    // The same chat account types the student ID again: refused, no code.
    let mut chat = Chat::new(&h, &app, "u-s1");
    let seen = chat.text("68000001").await;
    assert!(
        matches!(&seen[..], [Message::Text(t)] if t.contains("ไม่พบรหัสนักศึกษานี้ในทะเบียน")),
        "{seen:?}"
    );
    assert!(h.email().sent().is_empty(), "no verification code was sent");
    assert_eq!(live_links(&h, "s1").await, 0);

    // The next file lists the Student as current again: active, no Link.
    let id = previewed(&b, "b.csv", &file(&[line(1, "current")]), "upsert", false).await;
    let page = b.get(&format!("/admin/roster/{id}")).await.body;
    assert!(!page.contains("roster-dismissed"), "nobody is unlinked");
    confirm(&b, &id).await;
    run_jobs(&h, &app).await;
    assert_eq!(status_of(&h, "s1").await, "active");
    assert_eq!(live_links(&h, "s1").await, 0, "nothing re-links");
    assert_eq!(
        int(&h, "SELECT count(*) FROM link WHERE student_id = 's1'", &[]).await,
        1,
        "the revoked Link stays as history"
    );
    // They register again themselves.
    let seen = chat.text("68000001").await;
    assert!(!h.email().sent().is_empty(), "a code was sent: {seen:?}");
}

#[tokio::test]
async fn a_status_set_by_hand_is_not_changed_by_the_attribute() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    four_linked(&h).await;
    run(
        &h,
        "UPDATE student SET manual_overrides = '[\"status\"]' WHERE id = 's1'",
    )
    .await;
    let id = previewed(&b, "a.csv", &file(&[line(1, "dismissed")]), "upsert", false).await;
    let page = b.get(&format!("/admin/roster/{id}")).await.body;
    assert!(!page.contains("roster-dismissed"), "{page}");
    confirm(&b, &id).await;
    run_jobs(&h, &app).await;
    assert_eq!(status_of(&h, "s1").await, "active");
    assert_eq!(live_links(&h, "s1").await, 1);
}

#[tokio::test]
async fn a_full_import_counts_both_kinds_of_unlinking() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    four_linked(&h).await;
    // 1 dismissed in the file, 2 current, 3 and 4 not listed.
    let lines = [line(1, "dismissed"), line(2, "current")];
    let id = previewed(&b, "full.csv", &file(&lines), "full", true).await;
    let page = b.get(&format!("/admin/roster/{id}")).await.body;
    assert!(page.contains("จะยกเลิกการผูกบัญชีแชท: 1 คน"), "{page}");
    confirm(&b, &id).await;
    run_jobs(&h, &app).await;
    assert_eq!(import_text(&h, &id, "state").await, "done");
    for left in ["s1", "s3", "s4"] {
        assert_eq!(status_of(&h, left).await, "left", "{left}");
        assert_eq!(live_links(&h, left).await, 0, "{left}");
    }
    assert_eq!(status_of(&h, "s2").await, "active");
    assert_eq!(live_links(&h, "s2").await, 1);
    let counts = roster_support::counts(&h, &id).await;
    assert_eq!(
        counts["links_revoked"], 3,
        "one by the file, two by the left phase"
    );
    assert_eq!(counts["left"], 2);
    assert_eq!(counts["result"]["dismissed"], 1);
}

/// The `version` token of Student `id`'s edit form.
async fn version(b: &Browser<'_>, id: &str) -> String {
    let body = b.get(&format!("/admin/students/{id}/edit")).await.body;
    let key = "name=\"version\" value=\"";
    let at = body.find(key).expect("a version field") + key.len();
    body[at..at + 64].to_string()
}

fn edit_form(status: &str, version: &str) -> String {
    format!(
        "display_name=Old+s1&email=&locale=th&attr.programme=MSC&attr.year=1&attr.gpa=\
         &attr.status={status}&version={version}"
    )
}

#[tokio::test]
async fn editing_a_student_to_dismissed_unlinks_them_and_back_relinks_nothing() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    four_linked(&h).await;
    // Give s1 its attributes with a first import.
    let id = previewed(&b, "a.csv", &file(&[line(1, "current")]), "upsert", false).await;
    confirm(&b, &id).await;
    run_jobs(&h, &app).await;
    h.fake_channel().take_sent();

    // The form says what the value does.
    let form = b.get("/admin/students/s1/edit").await.body;
    assert!(form.contains("ถ้าเปลี่ยนเป็นค่าเหล่านี้ (สถานะ: พ้นสภาพ)"), "{form}");

    let v = version(&b, "s1").await;
    let r = b
        .post("/admin/students/s1/edit", &edit_form("dismissed", &v))
        .await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(flash(&b), "ok:kernel.students.saved_left");
    assert_eq!(status_of(&h, "s1").await, "left");
    assert_eq!(live_links(&h, "s1").await, 0);
    let overrides = int(
        &h,
        "SELECT count(*) FROM student WHERE id = 's1' \
         AND EXISTS (SELECT 1 FROM json_each(manual_overrides) WHERE value = 'status')",
        &[],
    )
    .await;
    assert_eq!(overrides, 0, "the status is not a hand override");
    assert_eq!(
        int(
            &h,
            "SELECT count(*) FROM audit_log WHERE action = 'student.status' AND target_id = 's1'",
            &[]
        )
        .await,
        1
    );
    let sent = h.fake_channel().take_sent();
    assert!(
        sent.iter()
            .any(|s| matches!(&s.message, Message::Text(t) if t == REVOKED_NOTICE)),
        "{sent:?}"
    );
    assert_eq!(status_of(&h, "s2").await, "active", "others are untouched");

    // Back to current: active again, still no Link.
    let v = version(&b, "s1").await;
    let r = b
        .post("/admin/students/s1/edit", &edit_form("current", &v))
        .await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(flash(&b), "ok:kernel.students.saved");
    assert_eq!(status_of(&h, "s1").await, "active");
    assert_eq!(live_links(&h, "s1").await, 0);

    // Another value (suspended) changes neither status nor Link of s2.
    let r = b
        .post("/admin/students/s2/edit", &{
            let v = version(&b, "s2").await;
            edit_form("suspended", &v).replace("Old+s1", "Old+s2")
        })
        .await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(status_of(&h, "s2").await, "active");
    assert_eq!(live_links(&h, "s2").await, 1);
}
