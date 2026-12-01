//! The Assistant's texts (Thai; editable on `/admin/texts`).

use crate::CatalogEntry as E;

/// Every text of the Module.
pub(crate) const TEXTS: &[E] = &[
    E::new("assistant.nav", "th", "ผู้ช่วย AI"),
    E::new("assistant.title", "th", "ผู้ช่วย AI"),
    E::new(
        "assistant.lead",
        "th",
        "ถามวิธีใช้หลังบ้านเป็นภาษาไทยได้เลย ผู้ช่วยตอบจากคู่มือในระบบ",
    ),
    E::new(
        "assistant.placeholder",
        "th",
        "พิมพ์คำถาม เช่น นำเข้ารายชื่อนักศึกษายังไง",
    ),
    E::new("assistant.ask", "th", "ถาม"),
    E::new("assistant.question_label", "th", "คำถาม"),
    E::new("assistant.new", "th", "เริ่มบทสนทนาใหม่"),
    E::new("assistant.thinking", "th", "กำลังหาคำตอบ…"),
    E::new("assistant.continue", "th", "ดำเนินการต่อ"),
    E::new(
        "assistant.warning",
        "th",
        "คำตอบจาก AI อาจผิดได้ ตรวจกับหน้าจริงก่อนใช้",
    ),
    E::new("assistant.history", "th", "บทสนทนาก่อนหน้า"),
    E::new("assistant.history_empty", "th", "ยังไม่มีบทสนทนา"),
    E::new("assistant.dock", "th", "ถามผู้ช่วย AI"),
    E::new("assistant.open_full", "th", "เปิดเต็มหน้า"),
    E::new("assistant.notice.title", "th", "ก่อนใช้ผู้ช่วย AI"),
    E::new(
        "assistant.notice.body",
        "th",
        "ผู้ช่วย AI ทำงานบน Cloudflare Workers AI ในบัญชีของหน่วยงาน คำถามของคุณ และข้อมูลที่ระบบดึงมาตอบ ถูกส่งให้โมเดลประมวลผล\n\
         คำตอบอาจผิดได้ โปรดตรวจกับหน้าจริงก่อนใช้\n\
         อย่าพิมพ์ข้อมูลที่ไม่จำเป็น เช่น เลขบัตรประชาชน หรือเบอร์โทรศัพท์\n\
         ประวัติบทสนทนาเห็นเฉพาะคุณ และถูกลบอัตโนมัติตามระยะที่ผู้ดูแลระบบตั้งไว้",
    ),
    E::new("assistant.notice.accept", "th", "เข้าใจแล้ว เริ่มใช้งาน"),
    E::new(
        "assistant.stop.off",
        "th",
        "ผู้ช่วย AI ปิดอยู่ ผู้ดูแลระบบเปิดได้ที่หน้าตั้งค่า",
    ),
    E::new(
        "assistant.stop.no_model",
        "th",
        "ผู้ช่วย AI ยังไม่ได้ตั้งค่าโมเดล ติดต่อผู้ดูแลระบบ",
    ),
    E::new(
        "assistant.stop.cap",
        "th",
        "ใช้ครบงบของผู้ช่วย AI เดือนนี้แล้ว ติดต่อผู้ดูแลระบบ",
    ),
    E::new(
        "assistant.stop.daily",
        "th",
        "คุณถามครบจำนวนต่อวันที่ตั้งไว้แล้ว ลองใหม่ภายหลัง",
    ),
    E::new(
        "assistant.gave_up",
        "th",
        "ขออภัย ยังหาคำตอบไม่ได้ ลองถามให้เจาะจงขึ้น หรือถามผู้ดูแลระบบ",
    ),
    E::new(
        "assistant.failed",
        "th",
        "ขออภัย ผู้ช่วย AI ไม่ตอบในตอนนี้ ลองใหม่อีกครั้ง",
    ),
    E::new("assistant.empty", "th", "ขออภัย ไม่มีคำตอบ ลองถามใหม่อีกครั้ง"),
    E::new("assistant.blank", "th", "พิมพ์คำถามก่อน"),
    E::new(
        "assistant.too_long",
        "th",
        "คำถามยาวเกินไป ไม่เกิน 1,000 ตัวอักษร",
    ),
    E::new("assistant.usage.title", "th", "การใช้งานเดือนนี้"),
    E::new("assistant.usage.calls", "th", "เรียกโมเดล"),
    E::new("assistant.usage.tokens", "th", "token (เข้า / ออก)"),
    E::new("assistant.usage.cost", "th", "ค่าใช้จ่ายโดยประมาณ (USD)"),
    E::new("assistant.usage.cap", "th", "งบต่อเดือน (USD)"),
    E::new("assistant.set.enabled", "th", "เปิดผู้ช่วย AI"),
    E::new(
        "assistant.set.enabled_help",
        "th",
        "ปิดอยู่เป็นค่าตั้งต้น เมื่อเปิด เจ้าหน้าที่ที่มีสิทธิ์ใช้ผู้ช่วย AI จะเห็นปุ่มถามผู้ช่วยทุกหน้า",
    ),
    E::new("assistant.set.data", "th", "ให้ผู้ช่วย AI อ่านและสรุปข้อมูลในระบบ"),
    E::new(
        "assistant.set.data_help",
        "th",
        "ปิดอยู่เป็นค่าตั้งต้น เมื่อเปิด ผู้ช่วยอ่านข้อมูลได้เฉพาะส่วนที่เจ้าหน้าที่คนที่ถามมีสิทธิ์ดู ข้อมูลที่อ่านถูกส่งให้โมเดลประมวลผล",
    ),
    E::new(
        "assistant.set.actions",
        "th",
        "ให้ผู้ช่วย AI เสนอการแก้ไขข้อมูลให้ยืนยัน",
    ),
    E::new(
        "assistant.set.actions_help",
        "th",
        "ปิดอยู่เป็นค่าตั้งต้น เมื่อเปิด ผู้ช่วยเสนอได้เฉพาะสิ่งที่เจ้าหน้าที่คนที่ถามมีสิทธิ์ทำ ทุกรายการต้องกดยืนยันบนการ์ดก่อน และบันทึกการใช้งานระบุว่าทำผ่านผู้ช่วย AI",
    ),
    E::new(
        "assistant.set.pseudonyms",
        "th",
        "ใช้ชื่อแทนนักศึกษาเมื่อส่งให้โมเดล",
    ),
    E::new(
        "assistant.set.pseudonyms_help",
        "th",
        "เปิดอยู่เป็นค่าตั้งต้น โมเดลเห็นนักศึกษาเป็น S1, S2 แทนชื่อและรหัส คำตอบที่เจ้าหน้าที่เห็นจะแสดงชื่อจริงกลับให้",
    ),
    E::new("assistant.data.failed", "th", "อ่านข้อมูลไม่สำเร็จ"),
    E::new("assistant.audit.read", "th", "ผู้ช่วย AI อ่านข้อมูลให้เจ้าหน้าที่"),
    E::new("assistant.data.denied", "th", "ไม่มีสิทธิ์อ่านข้อมูลนี้"),
    E::new("assistant.set.cap", "th", "งบผู้ช่วย AI ต่อเดือน (ดอลลาร์สหรัฐ)"),
    E::new(
        "assistant.set.cap_help",
        "th",
        "เมื่อค่าใช้จ่ายของเดือนนี้ (ตามเวลา UTC) ถึงงบ ผู้ช่วยหยุดตอบจนถึงเดือนถัดไป 0 = หยุดทันที",
    ),
    E::new("assistant.set.daily", "th", "คำถามต่อเจ้าหน้าที่ต่อ 24 ชั่วโมง"),
    E::new(
        "assistant.set.daily_help",
        "th",
        "จำนวนคำถามสูงสุดที่เจ้าหน้าที่หนึ่งคนถามได้ใน 24 ชั่วโมงที่ผ่านมา",
    ),
    E::new("assistant.set.retention", "th", "เก็บประวัติบทสนทนา (วัน)"),
    E::new(
        "assistant.set.retention_help",
        "th",
        "บทสนทนาที่ไม่มีการใช้งานนานกว่านี้ถูกลบอัตโนมัติทุกวัน",
    ),
];
