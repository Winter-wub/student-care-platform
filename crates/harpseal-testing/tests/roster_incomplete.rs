//! A roster row with missing data (no email, no year level for a current
//! Student) imports: the preview and the result say which rows and which
//! column, the Student shows as having missing data until a corrected file
//! or Staff fill it, and the chat flow asks them to contact Staff. A row
//! that cannot be identified, or holds an invalid value, still refuses the
//! file. Fictional Students of Seal Bay University.

mod roster_support;
mod support;

use harpseal::{DeploymentConfig, Statement};
use harpseal_testing::{Browser, Harness, TestApp};
use roster_support::{
    confirm, counts, flash, import_id, import_text, int, previewed, run_jobs, signed_in, upload,
};
use support::{Chat, text_of};

const CONFIG: &str = r#"
name = "Seal Bay University (missing data)"
default_locale = "th"
utc_offset = "+07:00"

[student]
id_pattern = '########'

[roles]
Officer = ["kernel.student.view", "kernel.student.edit",
           "kernel.roster.view", "kernel.roster.import"]

[roster]
student_code = "รหัสนักศึกษา"
display_name = "ชื่อ-สกุล"
email = "อีเมล"
# Missing data only warns; a malformed email refuses the file.
blocking = ["invalid_email"]

[roster.attributes.standing]
column = "สถานะ"
type = "enum"
values = ["current", "graduated"]
label = { th = "สถานะ", en = "Standing" }
order = 1

[roster.attributes.year]
column = "ชั้นปี"
type = "integer"
min = 1
max = 6
optional_when = { standing = ["graduated"] }
label = { th = "ชั้นปี", en = "Year" }
order = 2
"#;

const HEAD: &str = "รหัสนักศึกษา,ชื่อ-สกุล,อีเมล,สถานะ,ชั้นปี";

/// Rows 2 to 6 of the file: complete, no email, no year, neither, and a
/// graduate who needs no year.
const GAPS: [&str; 5] = [
    "68000001,Complete,s1@student.sealbay.example,current,1",
    "68000002,NoEmail,,current,2",
    "68000003,NoYear,s3@student.sealbay.example,current,",
    "68000004,Neither,,current,",
    "68000005,Graduate,s5@student.sealbay.example,graduated,",
];

async fn boot() -> (Harness, TestApp) {
    let h = Harness::new();
    let config = DeploymentConfig::from_toml(CONFIG).unwrap();
    let app = h.boot(h.builder().config(config).build().unwrap()).await;
    (h, app)
}

fn file(lines: &[&str]) -> Vec<u8> {
    format!("{HEAD}\r\n{}\r\n", lines.join("\r\n")).into_bytes()
}

/// Uploads (`upsert`), confirms and runs the import; returns its id.
async fn imported(h: &Harness, app: &TestApp, b: &Browser<'_>, lines: &[&str]) -> String {
    let id = previewed(b, "r.csv", &file(lines), "upsert", false).await;
    confirm(b, &id).await;
    run_jobs(h, app).await;
    assert_eq!(import_text(h, &id, "state").await, "done");
    id
}

async fn student_id(h: &Harness, code: &str) -> String {
    let st = Statement::new("SELECT id FROM student WHERE student_code = ?").bind(code);
    let rows = h.db().query(st).await.unwrap();
    rows.get(0, "id")
        .and_then(|v| v.as_text())
        .expect("the Student")
        .to_string()
}

/// The Student's page.
async fn detail(h: &Harness, b: &Browser<'_>, code: &str) -> String {
    let id = student_id(h, code).await;
    b.get(&format!("/admin/students/{id}")).await.body
}

/// The card saying what the Student lacks, if the page has one.
fn lacking(page: &str) -> Option<&str> {
    let at = page.find("id=\"student-missing\"")?;
    let card = &page[at..];
    Some(&card[..card.find("</div>").unwrap()])
}

/// Which of the file's names the missing-data filter lists.
async fn flagged(b: &Browser<'_>) -> Vec<&'static str> {
    let list = b.get("/admin/students?missing=1").await.body;
    ["Complete", "NoEmail", "NoYear", "Neither", "Graduate"]
        .into_iter()
        .filter(|n| list.contains(&format!(">{n}</a>")))
        .collect()
}

/// The preview's and result's card of rows with missing data.
fn assert_summary(page: &str) {
    assert!(
        page.contains("id=\"roster-incomplete\" data-rows=\"3\""),
        "{page}"
    );
    assert!(page.contains("แถวที่ข้อมูลไม่ครบ: 3 แถว"), "{page}");
    for (column, rows) in [("อีเมล", "3, 5"), ("ชั้นปี", "4, 5")] {
        let line = format!(
            "<li data-column=\"{column}\" data-count=\"2\"><strong>{column}</strong>: \
             2 แถว (แถว {rows})</li>"
        );
        assert!(page.contains(&line), "{line}\n{page}");
    }
}

#[tokio::test]
async fn rows_with_missing_data_import_with_a_summary_and_a_flag() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    let id = previewed(&b, "r.csv", &file(&GAPS), "upsert", false).await;
    let w = &counts(&h, &id).await["warnings"];
    assert_eq!(w["classes"]["missing_email"], 2);
    assert_eq!(w["classes"]["missing_required"], 2);
    let preview = b.get(&format!("/admin/roster/{id}")).await.body;
    assert_summary(&preview);
    assert!(!preview.contains("data-severity=\"blocking\""));

    confirm(&b, &id).await;
    run_jobs(&h, &app).await;
    assert_eq!(import_text(&h, &id, "state").await, "done");
    assert_eq!(int(&h, "SELECT count(*) FROM student", &[]).await, 5);
    let done = b.get(&format!("/admin/roster/{id}")).await.body;
    assert_summary(&done);
    assert!(
        done.contains("href=\"/admin/students?missing=1\""),
        "{done}"
    );

    assert_eq!(flagged(&b).await, ["NoEmail", "NoYear", "Neither"]);
    let page = detail(&h, &b, "68000004").await;
    let card = lacking(&page).expect("what is missing");
    assert!(card.contains("ข้อมูลไม่ครบ"), "{card}");
    assert!(card.contains("ไม่มีอีเมล") && card.contains("ชั้นปี"), "{card}");
    let page = detail(&h, &b, "68000003").await;
    let card = lacking(&page).expect("what is missing");
    assert!(card.contains("ชั้นปี") && !card.contains("ไม่มีอีเมล"), "{card}");
    for code in ["68000001", "68000005"] {
        let page = detail(&h, &b, code).await;
        assert!(lacking(&page).is_none(), "{code} is complete");
    }
}

#[tokio::test]
async fn a_row_without_an_id_or_with_an_invalid_value_still_refuses_the_file() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    for (bad, problem) in [
        (",NoId,x@student.sealbay.example,current,1", "ต้องมีค่า"),
        ("6800,ShortId,,current,1", "รหัสนักศึกษาไม่ตรงรูปแบบ"),
        (
            "68000009,BadEmail,nok@sealbay,current,1",
            "รูปแบบอีเมลไม่ถูกต้อง",
        ),
        ("68000009,BadYear,,current,9", "1–6"),
    ] {
        let r = upload(&b, "r.csv", &file(&[GAPS[1], bad]), "upsert").await;
        assert_eq!(flash(&b), "err:kernel.roster.flash_refused", "{bad}");
        let id = import_id(&r);
        assert_eq!(import_text(&h, &id, "state").await, "failed");
        let report = b.get(&format!("/admin/roster/{id}/report.csv")).await.body;
        assert!(report.contains(problem), "{bad}: {report}");
    }
    assert_eq!(int(&h, "SELECT count(*) FROM student", &[]).await, 0);
}

#[tokio::test]
async fn a_corrected_file_or_a_staff_edit_fills_the_gap_and_clears_the_flag() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    imported(&h, &app, &b, &GAPS).await;

    // The corrected rows alone, added and updated by student id.
    let fixed = [
        "68000002,NoEmail,s2@student.sealbay.example,current,2",
        "68000003,NoYear,s3@student.sealbay.example,current,3",
    ];
    let id = imported(&h, &app, &b, &fixed).await;
    assert_eq!(counts(&h, &id).await["result"]["updated"], 2);
    let done = b.get(&format!("/admin/roster/{id}")).await.body;
    assert!(!done.contains("id=\"roster-incomplete\""), "{done}");
    assert_eq!(int(&h, "SELECT count(*) FROM student", &[]).await, 5);
    assert_eq!(flagged(&b).await, ["Neither"]);
    assert!(lacking(&detail(&h, &b, "68000002").await).is_none());

    // The last one by hand, on the edit form.
    let sid = student_id(&h, "68000004").await;
    let form = b.get(&format!("/admin/students/{sid}/edit")).await.body;
    let version = form
        .split("name=\"version\" value=\"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .expect("the form's version");
    let r = b
        .post(
            &format!("/admin/students/{sid}/edit"),
            &format!("version={version}&email=s4%40student.sealbay.example&attr.year=4"),
        )
        .await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert!(flagged(&b).await.is_empty());
}

#[tokio::test]
async fn a_student_without_an_email_is_asked_to_contact_staff_to_link() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    imported(&h, &app, &b, &GAPS).await;
    let mut c = Chat::new(&h, &app, "u1");
    c.follow().await;
    c.press("kernel.consent.accept").await;
    let said = text_of(&c.text("68000002").await[0]);
    assert!(said.contains("กรุณาติดต่อเจ้าหน้าที่เพื่อเพิ่มอีเมล"), "{said}");
    assert!(h.emails().is_empty(), "no code is sent");
    for table in ["verification_challenge", "link"] {
        let n = int(&h, &format!("SELECT count(*) FROM {table}"), &[]).await;
        assert_eq!(n, 0, "{table}");
    }
}
