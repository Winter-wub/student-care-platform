//! A roster file may hold columns the template does not know: they are
//! skipped, the rest imports, and the preview says which were not
//! imported. A required column missing, or a template column held twice,
//! still refuses the whole file.

mod roster_support;

use roster_support::*;

/// The template's headers, then a column of notes.
const WITH_NOTES: &str = "รหัสนักศึกษา,ชื่อ-สกุล,อีเมล,ภาษา,กลุ่ม,หลักสูตร,ชั้นปี,เกรดเฉลี่ย,หมายเหตุ";

fn file(header: &str, lines: &[&str]) -> Vec<u8> {
    let mut s = format!("{header}\r\n");
    for l in lines {
        s.push_str(l);
        s.push_str("\r\n");
    }
    s.into_bytes()
}

#[tokio::test]
async fn an_unknown_column_is_skipped_with_a_warning_and_the_rest_imports() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    let bytes = file(
        WITH_NOTES,
        &[
            "68000001,นก,,,,MSC,1,3.0,ส่งเอกสารไม่ครบ",
            "68000002,ปลา,,,,MSC,2,,",
        ],
    );
    // The warning does not block, nor does it raise the leave alarm.
    let id = previewed(&b, "a.csv", &bytes, "full", false).await;
    let page = b.get(&format!("/admin/roster/{id}")).await.body;
    let at = page.find("id=\"roster-ignored\"").expect("the warning");
    let card = &page[at..at + page[at..].find("</section>").unwrap()];
    assert!(card.contains("ไม่ได้นำเข้าคอลัมน์ที่ระบบไม่รู้จัก: หมายเหตุ"), "{card}");
    assert!(card.contains("data-ignored=\"1\""), "{card}");
    assert!(page.contains("/confirm"), "it can be confirmed");
    assert!(!page.contains("ไม่ตรงกับแม่แบบ"), "not a header error: {page}");
    assert_eq!(counts(&h, &id).await["preview"]["new"], 2);
    assert_eq!(
        harpseal_testing::a11y::problems(&page),
        Vec::<String>::new()
    );

    confirm(&b, &id).await;
    run_jobs(&h, &app).await;
    assert_eq!(import_text(&h, &id, "state").await, "done");
    assert_eq!(int(&h, "SELECT count(*) FROM student", &[]).await, 2);
    // Its values are stored nowhere in the Students.
    let leaked = "SELECT count(*) FROM student WHERE attributes LIKE '%ส่งเอกสาร%' \
                  OR display_name LIKE '%ส่งเอกสาร%'";
    assert_eq!(int(&h, leaked, &[]).await, 0);
}

#[tokio::test]
async fn a_file_with_no_unknown_column_shows_no_warning() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    let id = previewed(&b, "a.csv", &csv(1..3), "full", false).await;
    let page = b.get(&format!("/admin/roster/{id}")).await.body;
    assert!(!page.contains("roster-ignored"), "{page}");
    assert!(counts(&h, &id).await.get("ignored").is_none());
}

#[tokio::test]
async fn two_unknown_columns_are_named_in_file_order() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    let bytes = file(
        "ที่อยู่,รหัสนักศึกษา,ชื่อ-สกุล,หลักสูตร,ชั้นปี,หมายเหตุ",
        &["บ้าน,68000001,นก,MSC,1,x"],
    );
    let id = previewed(&b, "a.csv", &bytes, "full", false).await;
    let page = b.get(&format!("/admin/roster/{id}")).await.body;
    assert!(
        page.contains("ไม่ได้นำเข้าคอลัมน์ที่ระบบไม่รู้จัก: ที่อยู่, หมายเหตุ"),
        "{page}"
    );
}

#[tokio::test]
async fn a_missing_required_column_still_refuses_the_whole_file() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    // `ชั้นปี` is required; the notes column does not make up for it.
    let bytes = file(
        "รหัสนักศึกษา,ชื่อ-สกุล,หลักสูตร,หมายเหตุ",
        &["68000001,นก,MSC,x", "68000002,ปลา,MSC,y"],
    );
    let r = upload(&b, "a.csv", &bytes, "full").await;
    assert_eq!(flash(&b), "err:kernel.roster.flash_refused");
    let id = import_id(&r);
    assert_eq!(import_text(&h, &id, "state").await, "failed");
    assert_eq!(int(&h, "SELECT count(*) FROM student", &[]).await, 0);
    let page = b.get(&format!("/admin/roster/{id}")).await.body;
    assert!(
        page.contains("หัวคอลัมน์ในไฟล์ไม่ตรงกับแม่แบบ จึงไม่นำเข้าเลย"),
        "{page}"
    );
    assert!(page.contains("data-header=\"missing\""), "{page}");
    assert!(!page.contains("/confirm"), "nothing to confirm");
    // The unknown column is no problem of its own: it only says skipped.
    let report = b.get(&format!("/admin/roster/{id}/report.csv")).await.body;
    assert!(report.contains("1,ชั้นปี,ไม่มีคอลัมน์นี้"), "{report}");
    assert!(!report.contains("หมายเหตุ"), "{report}");
}

#[tokio::test]
async fn a_template_column_held_twice_still_refuses_the_whole_file() {
    let (h, app) = boot().await;
    let b = signed_in(&h, &app, "Officer").await;
    // Required, and may-be-empty: both are ambiguous when repeated.
    for (header, row, column) in [
        (
            "รหัสนักศึกษา,ชื่อ-สกุล,หลักสูตร,ชั้นปี,ชื่อ-สกุล",
            "68000001,นก,MSC,1,นก2",
            "ชื่อ-สกุล",
        ),
        (
            "รหัสนักศึกษา,ชื่อ-สกุล,หลักสูตร,ชั้นปี,อีเมล,อีเมล",
            "68000001,นก,MSC,1,a@x.example,b@x.example",
            "อีเมล",
        ),
    ] {
        let r = upload(&b, "a.csv", &file(header, &[row]), "full").await;
        let id = import_id(&r);
        assert_eq!(import_text(&h, &id, "state").await, "failed", "{column}");
        let page = b.get(&format!("/admin/roster/{id}")).await.body;
        assert!(
            page.contains("data-header=\"repeated\""),
            "{column}: {page}"
        );
        let report = b.get(&format!("/admin/roster/{id}/report.csv")).await.body;
        assert!(
            report.contains(&format!("1,{column},หัวคอลัมน์นี้ซ้ำในไฟล์")),
            "{column}: {report}"
        );
    }
    assert_eq!(int(&h, "SELECT count(*) FROM student", &[]).await, 0);
}
