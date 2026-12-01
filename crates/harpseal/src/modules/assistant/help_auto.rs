//! Help the Core writes from what the Deployment registered: the map of
//! the back-office pages the Staff member may open, and one article per
//! spreadsheet upload that declared its columns (#127), so "what goes in
//! the fees file?" has an answer without anyone writing it.

use super::help::HelpArticle;
use crate::{CurrentStaff, Deployment};

/// Id of the page map.
pub(crate) const PAGES_ID: &str = "core.pages";

/// The articles for `staff`: the page map, then the uploads they may use.
pub(crate) fn articles(d: &Deployment, staff: &CurrentStaff) -> Vec<HelpArticle> {
    let t = |k: &str| d.catalog().t(&staff.locale, k);
    let mut pages = String::from("หน้าในหลังบ้านที่คุณเปิดได้ (ชื่อเมนู → ที่อยู่):\n");
    for l in staff.nav() {
        pages.push_str(&format!("- {} → {}\n", l.label, l.href));
    }
    let mut out = vec![
        HelpArticle::new(PAGES_ID, "แผนผังหน้าในหลังบ้าน", pages)
            .summary("เมนูทั้งหมดที่คุณมีสิทธิ์เปิด และที่อยู่ของแต่ละหน้า")
            .path("/admin"),
    ];
    for u in d.uploads() {
        let (Some(columns), Some(permission)) = (u.columns, d.back_office_permission(u.path))
        else {
            continue;
        };
        if !staff.can(permission) {
            continue;
        }
        let page = staff
            .nav()
            .iter()
            .filter(|l| format!("/admin{}", u.path).starts_with(&l.href) && l.href != "/admin")
            .max_by_key(|l| l.href.len());
        let name = page.map_or_else(|| u.path.to_string(), |l| l.label.clone());
        let mut body = format!("ไฟล์ Excel หรือ CSV สำหรับหน้า {name} ต้องมีหัวคอลัมน์ดังนี้:\n");
        for c in columns {
            let need = if c.required {
                "ต้องมีทุกแถว"
            } else {
                "เว้นว่างได้"
            };
            let example = match c.example {
                "" => String::new(),
                e => format!(" ตัวอย่าง {e}"),
            };
            body.push_str(&format!(
                "- {}: {} ({need}){example}\n",
                c.header,
                t(c.label_key)
            ));
        }
        let template = crate::module::template_path(u.path);
        body.push_str(&format!("ดาวน์โหลดไฟล์ตัวอย่างได้ที่ {template}"));
        let id = format!("upload{}", u.path.replace(['/', '{', '}'], "."));
        let mut a = HelpArticle::new(id, format!("คอลัมน์ของไฟล์: {name}"), body)
            .summary(format!("หัวคอลัมน์ที่ไฟล์นำเข้าของหน้า {name} ต้องมี"));
        if let Some(l) = page {
            a = a.path(l.href.clone());
        }
        out.push(a);
    }
    out
}
