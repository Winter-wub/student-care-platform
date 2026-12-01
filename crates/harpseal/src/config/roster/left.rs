//! `[roster] left_when`: the roster attribute values that make a Student
//! left (พ้นสภาพ), so a Deployment whose files carry the status as an
//! attribute loses nobody's access by hand.
//!
//! ```toml
//! [roster]
//! left_when = { status = ["dismissed"] }
//!
//! [roster.attributes.status]
//! type = "enum"
//! values = ["current", "suspended", "graduated", "dismissed"]
//! ```
//!
//! A Student whose `status` attribute is `dismissed` is left, however it
//! got there (a roster import, Staff editing the Student): every Link is
//! revoked and each account told, as when Staff press "เปลี่ยนเป็นพ้นสภาพ",
//! and the Student cannot link again. The other values change nothing, a
//! `graduated` Student included. A Student whose value later changes back
//! is active again with no Link: they register again themselves. Written
//! like `required_when`: one `enum` attribute and some of its values.
//! A status Staff set by hand (`manual_overrides` holds `status`) is never
//! changed by it.

use std::collections::BTreeSet;

use serde_json::{Map, Value as Json};

use super::{AttributeType, RosterConfig, condition};
use crate::message::Locale;

impl RosterConfig {
    /// Whether a Student with `attrs` is left by [`RosterConfig::left_when`]:
    /// the attribute holds one of the listed values (an empty one matches
    /// none). `false` when `left_when` is not set.
    pub fn left_for(&self, attrs: &Map<String, Json>) -> bool {
        !self.left_when.is_empty() && condition::matches(&self.left_when, attrs)
    }

    /// The `left_when` condition as Staff read it, e.g. `สถานะ: พ้นสภาพ`;
    /// `None` when it is not set.
    pub fn left_when_text(&self, locale: &Locale, fallback: &Locale) -> Option<String> {
        let (key, values) = self.left_when.iter().next()?;
        let spec = self.attributes.get(key)?;
        let shown: Vec<&str> = values
            .iter()
            .map(|v| spec.value_label(v, locale, fallback))
            .collect();
        Some(format!(
            "{}: {}",
            spec.label_in(key, locale, fallback),
            shown.join(", ")
        ))
    }

    /// Refuses a `left_when` that is not one entry, names an attribute that
    /// is not an `enum`, lists no value or a value the attribute does not
    /// have, or lists one twice. The `Err` is the problem.
    pub(super) fn check_left_when(&self) -> Result<(), String> {
        if self.left_when.is_empty() {
            return Ok(());
        }
        let [(key, values)] = self.left_when.iter().collect::<Vec<_>>()[..] else {
            return Err("left_when names one attribute".into());
        };
        let Some(spec) = self.attributes.get(key) else {
            return Err(format!("left_when: no attribute `{key}`"));
        };
        if spec.kind != AttributeType::Enum {
            return Err(format!("left_when: `{key}` must be an enum"));
        }
        if values.is_empty() {
            return Err(format!("left_when: list at least one value of `{key}`"));
        }
        let mut seen = BTreeSet::new();
        for v in values {
            if !spec.values.contains(v) {
                return Err(format!("left_when: `{key}` has no value `{v}`"));
            }
            if !seen.insert(v) {
                return Err(format!("left_when: value `{v}` is listed twice"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "left_tests.rs"]
mod tests;
