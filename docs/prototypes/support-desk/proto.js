// PROTOTYPE (#210), throwaway. No backend: state is the URL hash plus
// memory, every name and date is invented (Seal Bay University), and a
// reload forgets whatever was typed.
//
//   #s=<screen>&e=<a|b|c>&t=<in|out>&bar=0
//
// s: screen (see SCREENS), e: entry point variant, t: filed inside or
// outside working hours, bar=0: hide the dark prototype bar (screenshots).

const SCREENS = {
  home: 'หน้าเดิม + ปุ่มเข้า',
  list: 'รายการเรื่องของฉัน',
  'list-all': 'รายการ (ผู้ดูแลระบบเห็นทุกเรื่อง)',
  'list-empty': 'รายการ (ยังไม่เคยแจ้ง)',
  new: 'ฟอร์มเปล่า',
  'new-filled': 'ฟอร์มที่กรอกแล้ว',
  'new-errors': 'ฟอร์มที่ส่งไม่ได้',
  sent: 'ส่งแล้ว',
  waiting: 'เรื่อง: รอทีมดูแลตอบ',
  answered: 'เรื่อง: รอคุณตอบ',
  resolved: 'เรื่อง: แก้ไขแล้ว + ให้คะแนน',
  rated: 'เรื่อง: ให้คะแนนแล้ว',
  email: 'อีเมลที่ได้รับ',
};
const ENTRIES = { a: 'A ในเมนู', b: 'B บนแถบบน', c: 'C ปุ่มลอย' };

const read = () => {
  const q = new URLSearchParams(location.hash.slice(1));
  return {
    s: SCREENS[q.get('s')] ? q.get('s') : 'home',
    e: ENTRIES[q.get('e')] ? q.get('e') : 'a',
    t: q.get('t') === 'out' ? 'out' : 'in',
    bar: q.get('bar') !== '0',
  };
};
const href = (patch) => {
  const n = { ...read(), ...patch };
  return `#s=${n.s}&e=${n.e}&t=${n.t}` + (n.bar ? '' : '&bar=0');
};
const go = (patch) => { location.hash = href(patch); };

const esc = (v) => String(v).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const linkify = (v) =>
  esc(v).replace(/https?:\/\/[^\s<]+/g, (u) => `<a href="${u}" target="_blank" rel="noopener noreferrer">${u}</a>`);

const icon = (d) =>
  `<svg class="icon" viewBox="0 0 24 24" width="20" height="20" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
const BUOY = icon('<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="3.75"/><path d="m5.7 5.7 3.6 3.6M14.7 14.7l3.6 3.6M18.3 5.7l-3.6 3.6M9.3 14.7l-3.6 3.6"/>');

// Fake "screenshots" people attached, drawn as SVG.
const svg = (s) => 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(s);
const SHOT_ERROR = svg(`<svg xmlns="http://www.w3.org/2000/svg" width="360" height="170" font-family="sans-serif">
<rect width="360" height="170" fill="#f4f6f8"/><rect width="360" height="28" fill="#1f4e79"/>
<text x="12" y="19" font-size="12" fill="#fff">มหาวิทยาลัยอ่าวแมวน้ำ</text>
<text x="16" y="58" font-size="16" font-weight="700" fill="#17212b">นำเข้ารายชื่อ</text>
<rect x="16" y="74" width="328" height="42" rx="8" fill="#fdecec"/>
<text x="28" y="100" font-size="13" fill="#8a1c1c">ไม่พบคอลัมน์ student_id ในไฟล์</text>
<rect x="16" y="128" width="120" height="30" rx="8" fill="#1f4e79"/>
<text x="42" y="148" font-size="12" fill="#fff">เลือกไฟล์ใหม่</text></svg>`);
const SHOT_FIX = svg(`<svg xmlns="http://www.w3.org/2000/svg" width="360" height="120" font-family="sans-serif">
<rect width="360" height="120" fill="#fff"/><rect x="12" y="16" width="336" height="32" fill="#e8eef3"/>
<text x="24" y="37" font-size="12" font-weight="700" fill="#17212b">student_id</text>
<text x="140" y="37" font-size="12" font-weight="700" fill="#17212b">first_name</text>
<text x="252" y="37" font-size="12" font-weight="700" fill="#17212b">last_name</text>
<rect x="12" y="16" width="112" height="32" fill="none" stroke="#c62828" stroke-width="3"/>
<text x="24" y="76" font-size="12" fill="#5b6b7a">0000001</text>
<text x="140" y="76" font-size="12" fill="#5b6b7a">ตัวอย่าง</text>
<text x="252" y="76" font-size="12" fill="#5b6b7a">สมมติ</text>
<text x="12" y="106" font-size="11" fill="#c62828">ช่องนี้ต้องชื่อ student_id</text></svg>`);

// Dates. In hours: Wed 16 Dec 2026 11:00. Out of hours: Sat 19 Dec 2026 14:20.
const WHEN = {
  in: { now: '16 ธ.ค. 2569 11:00', due: 'วันพฤหัสบดีที่ 17 ธ.ค. เวลา 11:00 น.' },
  out: { now: '19 ธ.ค. 2569 14:20', due: 'วันจันทร์ที่ 21 ธ.ค. เวลา 17:00 น.' },
};
const HOURS = 'เวลาให้บริการ: จันทร์–ศุกร์ 10:00–17:00 น. (เว้นวันหยุด)';
const TITLE = 'นำเข้ารายชื่อนักศึกษาไม่ได้';
const BODY = 'อัปโหลดไฟล์รายชื่อเทอม 2 แล้วขึ้นว่าไม่พบคอลัมน์ student_id ทั้งที่ในไฟล์มีคอลัมน์รหัสนักศึกษาอยู่\nลองทำตามคู่มือหน้านี้แล้ว https://help.sealbay.example/roster';
const WARNING = 'ถ้ามีข้อมูลนักศึกษา กรุณาปิดหรือลบส่วนที่ไม่เกี่ยวกับปัญหาก่อนส่ง และอย่าแนบไฟล์ทะเบียนนักศึกษาทั้งไฟล์ ทีมดูแลระบบจะเห็นทุกอย่างที่ส่ง';

const chip = {
  team: '<span class="chip">รอทีมดูแลตอบ</span>',
  you: '<span class="chip warn">รอคุณตอบ</span>',
  done: '<span class="chip ok">แก้ไขแล้ว</span>',
};

// Files picked in a form or reply box, in memory only.
let picked = [];
const SAMPLE = () => [
  { name: 'หน้าจอที่ขึ้น.png', size: 184_000, url: SHOT_ERROR },
  { name: 'หัวตารางที่ใช้.xlsx', size: 18_400 },
];
const sizeText = (n) => (n >= 1024 * 1024 ? `${(n / 1024 / 1024).toFixed(n > 10e6 ? 0 : 1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);
const BLOCKED = /\.(exe|msi|bat|cmd|scr|com|apk|dmg|pkg)$/i;
const problemOf = (f) =>
  BLOCKED.test(f.name) ? 'ไฟล์โปรแกรมส่งไม่ได้'
  : f.size > 10 * 1024 * 1024 ? `ใหญ่ ${sizeText(f.size)} เกิน 10 MB ลองวางลิงก์ไว้ในข้อความแทน`
  : null;

function fileRow(f, action) {
  const bad = action === 'remove' && problemOf(f);
  const ext = f.name.split('.').pop().slice(0, 4).toUpperCase();
  const thumb = f.url ? `<img class="sd-thumb" src="${f.url}" alt="">` : `<span class="sd-thumb">${esc(ext)}</span>`;
  const act = action === 'remove'
    ? `<button type="button" class="link" data-remove="${esc(f.name)}" aria-label="เอา ${esc(f.name)} ออก">เอาออก</button>`
    : `<a class="sd-dl" href="#" data-fake="ดาวน์โหลด">ดาวน์โหลด</a>`;
  return `<li class="sd-file${bad ? ' bad' : ''}">${thumb}<span class="sd-file-name">${esc(f.name)}<small>${bad || sizeText(f.size)}</small></span>${act}</li>`;
}

function filePicker(withLabel) {
  return `
    ${withLabel ? '<span class="sd-label" id="files-label" style="display:block;font-weight:600;margin-bottom:8px">รูปหรือไฟล์ประกอบ <span class="sd-opt">(ไม่บังคับ)</span></span>' : ''}
    <p class="sd-warn">${WARNING}</p>
    <ul class="sd-files" id="picked">${picked.map((f) => fileRow(f, 'remove')).join('')}</ul>
    <input type="file" id="file-input" multiple hidden>
    <button type="button" class="secondary" id="pick">เลือกรูปหรือไฟล์</button>
    <p class="sd-help">ไม่เกิน 5 ไฟล์ ไฟล์ละไม่เกิน 10 MB รวมกันไม่เกิน 25 MB · ก๊อปรูปมาวางในช่องข้อความก็ได้</p>
    <p class="sd-err" id="file-note" role="status"></p>`;
}

// ---------------------------------------------------------------- screens

function listRow({ n, title, who, when, state, note, to, unread }) {
  return `<li><a class="sd-row${unread ? ' unread' : ''}" href="${href({ s: to })}">
    <span><span class="sd-title">${title}</span><br><span class="sd-sub">เรื่องที่ ${n}${who ? ` · ${who}` : ''} · ${when}</span></span>
    <span class="sd-state">${chip[state]}${note ? `<small${unread ? ' class="sd-new"' : ''}>${note}</small>` : ''}</span>
  </a></li>`;
}

const MINE = [
  { n: 12, title: TITLE, when: 'ตอบล่าสุด 16 ธ.ค. 14:32', state: 'you', note: 'มีคำตอบใหม่', to: 'answered', unread: true },
  { n: 11, title: 'ส่งประกาศถึงเฉพาะนักศึกษาปี 1 ต้องทำยังไง', when: 'แจ้ง 16 ธ.ค. 10:20', state: 'team', note: 'ตอบภายใน 17 ธ.ค. 10:20', to: 'waiting' },
  { n: 9, title: 'ยอดค้างชำระไม่ขึ้นใน LINE', when: 'ปิด 14 ธ.ค. 15:41', state: 'done', note: 'ยังไม่ได้ให้คะแนน', to: 'resolved' },
  { n: 7, title: 'ขอเปลี่ยนโลโก้บนเมนู', when: 'ปิด 3 ธ.ค. 11:05', state: 'done', note: 'คุณให้ 4 ดาว', to: 'rated' },
];
const OTHERS = [
  { n: 10, title: 'เจ้าหน้าที่ใหม่เข้าหน้านักศึกษาไม่ได้', who: 'ปิติ อ่าวใส', when: 'ตอบล่าสุด 15 ธ.ค. 16:10', state: 'team', to: 'waiting' },
  { n: 8, title: 'ประกาศที่ตั้งเวลาไว้ไม่ออกตามเวลา', who: 'ชูใจ ฟองคลื่น', when: 'ปิด 9 ธ.ค. 13:28', state: 'done', note: 'ให้ 5 ดาว', to: 'rated' },
];

function listScreen(s) {
  const head = `<div class="sd-head"><h1>แจ้งปัญหา / สอบถาม</h1><a class="btn" href="${href({ s: 'new' })}">แจ้งเรื่องใหม่</a></div>`;
  if (s === 'list-empty') {
    return head + `<div class="card empty"><p>ใช้งานติดตรงไหน หรือมีอะไรอยากถาม แจ้งทีมดูแลระบบได้ที่นี่ เรื่องที่แจ้งและคำตอบจะอยู่หน้านี้</p>
      <a class="btn" href="${href({ s: 'new' })}">แจ้งเรื่องแรก</a></div>`;
  }
  const all = s === 'list-all';
  const rows = all
    ? [...MINE.map((r) => ({ ...r, who: 'มานี ทะเลงาม', unread: false, note: r.unread ? '' : r.note.replace('คุณให้', 'ให้') })), ...OTHERS].sort((a, b) => b.n - a.n)
    : MINE;
  return head + `
    ${all ? `<nav class="sd-tabs" aria-label="เรื่องของใคร"><a href="${href({ s: 'list' })}">ของฉัน</a><a href="#" aria-current="page">ของทุกคน</a></nav>
    <p class="muted" style="margin-bottom:16px">คุณเห็นเรื่องของเจ้าหน้าที่ทุกคน เพราะคุณเป็นผู้ดูแลระบบของมหาวิทยาลัย</p>` : ''}
    <ul class="sd-list">${rows.map(listRow).join('')}</ul>`;
}

function formScreen(s, t) {
  const filled = s !== 'new';
  const err = s === 'new-errors';
  const urgency = [
    ['low', 'ไม่ด่วน', 'ถามวิธีใช้ หรืออยากเสนออะไร'],
    ['mid', 'ติดขัด', 'บางอย่างใช้ไม่ได้ แต่งานอื่นยังทำต่อได้'],
    ['down', 'ระบบใช้งานไม่ได้', 'เข้าหลังบ้านไม่ได้ หรือนักศึกษาใช้แชทไม่ได้'],
  ];
  const promise = t === 'out'
    ? `<div class="sd-promise off"><p><b>ตอนนี้อยู่นอกเวลาให้บริการ ส่งเรื่องไว้ได้เลย</b></p>
       <p>ทีมดูแลระบบจะตอบกลับภายใน <b>${WHEN.out.due}</b></p><p class="muted">${HOURS}</p></div>`
    : `<div class="sd-promise"><p>ถ้าส่งตอนนี้ ทีมดูแลระบบจะตอบกลับภายใน <b>${WHEN.in.due}</b></p><p class="muted">${HOURS}</p></div>`;
  return `
  <a class="back" href="${href({ s: 'list' })}">← เรื่องทั้งหมด</a>
  <h1>แจ้งเรื่องใหม่</h1>
  <div class="cols">
    <form class="sd-form" id="form" novalidate>
      ${err ? `<div class="flash err" role="alert">ยังส่งไม่ได้ มี 3 จุดที่ต้องแก้
        <ul class="sd-summary"><li>ใส่หัวข้อ</li><li>เอา บันทึกหน้าจอ.mp4 ออก (ใหญ่เกิน 10 MB)</li><li>เอา ตัวช่วยนำเข้า.exe ออก (ไฟล์โปรแกรม)</li></ul></div>` : ''}
      <div class="field">
        <label class="sd-label" for="title">หัวข้อ</label>
        <input type="text" id="title" placeholder="เช่น นำเข้ารายชื่อไม่ได้" value="${filled && !err ? TITLE : ''}" ${err ? 'aria-invalid="true"' : ''}>
        <p class="sd-err" id="title-err">${err ? 'ใส่หัวข้อก่อนส่ง' : ''}</p>
      </div>
      <div class="field">
        <label class="sd-label" for="details">รายละเอียด</label>
        <textarea id="details" rows="5" placeholder="ทำอะไรอยู่ แล้วเกิดอะไรขึ้น">${filled ? BODY : ''}</textarea>
        <p class="sd-help">มีลิงก์ก็วางไว้ในนี้ได้เลย</p>
      </div>
      <div class="field">
        <label class="sd-label" for="page">เจอที่หน้าไหน</label>
        <select id="page">
          <option selected>นำเข้ารายชื่อ</option><option>หน้าหลัก</option><option>นักศึกษา</option><option>ประกาศข่าว</option>
          <option>ยอดค้างชำระ</option><option>เตือนชำระค่าธรรมเนียม</option><option>แชทของนักศึกษา (LINE หรือ Telegram)</option><option>อื่น ๆ หรือไม่แน่ใจ</option>
        </select>
        <p class="sd-help">เลือกไว้ให้จากหน้าที่คุณเปิดอยู่ก่อนกดเข้ามา เปลี่ยนได้</p>
      </div>
      <fieldset>
        <legend>ด่วนแค่ไหน</legend>
        ${urgency.map(([v, b, d]) => `<label class="sd-choice"><input type="radio" name="urgency" value="${v}" ${v === 'mid' ? 'checked' : ''}><span><b>${b}</b><span>${d}</span></span></label>`).join('')}
      </fieldset>
      <div class="field">${filePicker(true)}</div>
      <details class="sd-captured" open>
        <summary>ข้อมูลที่ส่งไปด้วย</summary>
        <dl>
          <dt>ชื่อ</dt><dd>มานี ทะเลงาม</dd>
          <dt>ที่อยู่หน้า</dt><dd>/admin/roster</dd>
          <dt>เวลา</dt><dd>${WHEN[t].now}</dd>
          <dt>เบราว์เซอร์</dt><dd>Chrome บน Windows</dd>
          <dt>รุ่นของระบบ</dt><dd>0.0.0-prototype</dd>
        </dl>
      </details>
      ${promise}
      <div class="actions"><button type="submit">ส่งเรื่อง</button><a class="btn secondary" href="${href({ s: 'list' })}">ยกเลิก</a></div>
    </form>
    <aside class="card sd-aside">
      <p>ถ้าเป็นคำถามวิธีใช้งาน ลองถามผู้ช่วย AI ได้ คำตอบมาทันที</p>
      <button type="button" class="secondary" data-dock>ถามผู้ช่วย AI</button>
    </aside>
  </div>`;
}

function sentScreen(t) {
  return `<div class="sd-ack">
    <span class="sd-tick">${icon('<path d="m5 12.5 4.5 4.5L19 7.5"/>')}</span>
    <h1>ได้รับเรื่องของคุณแล้ว</h1>
    <p class="sd-num">เรื่องที่ 12</p>
    ${t === 'out' ? '<p class="sd-off">ขณะนี้อยู่นอกเวลาให้บริการ เราจะเริ่มดูเรื่องของคุณในวันทำการถัดไป</p>' : ''}
    <p class="sd-when">ทีมดูแลระบบจะตอบกลับภายใน<strong>${WHEN[t].due}</strong></p>
    <p class="sd-note">${HOURS}</p>
    <p class="sd-note">เมื่อมีคำตอบ เราจะส่งอีเมลแจ้งคุณ และดูได้ที่เมนู “แจ้งปัญหา / สอบถาม”</p>
    <p class="sd-note">เราให้บริการผ่านช่องทางนี้ ไม่มีบริการทางโทรศัพท์</p>
    <div class="actions"><a class="btn" href="${href({ s: 'waiting' })}">ดูเรื่องนี้</a><a class="btn secondary" href="${href({ s: 'home' })}">กลับไปทำงานต่อ</a></div>
  </div>`;
}

function msg({ team, at, text, image, files }) {
  return `<li class="sd-msg${team ? ' team' : ''}">
    <div class="sd-who"><b>${team ? 'ทีมดูแลระบบ' : 'คุณ'}</b><time>${at}</time></div>
    ${text.split('\n').map((l) => `<p>${linkify(l)}</p>`).join('')}
    ${image ? `<img class="sd-img" src="${image}" alt="รูปที่ส่งมา">` : ''}
    ${files ? `<ul class="sd-files">${files.map((f) => fileRow(f, 'download')).join('')}</ul>` : ''}
  </li>`;
}

const FIRST = { at: '16 ธ.ค. 11:00', text: BODY, image: SHOT_ERROR, files: [{ name: 'หัวตารางที่ใช้.xlsx', size: 18_400 }] };
const ANSWER = {
  team: true, at: '16 ธ.ค. 14:32',
  text: 'หัวคอลัมน์แรกในไฟล์ต้องชื่อ student_id ตามรูป ตอนนี้ในไฟล์ชื่อ “รหัสนักศึกษา” ระบบเลยหาไม่เจอ\nแนบแม่แบบมาให้ คัดลอกข้อมูลใส่แล้วลองอัปโหลดอีกครั้งได้เลย',
  image: SHOT_FIX, files: [{ name: 'แม่แบบรายชื่อ.xlsx', size: 11_300 }],
};
const THANKS = { at: '16 ธ.ค. 15:05', text: 'เปลี่ยนแล้วนำเข้าได้แล้วค่ะ ขอบคุณค่ะ' };

function replyBox(label, resolvable) {
  return `<form class="sd-reply" id="reply">
    <label class="sd-label" for="reply-text">${label}</label>
    <textarea id="reply-text" rows="3"></textarea>
    <div style="margin-top:12px">${filePicker(false)}</div>
    <div class="actions"><button type="submit">ส่งข้อความ</button>
      ${resolvable ? '<button type="button" class="secondary" id="resolve">ปัญหานี้แก้แล้ว ปิดเรื่อง</button>' : ''}</div>
  </form>`;
}

function ratingCard(rated, score) {
  if (rated) {
    return `<section class="sd-rate"><h2>ความพึงพอใจ</h2>
      <p><span class="sd-given" role="img" aria-label="${score} จาก 5 ดาว">${'★'.repeat(score)}${'☆'.repeat(5 - score)}</span></p>
      <p>“${esc(myComment)}”</p>
      <p class="muted">ขอบคุณที่ให้คะแนน แก้ได้ถึง 23 ธ.ค.</p>
      <div class="actions"><a class="btn secondary" href="${href({ s: 'resolved' })}">แก้คะแนน</a></div></section>`;
  }
  return `<form class="sd-rate" id="rate"><h2>ทีมดูแลระบบช่วยได้ดีแค่ไหน</h2>
    <div class="sd-stars" role="group" aria-label="ให้คะแนน 1 ถึง 5 ดาว">
      ${[1, 2, 3, 4, 5].map((n) => `<button type="button" data-star="${n}" aria-label="${n} ดาว" aria-pressed="false">★</button>`).join('')}
    </div>
    <div class="sd-scale"><span>ไม่ดี</span><span>ดีมาก</span></div>
    <label class="sd-label" for="comment" style="display:block;font-weight:600;margin-bottom:8px">อยากบอกอะไรเพิ่ม <span class="sd-opt">(ไม่บังคับ)</span></label>
    <textarea id="comment" rows="2" maxlength="500"></textarea>
    <p class="sd-err" id="rate-err" role="status"></p>
    <div class="actions"><button type="submit">ส่งคะแนน</button></div></form>`;
}

let myScore = 4;
let myComment = 'ตอบเร็ว มีรูปบอกว่าต้องแก้ตรงไหน';

function threadScreen(s, t) {
  const head = (c) => `<div class="sd-thread">
    <a class="back" href="${href({ s: 'list' })}">← เรื่องทั้งหมด</a>
    <h1>${TITLE}</h1>
    <div class="sd-meta">${chip[c]}<span>เรื่องที่ 12</span><span>ติดขัด</span><span>หน้า นำเข้ารายชื่อ</span></div>`;
  if (s === 'waiting') {
    return head('team') + `
      <div class="sd-banner"><p>ทีมดูแลระบบจะตอบกลับภายใน <b>${WHEN[t].due}</b></p><p class="muted">${HOURS} เมื่อมีคำตอบ เราจะส่งอีเมลแจ้งคุณ</p></div>
      <ul class="sd-msgs" id="msgs">${msg(FIRST)}</ul>
      ${replyBox('เพิ่มเติมอะไรไหม', true)}</div>`;
  }
  if (s === 'answered') {
    return head('you') + `
      <div class="sd-banner yours"><p><b>ทีมดูแลระบบตอบแล้ว ลองดูว่าแก้ได้ไหม</b></p><p>ถ้าไม่ได้ตอบกลับภายใน 23 ธ.ค. ระบบจะปิดเรื่องนี้ให้เอง</p></div>
      <ul class="sd-msgs" id="msgs">${msg(FIRST)}${msg(ANSWER)}</ul>
      ${replyBox('ตอบกลับ', true)}</div>`;
  }
  const rated = s === 'rated';
  return head('done') + `
    <div class="sd-banner ok"><p><b>เรื่องนี้แก้ไขแล้ว</b> เมื่อ 16 ธ.ค. 15:41</p></div>
    ${ratingCard(rated, myScore)}
    <ul class="sd-msgs" id="msgs">${msg(FIRST)}${msg(ANSWER)}${msg(THANKS)}<li class="sd-event">ทีมดูแลระบบเปลี่ยนสถานะเป็น แก้ไขแล้ว · 16 ธ.ค. 15:41</li></ul>
    ${replyBox('ยังไม่หายใช่ไหม ตอบกลับได้เลย เรื่องนี้จะเปิดอีกครั้ง', false)}</div>`;
}

function emailScreen() {
  return `<h1>อีเมลตอนทีมตอบ</h1>
  <div class="sd-mail">
    <header><b>ทีมดูแลระบบตอบเรื่องที่ 12 แล้ว</b>ถึง manee@sealbay.example</header>
    <div class="sd-mail-body">
      <p>เรื่องที่ 12: ${TITLE}<br>สถานะ: รอคุณตอบ</p>
      <p><a class="btn" href="${href({ s: 'answered' })}">เปิดอ่านคำตอบ</a></p>
      <p class="sd-mail-foot">กรุณาตอบกลับในระบบหลังบ้าน อีเมลนี้ไม่รับข้อความตอบกลับ</p>
    </div>
  </div>`;
}

// ---------------------------------------------------------- entry points

function drawEntry(st) {
  document.querySelectorAll('[data-entry]').forEach((n) => n.remove());
  document.body.classList.toggle('sd-entry-b', st.e === 'b');
  const inDesk = st.s !== 'home';
  // Opening or rating the answered request clears its unread count.
  const unread = ['home', 'list', 'new', 'new-filled', 'new-errors'].includes(st.s) ? 1 : 0;
  const count = unread ? `<span class="sd-count" aria-label="มีคำตอบใหม่ ${unread} เรื่อง">${unread}</span>` : '';
  const to = href({ s: 'list' });
  const home = document.querySelector('.nav a[data-home]');
  if (inDesk && st.e === 'a') home.removeAttribute('aria-current');
  else home.setAttribute('aria-current', 'page');
  document.querySelector('.menu-here').textContent = inDesk ? 'แจ้งปัญหา / สอบถาม' : 'หน้าหลัก';
  if (st.e === 'a') {
    const li = document.createElement('li');
    li.dataset.entry = '';
    li.innerHTML = `<a href="${to}" ${inDesk ? 'aria-current="page"' : ''}>${BUOY}<span class="nav-label">แจ้งปัญหา / สอบถาม</span>${inDesk ? '' : count}</a>`;
    document.querySelector('#nav-daily').nextElementSibling.append(li);
    if (count) {
      const b = document.createElement('span');
      b.dataset.entry = '';
      b.innerHTML = count;
      b.style.marginLeft = 'auto';
      document.querySelector('.menu > summary').append(b);
    }
  } else if (st.e === 'b') {
    const a = document.createElement('a');
    a.dataset.entry = '';
    a.className = 'sd-top';
    a.href = to;
    a.innerHTML = `${BUOY}<span class="sd-long">แจ้งปัญหา / สอบถาม</span><span class="sd-short">แจ้งปัญหา</span>${count}`;
    document.querySelector('header.bar .who').before(a);
  } else {
    const a = document.createElement('a');
    a.dataset.entry = '';
    a.className = 'sd-fab';
    a.href = to;
    a.innerHTML = `${BUOY}<span>แจ้งปัญหา / สอบถาม</span>${count}`;
    document.body.append(a);
  }
}

// ------------------------------------------------------- prototype's bar

function drawBar(st) {
  document.querySelector('.proto-bar')?.remove();
  if (!st.bar) return;
  const bar = document.createElement('div');
  bar.className = 'proto-bar';
  if (matchMedia('(max-width: 639px)').matches && !window.barOpen) bar.dataset.min = '';
  bar.innerHTML = `<button type="button" class="proto-toggle" title="ย่อ/ขยาย"><b>PROTO</b></button>
    <select aria-label="หน้าจอ" data-k="s">${Object.entries(SCREENS).map(([k, v]) => `<option value="${k}" ${k === st.s ? 'selected' : ''}>${v}</option>`).join('')}</select>
    <select aria-label="เวลา" data-k="t"><option value="in" ${st.t === 'in' ? 'selected' : ''}>ในเวลา</option><option value="out" ${st.t === 'out' ? 'selected' : ''}>นอกเวลา</option></select>
    <button type="button" data-step="-1" aria-label="แบบก่อนหน้า">←</button><span>ปุ่มเข้า ${ENTRIES[st.e]}</span><button type="button" data-step="1" aria-label="แบบถัดไป">→</button>`;
  bar.addEventListener('change', (ev) => go({ [ev.target.dataset.k]: ev.target.value }));
  bar.addEventListener('click', (ev) => {
    const b = ev.target.closest('button');
    if (b?.dataset.step) cycle(Number(b.dataset.step));
    if (b?.classList.contains('proto-toggle')) {
      window.barOpen = bar.toggleAttribute('data-min') === false;
    }
  });
  document.body.append(bar);
}
const cycle = (d) => {
  const keys = Object.keys(ENTRIES);
  go({ e: keys[(keys.indexOf(read().e) + d + keys.length) % keys.length] });
};
addEventListener('keydown', (ev) => {
  if (ev.target.closest('input, textarea, select, [contenteditable]')) return;
  if (ev.key === 'ArrowLeft') cycle(-1);
  if (ev.key === 'ArrowRight') cycle(1);
});

// ----------------------------------------------------------- interaction

function addFiles(list) {
  for (const f of list) {
    picked.push({ name: f.name, size: f.size, url: /^image\/(png|jpe?g|gif|webp)$/.test(f.type) ? URL.createObjectURL(f) : null });
  }
  drawPicked();
}
function drawPicked() {
  document.querySelector('#picked').innerHTML = picked.map((f) => fileRow(f, 'remove')).join('');
  const total = picked.reduce((n, f) => n + f.size, 0);
  document.querySelector('#file-note').textContent =
    picked.length > 5 ? 'ส่งได้ครั้งละ 5 ไฟล์ เอาออกก่อนแล้วค่อยส่ง'
    : total > 25 * 1024 * 1024 ? 'ไฟล์รวมกันเกิน 25 MB เอาบางไฟล์ออกก่อน' : '';
}
const filesOk = () =>
  picked.length <= 5 && !picked.some(problemOf) && picked.reduce((n, f) => n + f.size, 0) <= 25 * 1024 * 1024;

const main = document.querySelector('main');
main.addEventListener('click', (ev) => {
  const el = ev.target.closest('button, a');
  if (!el) return;
  if (el.id === 'pick') document.querySelector('#file-input').click();
  if (el.dataset.remove) { picked = picked.filter((f) => f.name !== el.dataset.remove); drawPicked(); }
  if (el.dataset.fake) ev.preventDefault();
  if (el.id === 'resolve') go({ s: 'resolved' });
  if ('dock' in el.dataset) document.querySelector('.as-dock').open = true;
  if (el.dataset.star) {
    myScore = Number(el.dataset.star);
    window.starred = true;
    main.querySelectorAll('[data-star]').forEach((b) => {
      b.classList.toggle('on', Number(b.dataset.star) <= myScore);
      b.setAttribute('aria-pressed', String(Number(b.dataset.star) === myScore));
    });
  }
});
main.addEventListener('change', (ev) => {
  if (ev.target.id === 'file-input') { addFiles(ev.target.files); ev.target.value = ''; }
});
main.addEventListener('paste', (ev) => {
  if (ev.target.tagName === 'TEXTAREA' && ev.target.id !== 'comment' && ev.clipboardData.files.length) {
    ev.preventDefault();
    addFiles(ev.clipboardData.files);
  }
});
main.addEventListener('submit', (ev) => {
  ev.preventDefault();
  const id = ev.target.id;
  if (id === 'form') {
    const title = document.querySelector('#title');
    const empty = !title.value.trim();
    title.setAttribute('aria-invalid', String(empty));
    document.querySelector('#title-err').textContent = empty ? 'ใส่หัวข้อก่อนส่ง' : '';
    if (empty) return title.focus();
    if (filesOk()) go({ s: 'sent' });
  }
  if (id === 'reply') {
    const box = document.querySelector('#reply-text');
    if ((!box.value.trim() && !picked.length) || !filesOk()) return box.focus();
    const li = document.createElement('ul');
    li.innerHTML = msg({ at: 'เมื่อสักครู่', text: box.value, files: picked.length ? picked : null });
    const node = li.firstElementChild;
    node.insertAdjacentHTML('beforeend', '<div class="sd-sending">กำลังส่ง…</div>');
    document.querySelector('#msgs').append(node);
    setTimeout(() => node.querySelector('.sd-sending')?.remove(), 2000);
    box.value = '';
    picked = [];
    drawPicked();
    const meta = document.querySelector('.sd-meta .chip');
    meta.outerHTML = chip.team;
    const banner = document.querySelector('.sd-banner');
    if (read().s !== 'waiting') { banner.className = 'sd-banner'; banner.innerHTML = '<p>ส่งแล้ว รอทีมดูแลระบบตอบ เมื่อมีคำตอบ เราจะส่งอีเมลแจ้งคุณ</p>'; }
    document.querySelector('.sd-rate')?.remove();
  }
  if (id === 'rate') {
    if (!window.starred) { document.querySelector('#rate-err').textContent = 'เลือกจำนวนดาวก่อนส่ง'; return; }
    myComment = document.querySelector('#comment').value.trim();
    go({ s: 'rated' });
  }
});

const homeHtml = main.innerHTML;
function render() {
  const st = read();
  picked = ['new-filled'].includes(st.s) ? SAMPLE()
    : st.s === 'new-errors' ? [...SAMPLE(), { name: 'บันทึกหน้าจอ.mp4', size: 34e6 }, { name: 'ตัวช่วยนำเข้า.exe', size: 2.1e6 }]
    : [];
  window.starred = false;
  main.innerHTML =
    st.s === 'home' ? homeHtml
    : st.s.startsWith('list') ? listScreen(st.s)
    : st.s.startsWith('new') ? formScreen(st.s, st.t)
    : st.s === 'sent' ? sentScreen(st.t)
    : st.s === 'email' ? emailScreen()
    : threadScreen(st.s, st.t);
  if (st.s === 'rated' && !myComment) main.querySelector('.sd-rate p + p')?.remove();
  document.querySelector('.as-dock').open = false;
  drawEntry(st);
  drawBar(st);
  scrollTo(0, 0);
}
addEventListener('hashchange', render);
render();
