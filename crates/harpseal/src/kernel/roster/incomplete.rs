//! The rows of a file with missing data: no email (`missing_email`) or a
//! blank required attribute (`missing_required`). They import; the preview
//! and the import's page say how many there are and, per column, which
//! rows. Counted over every warning, so the figures stay right when the
//! warning list is cut at `MAX_PROBLEMS`. Holds row numbers only, no
//! Student, so it outlives the pruning of `prune.rs`.

use std::collections::BTreeSet;

use maud::{Markup, html};
use serde::{Deserialize, Serialize};

use super::store::Import;
use super::validate::Problem;
use super::view::View;
use crate::ui::number;

/// The warning classes that mean a value is missing.
const CLASSES: [&str; 2] = ["missing_email", "missing_required"];

/// Most rows named per column; the rest are only counted.
const SHOWN_ROWS: usize = 100;

/// The rows with missing data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Incomplete {
    /// Rows missing at least one value; a row missing two counts once.
    pub(crate) rows: u64,
    /// One entry per column with a gap, in the order first met.
    pub(crate) columns: Vec<Column>,
}

/// The rows missing one column.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Column {
    /// The column's header, as the file holds it.
    pub(crate) column: String,
    pub(crate) count: u64,
    /// The first [`SHOWN_ROWS`] of them.
    pub(crate) rows: Vec<Place>,
}

/// A row of the file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Place {
    /// The XLSX sheet; empty for a CSV.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) sheet: String,
    pub(crate) row: usize,
}

impl Incomplete {
    /// The gaps among `warnings` (all of them, not the list a report
    /// keeps).
    pub(crate) fn of(warnings: &[Problem]) -> Self {
        let mut out = Self::default();
        let mut seen: BTreeSet<(&str, usize)> = BTreeSet::new();
        for p in warnings {
            if !CLASSES.contains(&p.reason.as_str()) {
                continue;
            }
            seen.insert((&p.sheet, p.row));
            let at = out.columns.iter().position(|c| c.column == p.column);
            let at = at.unwrap_or_else(|| {
                out.columns.push(Column {
                    column: p.column.clone(),
                    ..Column::default()
                });
                out.columns.len() - 1
            });
            let column = &mut out.columns[at];
            column.count += 1;
            if column.rows.len() < SHOWN_ROWS {
                column.rows.push(Place {
                    sheet: p.sheet.clone(),
                    row: p.row,
                });
            }
        }
        out.rows = seen.len() as u64;
        out
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.rows == 0
    }
}

/// `2, 5`, or `ปี 1: 2, 5; ปี 2: 3` for rows of named sheets. Plain digits:
/// the commas separate rows.
fn places(rows: &[Place]) -> String {
    let mut sheets: Vec<(&str, Vec<String>)> = Vec::new();
    for p in rows {
        match sheets.iter_mut().find(|(s, _)| *s == p.sheet) {
            Some((_, list)) => list.push(p.row.to_string()),
            None => sheets.push((&p.sheet, vec![p.row.to_string()])),
        }
    }
    sheets
        .iter()
        .map(|(sheet, list)| match *sheet {
            "" => list.join(", "),
            s => format!("{s}: {}", list.join(", ")),
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The card of the preview and of a confirmed import; nothing when no row
/// has a gap.
pub(super) fn card(v: &View<'_>, imp: &Import) -> Markup {
    let found = &imp.counts.warnings.incomplete;
    if found.is_empty() {
        return html! {};
    }
    let title = v
        .t("kernel.roster.incomplete_title")
        .replace("{count}", &number(found.rows));
    // Only once Students were written is there someone to look for.
    let find = imp.state == "done" && v.staff.can("kernel.student.view");
    html! {
        div class="card" id="roster-incomplete" data-rows=(found.rows) {
            h2 { (title) }
            p class="muted" { (v.t("kernel.roster.incomplete_help")) }
            ul class="classes" {
                @for c in &found.columns {
                    li data-column=(c.column) data-count=(c.count) {
                        strong { (c.column) } ": "
                        (v.t("kernel.roster.incomplete_field")
                            .replace("{count}", &number(c.count))
                            .replace("{rows}", &places(&c.rows)))
                        @let more = c.count.saturating_sub(c.rows.len() as u64);
                        @if more > 0 {
                            " " (v.t("kernel.roster.incomplete_more").replace("{count}", &number(more)))
                        }
                    }
                }
            }
            @if find {
                p { a class="btn secondary" href="/admin/students?missing=1" {
                    (v.t("kernel.roster.incomplete_find"))
                } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gap(row: usize, sheet: &str, column: &str, class: &str) -> Problem {
        Problem::new(row, column, class)
            .on(sheet)
            .with_severity(false)
    }

    #[test]
    fn a_row_with_two_gaps_counts_once_and_each_column_lists_its_rows() {
        let found = Incomplete::of(&[
            gap(2, "", "อีเมล", "missing_email"),
            gap(2, "", "ชั้นปี", "missing_required"),
            gap(3, "", "อีเมล", "invalid_email"),
            gap(4, "", "ชั้นปี", "missing_required"),
        ]);
        assert_eq!(found.rows, 2);
        let got: Vec<_> = found
            .columns
            .iter()
            .map(|c| (c.column.as_str(), c.count, places(&c.rows)))
            .collect();
        assert_eq!(
            got,
            vec![("อีเมล", 1, "2".to_string()), ("ชั้นปี", 2, "2, 4".into())]
        );
    }

    #[test]
    fn the_count_stays_whole_past_the_rows_named_and_the_report_cut() {
        let rows: Vec<Problem> = (2..1502)
            .map(|n| gap(n, "", "อีเมล", "missing_email"))
            .collect();
        let found = Incomplete::of(&rows);
        assert_eq!((found.rows, found.columns[0].count), (1500, 1500));
        assert_eq!(found.columns[0].rows.len(), SHOWN_ROWS);
    }

    #[test]
    fn sheets_are_named_and_the_same_row_of_two_sheets_is_two() {
        let found = Incomplete::of(&[
            gap(2, "ปี 1", "อีเมล", "missing_email"),
            gap(2, "ปี 2", "อีเมล", "missing_email"),
            gap(3, "ปี 1", "อีเมล", "missing_email"),
        ]);
        assert_eq!(found.rows, 3);
        assert_eq!(places(&found.columns[0].rows), "ปี 1: 2, 3; ปี 2: 2");
    }
}
