//! Declining the Consent Card: nothing is linked or recorded, the Student
//! can link later, and the Cards of a linked account have no decline.

mod support;

use harpseal::{Button, Message, RequestCtx, links};
use harpseal_channel_fake::FakeProfile;
use harpseal_testing::TestApp;
use support::{Chat, HELLO, actions_of, boot, boot_with, col, live_link, officer, sql, text_of};

const ACCEPT: &str = "kernel.consent.accept";
const DECLINE: &str = "kernel.consent.decline";
const DECLINED: &str = "ยังไม่ได้ผูกบัญชีครับ คุณผูกบัญชีภายหลังได้ทุกเมื่อ";

/// The Card in `seen`.
fn card(seen: &[Message]) -> &harpseal::Card {
    let found = seen.iter().find_map(|m| match m {
        Message::Card(c) => Some(c),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("no Card in {seen:?}"))
}

/// No Link, no Consent, and no event that could read as either.
async fn nothing_recorded(app: &TestApp) {
    for sql in [
        "SELECT count(*) FROM link",
        "SELECT count(*) FROM consent",
        "SELECT count(*) FROM audit_log",
        "SELECT count(*) FROM security_event",
    ] {
        assert_eq!(app.count(sql).await, 0, "{sql}");
    }
}

/// The account waits on the Card with nothing remembered from before.
async fn waits_on_the_card(app: &TestApp) {
    let acct = app
        .query(
            "SELECT flow_state, json_extract(flow_data, '$.consent_version') AS cv, \
             json_extract(flow_data, '$.challenge_id') AS ch FROM channel_account",
        )
        .await;
    assert_eq!(
        col(&acct, "flow_state").as_deref(),
        Some("awaiting_consent")
    );
    assert_eq!(col(&acct, "cv"), None);
    assert_eq!(col(&acct, "ch"), None);
}

/// Declining records nothing; the next message shows the Card again and
/// accepting it then links as usual.
async fn decline_then_link(profile: FakeProfile) {
    let (h, app) = boot(profile).await;
    let mut c = Chat::new(&h, &app, "u1");
    let seen = c.follow().await;
    assert_eq!(actions_of(&seen[1]), [ACCEPT, DECLINE]);
    let labels: Vec<&str> = card(&seen).buttons.iter().map(Button::label).collect();
    assert_eq!(&labels[..2], ["ยอมรับ", "ยังไม่ผูกบัญชี"]);

    let seen = c.press(DECLINE).await;
    assert!(
        matches!(&seen[..], [Message::Text(t)] if t.starts_with(DECLINED)),
        "{seen:?}"
    );
    nothing_recorded(&app).await;
    waits_on_the_card(&app).await;
    assert!(matches!(c.menu(), Some(None)), "the Menu stays locked");

    // A student id typed now is not taken: the Card again, no code.
    let seen = c.text("68010001").await;
    assert!(matches!(&seen[..], [Message::Card(_)]), "{seen:?}");
    assert_eq!(actions_of(&seen[0]), [ACCEPT, DECLINE]);
    assert!(h.emails().is_empty());
    // So does the locked Menu's start entry, with the welcome.
    c.press(DECLINE).await;
    let seen = c.press("kernel.link.start").await;
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert_eq!(actions_of(&seen[1]), [ACCEPT, DECLINE]);
    nothing_recorded(&app).await;

    c.press(ACCEPT).await;
    c.text("68010001").await;
    let code = c.code();
    assert!(text_of(&c.text(&code).await[0]).starts_with("เชื่อมต่อสำเร็จ"));
    assert_eq!(app.count("SELECT count(*) FROM link").await, 1);
    assert_eq!(app.count("SELECT count(*) FROM consent").await, 1);
}

#[tokio::test]
async fn a_declined_card_leaves_nothing_and_can_be_accepted_later() {
    decline_then_link(FakeProfile::Full).await;
    decline_then_link(FakeProfile::LineLike).await;
    decline_then_link(FakeProfile::TelegramLike).await;
}

#[tokio::test]
async fn decline_after_an_accept_forgets_it() {
    let (h, app) = boot(FakeProfile::Full).await;
    let mut c = Chat::new(&h, &app, "u1");
    c.follow().await;
    c.press(ACCEPT).await;
    // While the bot asks for the student id.
    let seen = c.press(DECLINE).await;
    assert!(text_of(&seen[0]).starts_with(DECLINED), "{seen:?}");
    waits_on_the_card(&app).await;
    let seen = c.text("68010001").await;
    assert!(matches!(&seen[..], [Message::Card(_)]), "{seen:?}");
    assert!(h.emails().is_empty());

    // While a code is open: it is cancelled and no longer links.
    c.press(ACCEPT).await;
    c.text("68010001").await;
    let code = c.code();
    let seen = c.press(DECLINE).await;
    assert!(text_of(&seen[0]).starts_with(DECLINED), "{seen:?}");
    waits_on_the_card(&app).await;
    assert_eq!(
        app.count("SELECT count(*) FROM verification_challenge WHERE state = 'pending'")
            .await,
        0
    );
    let seen = c.text(&code).await;
    assert!(matches!(&seen[..], [Message::Card(_)]), "{seen:?}");
    nothing_recorded(&app).await;
}

#[tokio::test]
async fn a_linked_account_has_no_decline() {
    let (h, app) = boot(FakeProfile::Full).await;
    let staff = officer(&h).await;
    let ctx = RequestCtx::default();
    let d = app.deployment();
    let mut c = Chat::new(&h, &app, "u1");
    c.link("68010001").await;
    // A decline button left in the chat does nothing to the Link.
    let seen = c.press(DECLINE).await;
    assert!(text_of(&seen[0]).starts_with("ปุ่มนี้ใช้ไม่ได้แล้ว"), "{seen:?}");
    assert_eq!(text_of(&c.press("hello.say").await[0]), HELLO);
    assert_eq!(app.count("SELECT count(*) FROM consent").await, 1);

    // Nor does the re-consent Card offer it.
    sql(
        &h,
        "INSERT INTO setting (key, locale, value, updated_at) \
         VALUES ('kernel.consent.version', '', '2', 1)",
    )
    .await;
    let seen = c.press(DECLINE).await;
    assert_eq!(actions_of(&seen[0]), [ACCEPT]);
    assert_eq!(app.count("SELECT count(*) FROM consent").await, 1);

    // Nor the Card a Manual Link pushes.
    let id = live_link(&h, "u1").await;
    links::revoke_by_staff(d, &id, &staff, &ctx).await.unwrap();
    let mut other = Chat::new(&h, &app, "u2");
    other.follow().await;
    h.fake_channel().take_sent();
    links::manual_link(d, "s4", "fake", "u2", &staff, &ctx)
        .await
        .unwrap();
    assert_eq!(actions_of(&other.seen_since()[1]), [ACCEPT]);
}

#[tokio::test]
async fn the_label_and_the_reply_are_texts() {
    let toml = "[texts.th]\n\
                \"kernel.consent.decline\" = \"ไว้ทีหลัง\"\n\
                \"kernel.consent.declined_reply\" = \"ไว้ค่อยผูกบัญชีได้\"";
    let (h, app) = boot_with(FakeProfile::Full, toml, |s| s).await;
    let mut c = Chat::new(&h, &app, "u1");
    let seen = c.follow().await;
    assert_eq!(card(&seen).buttons[1].label(), "ไว้ทีหลัง");
    let seen = c.press(DECLINE).await;
    assert!(
        matches!(&seen[..], [Message::Text(t)] if t == "ไว้ค่อยผูกบัญชีได้"),
        "{seen:?}"
    );

    // A saved edit wins over the TOML, without a restart.
    sql(
        &h,
        "INSERT INTO setting (key, locale, value, updated_at) VALUES \
         ('kernel.consent.decline', 'th', 'ยังก่อน', 1), \
         ('kernel.consent.declined_reply', 'th', 'ยังไม่ผูกให้ครับ', 1)",
    )
    .await;
    let seen = c.text("สวัสดี").await;
    assert_eq!(card(&seen).buttons[1].label(), "ยังก่อน");
    let seen = c.press(DECLINE).await;
    assert!(
        matches!(&seen[..], [Message::Text(t)] if t == "ยังไม่ผูกให้ครับ"),
        "{seen:?}"
    );
}
