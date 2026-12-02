//! Texts of #154: the may-be-empty columns a file leaves out, the header
//! an unknown one is close to, and the value a problem echoes; and the
//! columns the template does not know, which an import skips.

use crate::manifest::CatalogEntry as E;

macro_rules! th_en {
    ($( ($k:expr, $th:expr, $en:expr) ),* $(,)?) => {
        &[ $( E::new($k, "th", $th), E::new($k, "en", $en), )* ]
    };
}

pub(crate) const DEFAULTS: &[E] = th_en![
    (
        "kernel.roster.absent_title",
        "คอลัมน์ที่ไม่มีในไฟล์",
        "Columns not in the file"
    ),
    (
        "kernel.roster.absent_help",
        "ไฟล์นี้ไม่มีคอลัมน์ด้านล่าง ซึ่งเว้นว่างได้ นักศึกษาที่มีอยู่แล้วจะคงค่าเดิมของคอลัมน์เหล่านี้ไว้ ไม่มีค่าใดถูกลบ ส่วนนักศึกษาใหม่จะยังไม่มีค่าในคอลัมน์เหล่านี้",
        "The file leaves out the columns below, which may be empty. Students already on the roster keep what is stored in them; nothing is cleared. New Students start with them empty"
    ),
    (
        "kernel.roster.absent_full",
        "นำเข้าแบบทั้งทะเบียนก็ไม่ล้างค่าในคอลัมน์เหล่านี้ ช่องที่เว้นว่างก็ไม่ล้างค่าเช่นกัน ถ้าต้องการลบอีเมลหรือข้อมูลของนักศึกษา ให้แก้ที่หน้าของนักศึกษาคนนั้น",
        "A full import does not clear these columns either, and neither does a blank cell. To remove a Student's email or another value, edit it on that Student's page"
    ),
    (
        "kernel.roster.absent_tags",
        "ป้ายจากไฟล์รายชื่อของนักศึกษาที่มีอยู่แล้วยังอยู่ครบ กลุ่มผู้รับที่เลือกตามป้ายเหล่านี้จึงยังเลือกนักศึกษากลุ่มเดิม",
        "Students already on the roster keep their roster Tags, so Audiences that select those Tags still select them"
    ),
    (
        "kernel.roster.absent_no_email",
        "{n} คนไม่มีอีเมล คนที่ยังไม่ได้ผูกบัญชีจะผูกบัญชีแชทเองไม่ได้ จนกว่าเจ้าหน้าที่จะเพิ่มอีเมลหรือผูกบัญชีให้",
        "{n} Students have no email: those not yet linked cannot link their chat account until Staff add one or link them by hand"
    ),
    (
        "kernel.roster.header_absent",
        "ไม่มีในไฟล์ ไม่เป็นไร",
        "Left out, which is fine"
    ),
    ("kernel.roster.header_near", "ใกล้เคียงกับ", "Close to"),
    (
        "kernel.roster.header_meant",
        "ในไฟล์มี {found} ซึ่งใกล้เคียง",
        "the file has {found}, which is close"
    ),
    (
        "kernel.roster.ignored_line",
        "ไม่ได้นำเข้าคอลัมน์ที่ระบบไม่รู้จัก: {columns}",
        "Columns the system does not know were not imported: {columns}"
    ),
    (
        "kernel.roster.ignored_help",
        "ระบบข้ามคอลัมน์เหล่านี้ทั้งคอลัมน์ ไม่อ่านและไม่เก็บค่าในนั้น ส่วนที่เหลือของไฟล์นำเข้าตามปกติ ถ้าคอลัมน์ใดควรนำเข้า ให้แก้หัวคอลัมน์ให้ตรงกับแม่แบบแล้วอัปโหลดใหม่",
        "These columns are skipped whole: their values are neither read nor stored. The rest of the file imports as usual. If one of them should be imported, rename its header as in the template and upload again"
    ),
    (
        "kernel.roster.header_ignored",
        "ไม่รู้จัก ข้ามคอลัมน์นี้",
        "Unknown, so skipped"
    ),
    ("kernel.roster.report_value", "ค่าในไฟล์:", "In the file:"),
    (
        "kernel.roster.report_value_column",
        "ค่าในไฟล์",
        "Value in the file"
    ),
];
