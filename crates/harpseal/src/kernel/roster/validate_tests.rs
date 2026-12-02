use super::*;
use crate::kernel::roster::file::parse;
use crate::kernel::roster::file::{FileError, HeaderMismatch};
use crate::kernel::roster::test_config;
use serde_json::json;

const HEAD: &str = "รหัสนักศึกษา,ชื่อ-สกุล,อีเมล,ภาษา,กลุ่ม,หลักสูตร,ชั้นปี,เกรดเฉลี่ย\n";

fn check(body: &str) -> Result<Valid, Vec<Problem>> {
    let c = test_config();
    let rows = parse(format!("{HEAD}{body}").as_bytes(), "r.csv", &c.roster).unwrap();
    validate(&rows, &c)
}

/// The blocking problems of a refused file.
fn reasons(body: &str) -> Vec<(usize, String, String)> {
    check(body)
        .unwrap_err()
        .into_iter()
        .filter(|p| p.severity.is_blocking())
        .map(|p| (p.row, p.column, p.reason))
        .collect()
}

fn one(row: usize, column: &str, reason: &str) -> Vec<(usize, String, String)> {
    vec![(row, column.into(), reason.into())]
}

#[test]
fn a_valid_row_becomes_a_record() {
    let v = check(
        "68010001,นก ทะเล,s68010001@student.sealbay.example,,\"ปี1; MSC;;ปี1\",MSC,1,3.5\n\
         68010002,ปลา ทอง,,en,,MSC-Intl,2,\n",
    )
    .unwrap();
    assert_eq!(v.empty_email, 1);
    let r = &v.records[0];
    assert_eq!((r.row, r.code.as_str()), (2, "68010001"));
    assert_eq!(r.fields.locale, Locale::th(), "empty locale: the default");
    assert_eq!(r.tags, vec!["ปี1".to_string(), "MSC".into()]);
    assert_eq!(r.fields.attributes["year"], 1);
    assert_eq!(r.fields.attributes["gpa"], 3.5);
    assert_eq!(r.fields.status, "active");
    let r = &v.records[1];
    assert_eq!(r.fields.email, None);
    assert_eq!(r.fields.locale, Locale::en());
    assert!(!r.fields.attributes.contains_key("gpa"), "optional, empty");
    assert!(r.tags.is_empty());
}

#[test]
fn a_bad_student_id_is_refused() {
    assert_eq!(
        reasons("6801000X,นก,,,,MSC,1,\n"),
        one(2, "รหัสนักศึกษา", "bad_code")
    );
    assert_eq!(reasons(",นก,,,,MSC,1,\n"), one(2, "รหัสนักศึกษา", "required"));
}

#[test]
fn a_duplicate_student_id_is_refused_on_its_second_row() {
    assert_eq!(
        reasons("68010001,นก,,,,MSC,1,\n68010001,ปลา,,,,MSC,1,\n"),
        one(3, "รหัสนักศึกษา", "duplicate_code")
    );
}

#[test]
fn a_bad_email_only_warns_and_the_row_imports() {
    for bad in [
        "nok",
        "nok@sealbay",
        "a b@x.example",
        "a@-x.example",
        "a@x..example",
    ] {
        let v = check(&format!("68010001,นก,{bad},,,MSC,1,\n")).unwrap();
        let w: Vec<_> = v.warnings.iter().map(|p| p.reason.as_str()).collect();
        assert!(w.contains(&"invalid_email"), "{bad}: {w:?}");
        assert_eq!(
            v.records[0].fields.email.as_deref(),
            Some(bad),
            "kept as typed"
        );
    }
    assert!(is_email("first.last+tag@student.sealbay.example"));
}

#[test]
fn attribute_types_enums_and_required_values() {
    assert_eq!(
        reasons("68010001,นก,,,,MBA,1,\n"),
        one(2, "หลักสูตร", "not_in_list")
    );
    assert_eq!(
        reasons("68010001,นก,,,,MSC,one,\n"),
        one(2, "ชั้นปี", "not_integer")
    );
    assert_eq!(
        reasons("68010001,นก,,,,MSC,1,x\n"),
        one(2, "เกรดเฉลี่ย", "not_number")
    );
    assert_eq!(
        reasons("68010001,นก,,,,,1,\n"),
        one(2, "หลักสูตร", "required")
    );
    assert_eq!(
        reasons("68010001,,,,,MSC,1,\n"),
        one(2, "ชื่อ-สกุล", "required")
    );
}

#[test]
fn tags_locale_and_every_problem_is_listed() {
    assert_eq!(
        reasons("68010001,นก,,,\"ปี1,MSC\",MSC,1,\n"),
        one(2, "กลุ่ม", "tag_separator")
    );
    assert_eq!(
        reasons("68010001,นก,,ภาษาไทย,,MSC,1,\n"),
        one(2, "ภาษา", "bad_locale")
    );
    let all = reasons("x,,bad,,,MBA,,\n");
    assert_eq!(all.len(), 4, "{all:?}");
}

#[test]
fn file_errors_become_reports() {
    let p = file_problems(&FileError::Headers(vec![HeaderMismatch {
        sheet: String::new(),
        row: 1,
        missing: vec!["อีเมล".into()],
        repeated: vec!["หมายเหตุ".into()],
        whole: None,
        found: Vec::new(),
    }]));
    assert_eq!(p[0], Problem::new(1, "อีเมล", "missing_header"));
    assert_eq!(p[1], Problem::new(1, "หมายเหตุ", "repeated_header"));
    assert_eq!(
        file_problems(&FileError::Unsupported),
        vec![Problem::new(0, "", "unsupported")]
    );
}

#[test]
fn more_than_20_tags_are_refused() {
    let tags: Vec<String> = (0..21).map(|i| format!("g{i}")).collect();
    let line = format!("68010001,นก,,,\"{}\",MSC,1,\n", tags.join(";"));
    assert_eq!(reasons(&line), one(2, "กลุ่ม", "too_many_tags"));
    let ok = format!("68010001,นก,,,\"{}\",MSC,1,\n", tags[..20].join(";"));
    assert!(check(&ok).is_ok());
}

#[test]
fn without_a_pattern_codes_follow_the_chat_flow_default() {
    let mut c = test_config();
    c.student.id_pattern = None;
    let rows = |codes: &str| {
        let body = format!("{HEAD}{codes}");
        parse(body.as_bytes(), "r.csv", &c.roster).unwrap()
    };
    let bad = validate(&rows("abc,นก,,,,MSC,1,\nab cd,ปลา,,,,MSC,1,\n"), &c).unwrap_err();
    let bad: Vec<_> = bad.iter().filter(|p| p.severity.is_blocking()).collect();
    assert_eq!(bad.len(), 2, "{bad:?}");
    assert!(bad.iter().all(|p| p.reason == "bad_code"));
    assert!(validate(&rows("SBU-2026-01,นก,,,,MSC,1,\n"), &c).is_ok());
}

#[test]
fn a_column_left_out_is_kept_not_checked() {
    // #154: no email column, so no "missing email" warning per row.
    let c = test_config();
    let text = "รหัสนักศึกษา,ชื่อ-สกุล,หลักสูตร,ชั้นปี\n68010001,นก,MSC,1\n";
    let read = crate::kernel::roster::file::read(text.as_bytes(), "r.csv", &c.roster).unwrap();
    let v = validate_in(&read.rows, &c, &Taken::default(), &read.absent).unwrap();
    assert!(v.warnings.is_empty(), "{:?}", v.warnings);
    assert_eq!(v.empty_email, 0);
    let keep = &v.records[0].keep;
    use crate::kernel::roster::keep::Kept;
    let want = [
        Kept::Email,
        Kept::Locale,
        Kept::Tags,
        Kept::Attribute("gpa".into()),
    ];
    assert_eq!(keep, &want);
}

#[test]
fn a_bad_cell_echoes_its_value() {
    let got = check("6801OO05,นก,,,,MSC,1,\n").unwrap_err();
    let p = got.iter().find(|p| p.reason == "bad_code").unwrap();
    assert_eq!(p.value, "6801OO05");
    let p = got.iter().find(|p| p.reason == "missing_email").unwrap();
    assert!(p.value.is_empty(), "an empty cell echoes nothing");
}

/// `optional_when` / `required_when`: a year only current Students need,
/// a cohort only graduates need.
fn check_conditional(body: &str) -> Result<Valid, Vec<Problem>> {
    let c = crate::DeploymentConfig::from_toml(CONDITIONAL).unwrap();
    let rows = parse(body.as_bytes(), "r.csv", &c.roster).unwrap();
    validate(&rows, &c)
}

const CONDITIONAL: &str = r#"
name = "Seal Bay University (conditional)"
default_locale = "th"
[student]
id_pattern = '########'
[roster]
student_code = "รหัส"
display_name = "ชื่อ"
email = "อีเมล"
[roster.attributes.status]
column = "สถานะ"
type = "enum"
values = ["current", "graduated"]
value_labels = { graduated = { th = "ศิษย์เก่า" } }
[roster.attributes.year]
column = "ชั้นปี"
type = "integer"
optional_when = { status = ["graduated"] }
[roster.attributes.cohort]
column = "รุ่น"
type = "integer"
optional = true
required_when = { status = ["graduated"] }
"#;

#[test]
fn a_conditional_attribute_is_required_by_the_rows_other_value() {
    let head = "รหัส,ชื่อ,อีเมล,สถานะ,ชั้นปี,รุ่น\n";
    let v = check_conditional(&format!(
        "{head}68010001,นก,,current,3,\n68010002,ปลา,,ศิษย์เก่า,,2\n"
    ))
    .unwrap();
    assert_eq!(v.records[0].fields.attributes["year"], 3);
    let g = &v.records[1].fields.attributes;
    assert_eq!(
        (g["status"].as_str(), &g["cohort"]),
        (Some("graduated"), &json!(2))
    );
    assert!(
        !g.contains_key("year"),
        "a graduate's blank year is stored as none"
    );
    let problems: Vec<(usize, String, String)> = check_conditional(&format!(
        "{head}68010001,นก,,current,,\n68010002,ปลา,,graduated,,\n68010003,หอย,,bad,,\n"
    ))
    .unwrap_err()
    .into_iter()
    .filter(|p| p.severity.is_blocking())
    .map(|p| (p.row, p.column, p.reason))
    .collect();
    assert_eq!(
        problems,
        vec![
            (2, "ชั้นปี".into(), "required_here".into()),
            (3, "รุ่น".into(), "required_here".into()),
            // A refused status decides nothing: only its own problem.
            (4, "สถานะ".into(), "not_in_list".into()),
        ]
    );
    // The year column is required; the cohort column may be left out.
    let c = crate::DeploymentConfig::from_toml(CONDITIONAL).unwrap();
    let required = crate::kernel::roster::file::required_headers(&c.roster);
    assert!(required.iter().any(|h| h == "ชั้นปี"));
    assert!(!required.iter().any(|h| h == "รุ่น"));
}
