//! Help articles: what the Assistant answers "how do I …" from. Any
//! Module registers its own with [`ModuleRegistrar::help_article`] (a
//! Deployment's learning-center lessons, a Module's how-to); the Core adds
//! its own ([`super::help_core`]) and one per upload page, listing the
//! columns of its file ([`super::help_auto`]).
//!
//! An article may require a Permission: a Staff member without it never
//! sees it, in the table of contents, the search or a read.

use crate::ModuleRegistrar;

/// Longest article id, in bytes.
pub const MAX_ID: usize = 64;
/// Longest body the model reads at once, in characters.
pub(crate) const MAX_READ_CHARS: usize = 6_000;

/// One help article.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct HelpArticle {
    /// Unique across the Deployment: `a-z`, `0-9`, `.`, `_`, `-`.
    pub id: String,
    /// Thai title.
    pub title: String,
    /// One line: what it covers (in the table of contents).
    pub summary: String,
    /// The how-to itself (plain text; lines starting `- ` are steps).
    pub body: String,
    /// The back-office page it is about (`/admin/...`), linked in answers.
    pub path: Option<String>,
    /// Only Staff holding this Permission see it.
    pub permission: Option<&'static str>,
}

impl HelpArticle {
    /// An article `id` titled `title` with `body`, for every Staff member.
    pub fn new(id: impl Into<String>, title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            summary: String::new(),
            body: body.into(),
            path: None,
            permission: None,
        }
    }

    /// Its one-line summary.
    pub fn summary(mut self, s: impl Into<String>) -> Self {
        self.summary = s.into();
        self
    }

    /// The page it is about (must start with `/admin`).
    pub fn path(mut self, p: impl Into<String>) -> Self {
        self.path = Some(p.into());
        self
    }

    /// Only for Staff holding `permission`.
    pub fn permission(mut self, permission: &'static str) -> Self {
        self.permission = Some(permission);
        self
    }

    /// Why `build()` refuses it, if it does.
    pub(crate) fn problem(&self) -> Option<&'static str> {
        let id_ok = !self.id.is_empty()
            && self.id.len() <= MAX_ID
            && self
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b));
        if !id_ok {
            return Some("id must be 1-64 of a-z, 0-9, '.', '_', '-'");
        }
        if self.title.trim().is_empty() || self.body.trim().is_empty() {
            return Some("title and body must not be empty");
        }
        if let Some(p) = &self.path
            && !(p == "/admin" || p.starts_with("/admin/"))
        {
            return Some("path must be under /admin");
        }
        None
    }
}

/// What one Module gives the Assistant.
#[derive(Debug, Clone, Default)]
pub(crate) struct Contrib {
    pub(crate) help: Vec<HelpArticle>,
    pub(crate) tools: Vec<super::data::AssistantTool>,
    pub(crate) actions: Vec<super::action::AssistantAction>,
}

impl ModuleRegistrar {
    /// A help article the Assistant answers from. `build()` refuses
    /// ([`crate::BuildError::InvalidHelpArticle`]) an id used twice or
    /// not of `a-z`, `0-9`, `.`, `_`, `-` (at most 64 bytes), an empty
    /// title or body, a path outside `/admin` and an undeclared
    /// Permission. Registered whether or not the Deployment has the
    /// Assistant Module: without it nothing reads them.
    pub fn help_article(&mut self, a: HelpArticle) -> &mut Self {
        self.assistant.help.push(a);
        self
    }

    /// A data tool the Assistant may call for Staff holding its
    /// Permission (phase P2; see [`super::AssistantTool`]). `build()`
    /// refuses ([`crate::BuildError::InvalidHelpArticle`]) a name used
    /// twice, not of `a-z`, `0-9`, `_` or one of the Core's, parameters
    /// that are not a JSON Schema object and an undeclared Permission.
    pub fn assistant_tool(&mut self, t: super::data::AssistantTool) -> &mut Self {
        self.assistant.tools.push(t);
        self
    }

    /// An action the Assistant may propose to Staff holding its
    /// Permission (phase P3; see [`super::AssistantAction`]): only the
    /// Staff member's confirmation on the card makes the change. `build()`
    /// checks it as [`ModuleRegistrar::assistant_tool`] (a name unique
    /// among tools and actions).
    pub fn assistant_action(&mut self, a: super::action::AssistantAction) -> &mut Self {
        self.assistant.actions.push(a);
        self
    }
}

/// Character trigrams of `s` (lowercased, whitespace and punctuation
/// dropped): Thai has no spaces between words, so search matches pieces
/// of text, not words.
fn trigrams(s: &str) -> Vec<[char; 3]> {
    let chars: Vec<char> = s
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || is_thai_mark(*c))
        .collect();
    chars.windows(3).map(|w| [w[0], w[1], w[2]]).collect()
}

/// Thai vowel and tone marks are not `alphanumeric` but are part of words.
fn is_thai_mark(c: char) -> bool {
    ('\u{0E31}'..='\u{0E4E}').contains(&c)
}

/// How well `a` matches `query`: shared trigrams, the title counting
/// three times; 0 for no match.
pub(crate) fn score(a: &HelpArticle, query: &str) -> usize {
    let q = trigrams(query);
    if q.is_empty() {
        return 0;
    }
    let title = trigrams(&format!("{} {}", a.title, a.summary));
    let body = trigrams(&a.body);
    let hits = |set: &[[char; 3]]| q.iter().filter(|t| set.contains(t)).count();
    hits(&title) * 3 + hits(&body)
}

/// The best `limit` of `articles` for `query`, best first.
pub(crate) fn search<'a>(
    articles: &[&'a HelpArticle],
    query: &str,
    limit: usize,
) -> Vec<&'a HelpArticle> {
    let mut scored: Vec<(usize, &HelpArticle)> = articles
        .iter()
        .map(|a| (score(a, query), *a))
        .filter(|(s, _)| *s > 0)
        .collect();
    scored.sort_by(|x, y| y.0.cmp(&x.0).then_with(|| x.1.id.cmp(&y.1.id)));
    scored.into_iter().take(limit).map(|(_, a)| a).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks() {
        let ok = HelpArticle::new("roster.import", "นำเข้า", "ขั้นตอน").path("/admin/roster");
        assert_eq!(ok.problem(), None);
        assert!(HelpArticle::new("Bad Id", "t", "b").problem().is_some());
        assert!(HelpArticle::new("a", " ", "b").problem().is_some());
        assert!(
            HelpArticle::new("a", "t", "b")
                .path("/app/x")
                .problem()
                .is_some()
        );
    }

    #[test]
    fn thai_search_matches_pieces_of_words() {
        let a = HelpArticle::new("a", "นำเข้ารายชื่อนักศึกษา", "อัปโหลดไฟล์ Excel");
        let b = HelpArticle::new("b", "ส่งประกาศ", "เลือกกลุ่มผู้รับแล้วกดตรวจก่อนส่ง");
        let all = [&a, &b];
        assert_eq!(search(&all, "จะนำเข้ารายชื่อยังไง", 5)[0].id, "a");
        assert_eq!(search(&all, "ประกาศ", 5)[0].id, "b");
        assert!(search(&all, "zzz", 5).is_empty());
        assert!(search(&all, "", 5).is_empty());
    }
}
