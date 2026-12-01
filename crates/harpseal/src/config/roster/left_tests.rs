use serde_json::{Map, Value as Json, json};

use crate::DeploymentConfig;
use crate::message::Locale;

const STATUS: &str = "[roster.attributes.status]\ncolumn = \"สถานะ\"\ntype = \"enum\"\n\
    values = [\"current\", \"suspended\", \"graduated\", \"dismissed\"]\n\
    value_labels = { dismissed = { th = \"พ้นสภาพ\", en = \"Dismissed\" } }\n\
    label = { th = \"สถานะ\", en = \"Status\" }\n\
    [roster.attributes.year]\ncolumn = \"ชั้นปี\"\ntype = \"integer\"\n";

fn config(left_when: &str) -> crate::Result<DeploymentConfig> {
    DeploymentConfig::from_toml(&format!(
        "name = \"X\"\ndefault_locale = \"th\"\n[roster]\n{left_when}\n{STATUS}"
    ))
}

fn attrs(v: Json) -> Map<String, Json> {
    v.as_object().cloned().unwrap_or_default()
}

#[test]
fn only_the_listed_values_make_a_student_left() {
    let c = config("left_when = { status = [\"dismissed\"] }").unwrap();
    let r = &c.roster;
    assert!(r.left_for(&attrs(json!({ "status": "dismissed" }))));
    for kept in ["current", "suspended", "graduated"] {
        assert!(!r.left_for(&attrs(json!({ "status": kept }))), "{kept}");
    }
    assert!(!r.left_for(&Map::new()), "no status matches none");
    assert!(!r.left_for(&attrs(json!({ "status": null }))));
    assert!(!r.left_for(&attrs(json!({ "year": 2 }))));
    // Several values are allowed.
    let two = config("left_when = { status = [\"dismissed\", \"suspended\"] }").unwrap();
    assert!(
        two.roster
            .left_for(&attrs(json!({ "status": "suspended" })))
    );
}

#[test]
fn without_left_when_nobody_is_left_by_an_attribute() {
    let c = config("").unwrap();
    assert!(c.roster.left_when.is_empty());
    assert!(!c.roster.left_for(&attrs(json!({ "status": "dismissed" }))));
    assert!(
        c.roster
            .left_when_text(&Locale::th(), &Locale::th())
            .is_none()
    );
}

#[test]
fn the_condition_reads_with_labels() {
    let c = config("left_when = { status = [\"dismissed\", \"current\"] }").unwrap();
    let (th, en) = (Locale::th(), Locale::en());
    let text = |l: &Locale| c.roster.left_when_text(l, &th).unwrap();
    assert_eq!(text(&th), "สถานะ: พ้นสภาพ, current");
    assert_eq!(text(&en), "Status: Dismissed, current");
}

#[test]
fn a_bad_left_when_is_refused() {
    for bad in [
        "left_when = { status = [] }",
        "left_when = { status = [\"gone\"] }",
        "left_when = { status = [\"dismissed\", \"dismissed\"] }",
        "left_when = { nothing = [\"dismissed\"] }",
        "left_when = { year = [\"2\"] }",
        "left_when = { status = [\"dismissed\"], year = [\"2\"] }",
    ] {
        let err = config(bad).unwrap_err().to_string();
        assert!(err.contains("left_when"), "{bad}: {err}");
    }
}
