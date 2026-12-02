//! A blank cell that is allowed changes nothing on re-upload: the Student
//! keeps what is stored, a filled cell replaces it, and a blank the
//! Deployment requires still refuses the file. Fictional Students of Seal
//! Bay University.

mod roster_support;

use harpseal::DeploymentConfig;
use harpseal_testing::{Browser, Harness, TestApp};
use roster_support::*;

/// One Student with every field filled.
const FULL_ROW: &str = "68000001,นก ทะเลใส,nok@student.sealbay.example,en,ปี1;MSC,MSC,1,3.25";
/// The same Student with every cell that may be empty left blank.
const BLANK_ROW: &str = "68000001,นก ทะเลใส,,,,MSC,2,";

/// Whether Student 68000001 still holds [`FULL_ROW`]'s email, Locale, GPA
/// and roster Tags, with `year`.
async fn assert_stored(h: &Harness, year: i64) {
    let sql = format!(
        "SELECT count(*) FROM student WHERE student_code = '68000001' \
         AND email = 'nok@student.sealbay.example' AND locale = 'en' \
         AND json_extract(attributes, '$.gpa') = 3.25 \
         AND json_extract(attributes, '$.year') = {year} AND status = 'active'"
    );
    assert_eq!(int(h, &sql, &[]).await, 1, "the stored values");
    assert_eq!(roster_tags(h, "68000001").await, 2, "ปี1; MSC kept");
}

async fn roster_tags(h: &Harness, code: &str) -> i64 {
    let sql = "SELECT count(*) FROM student_tag st JOIN student s ON s.id = st.student_id \
               WHERE s.student_code = ? AND st.source = 'roster'";
    int(h, sql, &[code]).await
}

/// Previews, confirms and runs an import of `lines`; returns its id.
async fn imported(
    h: &Harness,
    app: &TestApp,
    b: &Browser<'_>,
    lines: &[&str],
    mode: &str,
) -> String {
    let id = previewed(b, "r.csv", &csv_lines(lines), mode, false).await;
    confirm(b, &id).await;
    run_jobs(h, app).await;
    assert_eq!(import_text(h, &id, "state").await, "done");
    id
}

async fn boot_with(config: &str) -> (Harness, TestApp) {
    let h = Harness::new();
    let config = DeploymentConfig::from_toml(config).unwrap();
    let app = h.boot(h.builder().config(config).build().unwrap()).await;
    (h, app)
}

/// Expects `lines` to be refused; returns the report CSV.
async fn refused(h: &Harness, b: &Browser<'_>, lines: &[&str]) -> String {
    let r = upload(b, "r.csv", &csv_lines(lines), "upsert").await;
    assert_eq!(flash(b), "err:kernel.roster.flash_refused", "{lines:?}");
    let id = import_id(&r);
    assert_eq!(import_text(h, &id, "state").await, "failed");
    b.get(&format!("/admin/roster/{id}/report.csv")).await.body
}

#[tokio::test]
async fn a_blank_cell_keeps_the_stored_value_and_a_filled_one_replaces_it() {
    for mode in ["upsert", "full"] {
        let (h, app) = boot().await;
        let b = signed_in(&h, &app, "Officer").await;
        imported(&h, &app, &b, &[FULL_ROW], mode).await;

        // Only the year is given, besides the required cells.
        let id = imported(&h, &app, &b, &[BLANK_ROW], mode).await;
        let c = counts(&h, &id).await;
        assert_eq!(c["preview"]["updated"], 1, "{mode}: {c}");
        assert_eq!(c["preview"]["empty_email"], 0, "{mode}: they have one");
        assert!(c["warnings"]["total"].as_u64().unwrap_or(0) == 0, "{c}");
        assert_stored(&h, 2).await;

        // The same file again changes nothing.
        let id = imported(&h, &app, &b, &[BLANK_ROW], mode).await;
        assert_eq!(counts(&h, &id).await["preview"]["unchanged"], 1, "{mode}");
        assert_stored(&h, 2).await;

        // Filled cells replace the stored values, the Tags included.
        let new = "68000001,นก ทะเลใส,new@student.sealbay.example,th,ปี2,MSC,2,2.5";
        imported(&h, &app, &b, &[new], mode).await;
        let sql = "SELECT count(*) FROM student WHERE student_code = '68000001' \
                   AND email = 'new@student.sealbay.example' AND locale = 'th' \
                   AND json_extract(attributes, '$.gpa') = 2.5";
        assert_eq!(int(&h, sql, &[]).await, 1, "{mode}");
        assert_eq!(roster_tags(&h, "68000001").await, 1, "{mode}: ปี2 only");
    }
}

#[tokio::test]
async fn a_new_student_with_blank_cells_starts_empty_and_is_warned_about() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    imported(&h, &app, &b, &[FULL_ROW], "upsert").await;
    let lines = [BLANK_ROW, "68000002,ปลา ทะเลใส,,,,MSC,1,"];
    let id = imported(&h, &app, &b, &lines, "upsert").await;
    let c = counts(&h, &id).await;
    assert_eq!(c["preview"]["new"], 1, "{c}");
    assert_eq!(c["preview"]["empty_email"], 1, "{c}");
    // Only the Student left without an email is named.
    assert_eq!(c["warnings"]["classes"]["missing_email"], 1, "{c}");
    assert_eq!(c["warnings"]["problems"][0]["student"], "68000002", "{c}");
    let sql = "SELECT count(*) FROM student WHERE student_code = '68000002' \
               AND email IS NULL AND locale = 'th' \
               AND json_extract(attributes, '$.gpa') IS NULL";
    assert_eq!(int(&h, sql, &[]).await, 1);
    assert_eq!(roster_tags(&h, "68000002").await, 0);
}

#[tokio::test]
async fn a_required_blank_still_refuses_the_file_whatever_is_stored() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    imported(&h, &app, &b, &[FULL_ROW], "upsert").await;
    for (line, column) in [
        ("68000001,นก ทะเลใส,,,,MSC,,", "2,ชั้นปี,ต้องมีค่า"),
        ("68000001,นก ทะเลใส,,,,,1,", "2,หลักสูตร,ต้องมีค่า"),
        ("68000001,,,,,MSC,1,", "2,ชื่อ-สกุล,ต้องมีค่า"),
    ] {
        let report = refused(&h, &b, &[line]).await;
        assert!(report.contains(column), "{column}: {report}");
    }
    assert_stored(&h, 1).await;

    // A Deployment that asks every row for an email refuses a blank one,
    // also for a Student who has one stored.
    let config = CONFIG.replace("[roster]\n", "[roster]\nblocking = [\"missing_email\"]\n");
    let (h, app) = boot_with(&config).await;
    let b = signed_in(&h, &app, "Officer").await;
    imported(&h, &app, &b, &[FULL_ROW], "upsert").await;
    let report = refused(&h, &b, &[BLANK_ROW]).await;
    assert!(report.contains("2,อีเมล,"), "{report}");
    assert_stored(&h, 1).await;
}

#[tokio::test]
async fn a_blank_cell_that_keeps_an_email_still_counts_it_as_taken() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    imported(&h, &app, &b, &[FULL_ROW], "upsert").await;
    // 68000001 keeps nok@; 68000002 is given the same address.
    let other = "68000002,ปลา ทะเลใส,nok@student.sealbay.example,,,MSC,1,";
    let id = previewed(
        &b,
        "r.csv",
        &csv_lines(&[BLANK_ROW, other]),
        "upsert",
        false,
    )
    .await;
    let c = counts(&h, &id).await;
    assert_eq!(c["warnings"]["classes"]["duplicate_email"], 1, "{c}");
    assert_eq!(c["warnings"]["problems"][0]["student"], "68000002", "{c}");
}

const CONDITIONAL: &str = r#"
name = "Seal Bay University (standing)"
default_locale = "th"
[student]
id_pattern = '########'
[roles]
Officer = ["kernel.student.view", "kernel.roster.view", "kernel.roster.import"]
[roster]
student_code = "รหัส"
display_name = "ชื่อ"
email = "อีเมล"
left_when = { standing = ["dismissed"] }
[roster.attributes.standing]
column = "สถานะ"
type = "enum"
values = ["current", "graduated", "dismissed"]
optional = true
[roster.attributes.year]
column = "ชั้นปี"
type = "integer"
optional_when = { standing = ["graduated", "dismissed"] }
[roster.attributes.cohort]
column = "รุ่น"
type = "integer"
optional = true
required_when = { standing = ["graduated"] }
"#;

fn standing_file(line: &str) -> Vec<u8> {
    format!("รหัส,ชื่อ,อีเมล,สถานะ,ชั้นปี,รุ่น\r\n{line}\r\n").into_bytes()
}

#[tokio::test]
async fn conditional_attributes_keep_their_values_and_stay_required() {
    let (h, app) = boot_with(CONDITIONAL).await;
    let b = signed_in(&h, &app, "Officer").await;
    let load = |line: &'static str| {
        let (h, app, b) = (&h, &app, &b);
        async move {
            let id = previewed(b, "r.csv", &standing_file(line), "upsert", false).await;
            confirm(b, &id).await;
            run_jobs(h, app).await;
            assert_eq!(import_text(h, &id, "state").await, "done", "{line}");
        }
    };
    let holds = |year: &'static str| {
        let h = &h;
        async move {
            let sql = "SELECT count(*) FROM student \
                       WHERE json_extract(attributes, '$.year') = CAST(? AS INTEGER)";
            int(h, sql, &[year]).await
        }
    };
    load("68000001,นก,,current,4,").await;
    // A graduate's blank year keeps the stored one.
    load("68000001,นก,,graduated,,7").await;
    assert_eq!(holds("4").await, 1);

    // A graduate's cohort is required by the row, stored or not.
    let r = upload(
        &b,
        "r.csv",
        &standing_file("68000001,นก,,graduated,,"),
        "upsert",
    )
    .await;
    assert_eq!(flash(&b), "err:kernel.roster.flash_refused");
    assert_eq!(import_text(&h, &import_id(&r), "state").await, "failed");

    // A blank status does not bring a left Student back.
    load("68000001,นก,,dismissed,,").await;
    let left = "SELECT count(*) FROM student WHERE status = 'left'";
    assert_eq!(int(&h, left, &[]).await, 1);
    load("68000001,นก,,,5,").await;
    assert_eq!(int(&h, left, &[]).await, 1);
    let kept = "SELECT count(*) FROM student \
                WHERE json_extract(attributes, '$.standing') = 'dismissed' \
                AND json_extract(attributes, '$.cohort') = 7";
    assert_eq!(int(&h, kept, &[]).await, 1);
}
