//! How the conversation looks. The model's text is never trusted as
//! HTML: [`markdown`] escapes everything and understands only paragraphs,
//! `- ` / `1. ` lists, `**bold**`, `` `code` `` and links to `/admin`
//! pages (any other link stays text, and there are no images, so an
//! answer cannot load or leak anything).

use maud::{Markup, html};

use super::store::Stored;

/// The id of the message list, the target of new messages.
pub(crate) const LOG_ID: &str = "assistant-log";
/// The id of the hidden conversation field (updated out of band).
pub(crate) const CONV_ID: &str = "assistant-c";

/// The Staff member's question.
pub(crate) fn question(text: &str) -> Markup {
    html! { div class="as-msg as-q" { p { (text) } } }
}

/// (alias, student id, name) of a conversation's pseudonyms.
pub(crate) type Aliases = [(String, String, String)];

/// The model's answer, pseudonyms put back.
pub(crate) fn answer(text: &str, aliases: &Aliases) -> Markup {
    html! { div class="as-msg as-a" { (markdown(&unalias(text, aliases))) } }
}

/// The proposals of a conversation and the time, for their cards.
pub(crate) struct Cards<'a> {
    pub(crate) proposals: &'a [super::proposals::Stored],
    pub(crate) now: i64,
    /// The conversation's pseudonyms: notes and cards echo what the model
    /// typed (a search query, a tag), so they are put back there too.
    pub(crate) aliases: &'a Aliases,
    /// The Staff member's CSRF token, for the cards' forms.
    pub(crate) csrf: &'a str,
}

/// What Staff see of tool steps: each note and its table, link or card.
pub(crate) fn notes(steps: &[(String, Option<String>)], cards: &Cards<'_>) -> Markup {
    html! { @for (note, display) in steps { (step_view(note, display.as_deref(), cards)) } }
}

fn step_view(note: &str, display: Option<&str>, cards: &Cards<'_>) -> Markup {
    let proposal = display
        .and_then(|d| serde_json::from_str::<serde_json::Value>(d).ok())
        .and_then(|v| v["proposal"].as_str().map(str::to_string))
        .and_then(|id| cards.proposals.iter().find(|p| p.id == id));
    html! {
        @if !note.is_empty() { p class="as-note" { (unalias(note, cards.aliases)) } }
        @if let Some(p) = proposal { (super::proposals::card(p, cards.now, cards.aliases, cards.csrf)) }
        @else if let Some(d) = display { (table(d)) }
    }
}

/// A data tool's table and link, from their JSON.
fn table(display: &str) -> Markup {
    let v: serde_json::Value = serde_json::from_str(display).unwrap_or_default();
    let t: Option<super::data::ToolTable> = serde_json::from_value(v["table"].clone()).ok();
    let link = v["link"].as_array().and_then(|a| {
        let label = a.first()?.as_str()?;
        let href = a.get(1)?.as_str()?;
        internal(href).then_some((label.to_string(), href.to_string()))
    });
    html! {
        @if let Some(t) = t {
            div class="as-table" {
                table class="rows" {
                    thead { tr { @for c in &t.columns { th scope="col" { (c) } } } }
                    tbody {
                        @for r in &t.rows {
                            tr { @for (i, cell) in r.iter().enumerate() {
                                td data-label=(t.columns.get(i).map_or("", String::as_str)) { (cell) }
                            } }
                        }
                    }
                }
                @if t.total > t.rows.len() {
                    p class="muted as-more" { (t.rows.len()) " / " (t.total) }
                }
            }
        }
        @if let Some((label, href)) = link { p class="as-link" { a href=(href) { (label) } } }
    }
}

/// `text` with every known pseudonym (`S12`, a whole word) replaced by
/// `name (student id)`.
pub(crate) fn unalias(text: &str, aliases: &Aliases) -> String {
    if aliases.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();
    let mut prev: Option<char> = None;
    while let Some((i, c)) = chars.next() {
        let starts = c == 'S' && !prev.is_some_and(|p| p.is_ascii_alphanumeric());
        if starts {
            let digits: String = text[i + 1..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            let after = text[i + 1 + digits.len()..].chars().next();
            let whole = !digits.is_empty() && !after.is_some_and(|a| a.is_ascii_alphanumeric());
            let alias = format!("S{digits}");
            if let Some((_, code, name)) = aliases.iter().find(|(a, _, _)| whole && *a == alias) {
                out.push_str(&format!("{name} ({code})"));
                for _ in 0..digits.len() {
                    chars.next();
                }
                prev = Some('0');
                continue;
            }
        }
        out.push(c);
        prev = Some(c);
    }
    out
}

/// The hidden `_csrf` input every `<form method="post">` of the Assistant
/// carries: without HTMX (or before it loads) a form posts as it is, with
/// no `X-CSRF-Token` header, and the guard answers "form expired".
pub(crate) fn csrf_field(token: &str) -> Markup {
    html! { input type="hidden" name=(crate::auth::CSRF_FIELD) value=(token); }
}

/// The placeholder that asks for the next step as soon as it loads; the
/// form inside is the way on without JS.
pub(crate) fn pending(conv: &str, page: Option<&str>, label: &str, go: &str, csrf: &str) -> Markup {
    let vals = serde_json::json!({ "c": conv, "page": page.unwrap_or("") }).to_string();
    html! {
        div class="as-pending" hx-post="/admin/assistant/step" hx-vals=(vals)
            hx-trigger="load" hx-swap="outerHTML" role="status" {
            span class="as-dots" aria-hidden="true" {}
            (label)
            noscript {
                form method="post" action="/admin/assistant/step" {
                    (csrf_field(csrf))
                    input type="hidden" name="c" value=(conv);
                    button type="submit" class="link" { (go) }
                }
            }
        }
    }
}

/// The hidden conversation field, swapped in out of band after the first
/// question creates the conversation.
pub(crate) fn conv_field(conv: &str, oob: bool) -> Markup {
    html! {
        input type="hidden" id=(CONV_ID) name="c" value=(conv)
            hx-swap-oob=[oob.then_some("true")];
    }
}

/// A stored conversation, as it reads.
pub(crate) fn log(msgs: &[Stored], aliases: &Aliases, cards: &Cards<'_>) -> Markup {
    html! {
        @for m in msgs {
            @match m.role.as_str() {
                "user" => (question(&m.content)),
                "tool" => (step_view(m.note.as_deref().unwrap_or(""), m.display.as_deref(), cards)),
                _ => @if m.tool_calls.is_none() && !m.content.trim().is_empty() {
                    (answer(&m.content, aliases))
                },
            }
        }
    }
}

/// `text` as safe markup (see the module docs).
pub(crate) fn markdown(text: &str) -> Markup {
    let mut blocks: Vec<Markup> = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let mut items: Vec<&str> = Vec::new();
    let mut ordered = false;
    let flush_para = |para: &mut Vec<&str>, blocks: &mut Vec<Markup>| {
        if !para.is_empty() {
            let joined = para.join(" ");
            blocks.push(html! { p { (inline(&joined)) } });
            para.clear();
        }
    };
    let flush_list = |items: &mut Vec<&str>, ordered: bool, blocks: &mut Vec<Markup>| {
        if !items.is_empty() {
            let lis = html! { @for i in items.iter() { li { (inline(i)) } } };
            blocks.push(match ordered {
                true => html! { ol { (lis) } },
                false => html! { ul { (lis) } },
            });
            items.clear();
        }
    };
    for line in text.lines() {
        let l = line.trim();
        if let Some(item) = bullet(l) {
            flush_para(&mut para, &mut blocks);
            if ordered {
                flush_list(&mut items, true, &mut blocks);
            }
            ordered = false;
            items.push(item);
        } else if let Some(item) = numbered(l) {
            flush_para(&mut para, &mut blocks);
            if !ordered {
                flush_list(&mut items, false, &mut blocks);
            }
            ordered = true;
            items.push(item);
        } else if l.is_empty() {
            flush_para(&mut para, &mut blocks);
            flush_list(&mut items, ordered, &mut blocks);
        } else {
            flush_list(&mut items, ordered, &mut blocks);
            para.push(l.trim_start_matches('#').trim());
        }
    }
    flush_para(&mut para, &mut blocks);
    flush_list(&mut items, ordered, &mut blocks);
    html! { @for b in blocks { (b) } }
}

fn bullet(l: &str) -> Option<&str> {
    l.strip_prefix("- ")
        .or_else(|| l.strip_prefix("* "))
        .or_else(|| l.strip_prefix("• "))
}

fn numbered(l: &str) -> Option<&str> {
    let digits = l.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0 && digits < 3)
        .then(|| l[digits..].strip_prefix(". "))
        .flatten()
}

/// Inline marks of one line.
fn inline(s: &str) -> Markup {
    let mut parts: Vec<Markup> = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let next = ["**", "`", "["]
            .iter()
            .filter_map(|m| rest.find(m).map(|i| (i, *m)))
            .min_by_key(|(i, _)| *i);
        let Some((at, mark)) = next else {
            parts.push(html! { (rest) });
            break;
        };
        parts.push(html! { (&rest[..at]) });
        let after = &rest[at + mark.len()..];
        match mark {
            "**" => match after.find("**") {
                Some(end) => {
                    parts.push(html! { strong { (&after[..end]) } });
                    rest = &after[end + 2..];
                }
                None => {
                    parts.push(html! { "**" });
                    rest = after;
                }
            },
            "`" => match after.find('`') {
                Some(end) => {
                    parts.push(html! { code { (&after[..end]) } });
                    rest = &after[end + 1..];
                }
                None => {
                    parts.push(html! { "`" });
                    rest = after;
                }
            },
            _ => match link(after) {
                Some((label, href, used)) => {
                    parts.push(match internal(href) {
                        true => html! { a href=(href) { (label) } },
                        false => html! { (label) },
                    });
                    rest = &after[used..];
                }
                None => {
                    parts.push(html! { "[" });
                    rest = after;
                }
            },
        }
    }
    html! { @for p in parts { (p) } }
}

/// `label](href)` at the start of `s`: (label, href, bytes used).
fn link(s: &str) -> Option<(&str, &str, usize)> {
    let close = s.find("](")?;
    let end = s[close + 2..].find(')')?;
    let label = &s[..close];
    let href = &s[close + 2..close + 2 + end];
    (!label.contains('[')).then_some((label, href, close + 2 + end + 1))
}

/// Only back-office paths: no scheme, no `//`, no quotes or spaces.
fn internal(href: &str) -> bool {
    (href == "/admin" || href.starts_with("/admin/") || href.starts_with("/admin?"))
        && !href.contains("//")
        && !href.contains(['"', '\'', '<', '>', ' ', '\\'])
}

#[cfg(test)]
mod tests {
    use super::{markdown, unalias};

    #[test]
    fn pseudonyms_are_put_back() {
        let a = [
            (
                "S1".to_string(),
                "6501".to_string(),
                "สมชาย ใจดี".to_string(),
            ),
            ("S12".to_string(), "6512".to_string(), "สมหญิง".to_string()),
        ];
        assert_eq!(
            unalias("S1 และ S12 ค้าง", &a),
            "สมชาย ใจดี (6501) และ สมหญิง (6512) ค้าง"
        );
        assert_eq!(
            unalias("S2, XS1, S1a, S1.", &a),
            "S2, XS1, S1a, สมชาย ใจดี (6501)."
        );
        assert_eq!(unalias("ไม่มี", &[]), "ไม่มี");
    }

    fn md(s: &str) -> String {
        markdown(s).into_string()
    }

    #[test]
    fn escapes_and_marks() {
        assert_eq!(md("<b>x</b>"), "<p>&lt;b&gt;x&lt;/b&gt;</p>");
        assert_eq!(
            md("ใช้ **ปุ่ม** และ `code`"),
            "<p>ใช้ <strong>ปุ่ม</strong> และ <code>code</code></p>"
        );
        assert_eq!(md("- หนึ่ง\n- สอง"), "<ul><li>หนึ่ง</li><li>สอง</li></ul>");
        assert_eq!(md("1. ก\n2. ข"), "<ol><li>ก</li><li>ข</li></ol>");
        assert_eq!(md("ย่อหน้า\n\nสอง"), "<p>ย่อหน้า</p><p>สอง</p>");
    }

    #[test]
    fn only_back_office_links() {
        assert_eq!(
            md("[นำเข้า](/admin/roster)"),
            "<p><a href=\"/admin/roster\">นำเข้า</a></p>"
        );
        assert_eq!(md("[x](https://evil.example/a?d=1)"), "<p>x</p>");
        assert_eq!(md("[x](//evil.example)"), "<p>x</p>");
        assert_eq!(md("[x](/admin/a\" onclick=\"y)"), "<p>x</p>");
        assert_eq!(
            md("![img](/admin/x.png)"),
            "<p>!<a href=\"/admin/x.png\">img</a></p>"
        );
        assert_eq!(md("[ไม่ปิด"), "<p>[ไม่ปิด</p>");
    }
}
