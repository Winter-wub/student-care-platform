# PROTOTYPE: the support desk as Staff see it (#210)

Throwaway. **Do not merge.** It exists to get the owner's reaction for #210 (part of the map in #198). There is no backend, nothing is stored or sent, and every name, date and file is invented (Seal Bay University).

## Open it

```sh
open docs/prototypes/support-desk/index.html
```

No build and no server. The page is the real back-office shell, captured from `just run`, with the real stylesheets linked from `crates/harpseal/src/`, so it has to stay inside a checkout of this repo.

The dark **PROTO** bar at the bottom is not part of the design. It switches the screen, and inside or outside working hours. The same state is in the URL: `#s=answered&t=out`.

This is the version after the owner's answers on #210: entry point in the top bar, three urgency levels with one reply-time promise, the team called ทีมพัฒนาระบบ, and the Student data warning on a reply only once a file is picked. The three entry points that were compared are in commit `5ff2959`.

It also follows two decisions of 17 Dec 2026: the desk sends no email (#227), and a support request never closes by itself (#230).

## Try this

1. แจ้งปัญหา / สอบถาม in the top bar → แจ้งเรื่องใหม่ → pick a file or paste an image → ส่งเรื่อง
2. ดูเรื่องนี้ → write a reply → ส่งข้อความ
3. Switch the screen to "รอคุณตอบ" → ปัญหานี้แก้แล้ว ปิดเรื่อง → give stars → ส่งคะแนน
4. Reply on the resolved request: it goes back to รอทีมพัฒนาตอบ

## Screenshots

Desktop is 1280 px wide, phone is 390 px. All in [`screenshots/`](screenshots/).

| Screen | Desktop | Phone |
|---|---|---|
| Entry point: in the top bar, with unread count | [desktop](screenshots/01-entry-top-bar-desktop.png) | [phone](screenshots/01-entry-top-bar-phone.png) |
| My requests | [desktop](screenshots/04-list-desktop.png) | [phone](screenshots/04-list-phone.png) |
| All requests (Administrator) | [desktop](screenshots/05-list-administrator-desktop.png) | [phone](screenshots/05-list-administrator-phone.png) |
| No requests yet | [desktop](screenshots/06-list-empty-desktop.png) | [phone](screenshots/06-list-empty-phone.png) |
| New request, empty | [desktop](screenshots/07-form-empty-desktop.png) | [phone](screenshots/07-form-empty-phone.png) |
| New request, filled in | [desktop](screenshots/08-form-filled-desktop.png) | [phone](screenshots/08-form-filled-phone.png) |
| New request, outside working hours | [desktop](screenshots/09-form-out-of-hours-desktop.png) | [phone](screenshots/09-form-out-of-hours-phone.png) |
| New request, cannot send yet | [desktop](screenshots/10-form-errors-desktop.png) | [phone](screenshots/10-form-errors-phone.png) |
| Received, inside working hours | [desktop](screenshots/11-sent-in-hours-desktop.png) | [phone](screenshots/11-sent-in-hours-phone.png) |
| Received, outside working hours | [desktop](screenshots/12-sent-out-of-hours-desktop.png) | [phone](screenshots/12-sent-out-of-hours-phone.png) |
| Request: รอทีมพัฒนาตอบ | [desktop](screenshots/13-thread-waiting-for-team-desktop.png) | [phone](screenshots/13-thread-waiting-for-team-phone.png) |
| Request: รอคุณตอบ | [desktop](screenshots/14-thread-team-answered-desktop.png) | [phone](screenshots/14-thread-team-answered-phone.png) |
| Replying, a file picked: the warning appears | [desktop](screenshots/14b-thread-reply-file-picked-desktop.png) | [phone](screenshots/14b-thread-reply-file-picked-phone.png) |
| Request: แก้ไขแล้ว, asking for a rating | [desktop](screenshots/15-thread-resolved-rate-desktop.png) | [phone](screenshots/15-thread-resolved-rate-phone.png) |
| Request: rated | [desktop](screenshots/16-thread-rated-desktop.png) | [phone](screenshots/16-thread-rated-phone.png) |

## What is faked

- One request's content is reused for every thread screen, whichever row of the list you open.
- Dates are fixed: Wed 16 Dec 2026 11:00 inside working hours, Sat 19 Dec 2026 14:20 outside. The reply-by times are typed in, not calculated.
- The "screenshots" people attached are drawn SVGs. Downloads do nothing. The Assistant button opens an empty dock.

## Not prototyped

Deleting a file after it was sent, a message that fails to send, the apology shown once the reply-by time has passed (#224), a request marked งานเพิ่มเติม (#219), and the support address on the sign-in page (#208).
