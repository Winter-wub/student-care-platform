//! The "columns not imported" warning of the preview: each column the file
//! holds that the template does not know (a column of notes, say), in file
//! order, with the sheets that hold it (none named for a CSV, or when
//! every sheet holds it). It does not block the import: the column is
//! skipped whole, its values neither read nor stored.

use maud::{Markup, html};

use super::file::Ignored;
use super::store::Import;
use super::view::View;

/// The warning; nothing when the file holds no unknown column.
pub(super) fn card(v: &View<'_>, imp: &Import) -> Markup {
    let columns = columns(&imp.counts.ignored);
    if columns.is_empty() {
        return html! {};
    }
    let list = columns
        .iter()
        .map(|(h, sheets)| {
            if sheets.is_empty() {
                (*h).to_string()
            } else {
                format!("{h} ({})", sheets.join(", "))
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    html! {
        section class="card" id="roster-ignored" data-ignored=(columns.len()) {
            p class="note warn-note" {
                (v.t("kernel.roster.ignored_line").replace("{columns}", &list))
            }
            p class="muted" { (v.t("kernel.roster.ignored_help")) }
        }
    }
}

/// Each ignored column in file order (the first sheet that holds it
/// first), with the sheets that hold it (none when no sheet is named).
fn columns(ignored: &[Ignored]) -> Vec<(&str, Vec<&str>)> {
    let all_sheets = ignored.iter().all(|a| a.sheet.is_empty());
    let mut out: Vec<(&str, Vec<&str>)> = Vec::new();
    for a in ignored {
        for h in &a.columns {
            let at = match out.iter().position(|(c, _)| c == h) {
                Some(at) => at,
                None => {
                    out.push((h.as_str(), Vec::new()));
                    out.len() - 1
                }
            };
            if !all_sheets && !out[at].1.contains(&a.sheet.as_str()) {
                out[at].1.push(a.sheet.as_str());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ignored(sheet: &str, columns: &[&str]) -> Ignored {
        Ignored {
            sheet: sheet.into(),
            columns: columns.iter().map(ToString::to_string).collect(),
        }
    }

    #[test]
    fn a_csv_names_no_sheet() {
        let c = [ignored("", &["หมายเหตุ", "ที่อยู่"])];
        assert_eq!(columns(&c), vec![("หมายเหตุ", vec![]), ("ที่อยู่", vec![])]);
    }

    #[test]
    fn a_column_is_named_once_with_the_sheets_that_hold_it() {
        let c = [
            ignored("ปี 1", &["หมายเหตุ"]),
            ignored("ปี 2", &["ที่อยู่", "หมายเหตุ"]),
        ];
        assert_eq!(
            columns(&c),
            vec![("หมายเหตุ", vec!["ปี 1", "ปี 2"]), ("ที่อยู่", vec!["ปี 2"])]
        );
    }
}
