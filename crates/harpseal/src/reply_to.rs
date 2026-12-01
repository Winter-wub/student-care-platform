//! [`WithReplyTo`]: the Deployment's `Reply-To` address, put on every email
//! an [`EmailSender`] sends. It wraps any sender (Resend, SMTP, a test sink),
//! so the Core's own mail (OTP, reminders, notices) needs no knowledge of it.

use std::sync::Arc;

use async_trait::async_trait;

use crate::kernel::students::email::is_email;
use crate::port_types::Email;
use crate::ports::EmailSender;
use crate::{Error, Result};

/// `value` trimmed, if it is one plain email address (`name@example.com`;
/// no display name). Empty is [`Error::Invalid`] too: a runtime that treats
/// an empty setting as unset checks that before calling this.
///
/// A display name is refused on purpose: replies go to an address, and the
/// header must never carry anything a mail provider could parse differently.
pub fn validate_reply_to(value: &str) -> Result<String> {
    let v = value.trim();
    if is_email(v) {
        Ok(v.to_string())
    } else {
        Err(Error::Invalid(format!(
            "reply-to address {v:?} is not an email address (expected name@example.com)"
        )))
    }
}

/// Sends through `inner`, with `Reply-To` set to the Deployment's address on
/// every email that does not carry its own `reply_to`.
pub struct WithReplyTo {
    inner: Arc<dyn EmailSender>,
    reply_to: String,
}

impl WithReplyTo {
    /// Wraps `inner`. [`Error::Invalid`] unless `reply_to` is an email
    /// address ([`validate_reply_to`]).
    pub fn new(inner: Arc<dyn EmailSender>, reply_to: &str) -> Result<Self> {
        Ok(Self {
            inner,
            reply_to: validate_reply_to(reply_to)?,
        })
    }

    /// Wraps `inner` when `reply_to` is set, else returns it unchanged
    /// (no header, as before). A value that is only whitespace counts as unset.
    pub fn maybe(
        inner: Arc<dyn EmailSender>,
        reply_to: Option<&str>,
    ) -> Result<Arc<dyn EmailSender>> {
        match reply_to.map(str::trim).filter(|v| !v.is_empty()) {
            Some(addr) => Ok(Arc::new(Self::new(inner, addr)?)),
            None => Ok(inner),
        }
    }

    fn stamp(&self, mut email: Email) -> Email {
        email.reply_to.get_or_insert_with(|| self.reply_to.clone());
        email
    }
}

#[async_trait]
impl EmailSender for WithReplyTo {
    async fn send(&self, email: Email) -> Result<()> {
        self.inner.send(self.stamp(email)).await
    }

    async fn send_keyed(&self, email: Email, key: &str) -> Result<()> {
        self.inner.send_keyed(self.stamp(email), key).await
    }

    fn dedupes(&self) -> bool {
        self.inner.dedupes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_one_plain_address_and_trims_it() {
        assert_eq!(
            validate_reply_to("  help@sealbay.example ").unwrap(),
            "help@sealbay.example"
        );
    }

    #[test]
    fn refuses_what_is_not_one_plain_address() {
        for bad in [
            "",
            "   ",
            "help",
            "help@",
            "@sealbay.example",
            "help@localhost",
            "Help Desk <help@sealbay.example>",
            "a@sealbay.example, b@sealbay.example",
            "help@sealbay.example\r\nBcc: x@y.example",
        ] {
            assert!(
                matches!(validate_reply_to(bad), Err(Error::Invalid(_))),
                "{bad:?} should be refused"
            );
        }
    }
}
