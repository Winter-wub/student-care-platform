//! The Deployment's `Reply-To` address (`Harness::with_reply_to`, what a
//! runtime does from `HARPSEAL_EMAIL_REPLY_TO` / `EMAIL_REPLY_TO`): the Core's
//! own mail carries it, and without one there is no header. Fictional
//! Students of Seal Bay University.

mod support;

use harpseal::{Email, Statement};
use harpseal_channel_fake::FakeProfile;
use harpseal_testing::Harness;
use support::{Chat, Hello, ROSTER};

async fn otp_email(h: &Harness) -> Email {
    let app = h.boot(h.builder().module(Hello).build().unwrap()).await;
    for sql in ROSTER {
        h.db().execute(Statement::new(*sql)).await.unwrap();
    }
    let mut c = Chat::new(h, &app, "u1");
    c.follow().await;
    c.press("kernel.consent.accept").await;
    c.text("68010001").await;
    h.email().last().expect("the OTP email went out")
}

#[tokio::test]
async fn the_otp_email_carries_the_reply_to_the_deployment_sets() {
    let h = Harness::new()
        .with_fake_profile(FakeProfile::LineLike)
        .with_reply_to("help@sealbay.example");
    assert_eq!(
        otp_email(&h).await.reply_to.as_deref(),
        Some("help@sealbay.example")
    );
}

#[tokio::test]
async fn without_a_reply_to_the_email_has_none() {
    let h = Harness::new().with_fake_profile(FakeProfile::LineLike);
    assert_eq!(otp_email(&h).await.reply_to, None);
}

fn mail(reply_to: Option<&str>) -> Email {
    Email {
        to: "s68010001@student.sealbay.example".into(),
        subject: "รหัสยืนยัน".into(),
        text: "123456".into(),
        html: None,
        reply_to: reply_to.map(Into::into),
    }
}

#[tokio::test]
async fn every_send_gets_it_and_an_email_that_names_its_own_keeps_it() {
    let h = Harness::new().with_reply_to("help@sealbay.example");
    h.email().set_dedupes(true);
    let s = h.services();
    assert!(s.email.dedupes(), "the wrapper keeps the sender's answer");
    s.email.send(mail(None)).await.unwrap();
    s.email.send_keyed(mail(None), "k").await.unwrap();
    s.email
        .send(mail(Some("registrar@sealbay.example")))
        .await
        .unwrap();
    let got: Vec<_> = h.emails().into_iter().map(|e| e.reply_to).collect();
    assert_eq!(
        got,
        [
            Some("help@sealbay.example".to_string()),
            Some("help@sealbay.example".to_string()),
            Some("registrar@sealbay.example".to_string()),
        ]
    );
}

#[test]
#[should_panic(expected = "reply-to")]
fn a_value_that_is_not_an_address_is_refused() {
    let _ = Harness::new().with_reply_to("help desk");
}
