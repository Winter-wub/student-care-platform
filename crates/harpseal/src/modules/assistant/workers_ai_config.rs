//! [`WorkersAiConfig`]: the Workers AI settings a Deployment reads from
//! its secrets and vars (never from TOML), the same way on a Worker and
//! natively, and the [`Assistant`] they make.

use std::sync::Arc;

use super::{Assistant, DEFAULT_FALLBACK, WorkersAi};
use crate::ports::HttpClient;

/// The variables [`WorkersAiConfig::from_lookup`] reads, in order: the
/// account id and API token (secrets; both set or the Assistant is not
/// connected), the main model and the fallback (vars; empty keeps the
/// defaults, a fallback of `none` turns it off).
pub const WORKERS_AI_VARS: [&str; 4] = [
    "WORKERS_AI_ACCOUNT_ID",
    "WORKERS_AI_TOKEN",
    "WORKERS_AI_MODEL",
    "WORKERS_AI_FALLBACK_MODEL",
];

/// Workers AI account, token and models.
#[derive(Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct WorkersAiConfig {
    /// Cloudflare account id.
    pub account_id: String,
    /// API token with Workers AI Read and Edit.
    pub token: String,
    /// Main model; empty for [`super::DEFAULT_MODEL`].
    pub model: String,
    /// Fallback model; empty for [`DEFAULT_FALLBACK`], `none` for none.
    pub fallback: String,
}

impl core::fmt::Debug for WorkersAiConfig {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WorkersAiConfig")
            .field("account_id", &self.account_id)
            .field(
                "token",
                &if self.token.is_empty() {
                    ""
                } else {
                    "<redacted>"
                },
            )
            .field("model", &self.model)
            .field("fallback", &self.fallback)
            .finish()
    }
}

impl WorkersAiConfig {
    /// Reads [`WORKERS_AI_VARS`] through `get` (the environment natively,
    /// Worker secrets and vars on Workers); missing values are empty.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Self {
        let v = |k: &str| get(k).unwrap_or_default().trim().to_string();
        let [account, token, model, fallback] = WORKERS_AI_VARS;
        Self {
            account_id: v(account),
            token: v(token),
            model: v(model),
            fallback: v(fallback),
        }
    }

    /// Whether the account id and the token are both set.
    pub fn is_set(&self) -> bool {
        !self.account_id.is_empty() && !self.token.is_empty()
    }

    /// The Assistant on these settings, or [`Assistant::unconnected`]
    /// when the account id or the token is missing.
    pub fn assistant(&self, http: Arc<dyn HttpClient>) -> Assistant {
        if !self.is_set() {
            return Assistant::unconnected();
        }
        let fallback = match self.fallback.as_str() {
            "" => Some(DEFAULT_FALLBACK.to_string()),
            f if f.eq_ignore_ascii_case("none") => None,
            f => Some(f.to_string()),
        };
        Assistant::new(
            WorkersAi::new(http, &self.account_id, &self.token)
                .model(&self.model)
                .fallback(fallback),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_in_order_and_redacts() {
        let c = WorkersAiConfig::from_lookup(|k| Some(format!(" {k} ")));
        assert_eq!(c.account_id, "WORKERS_AI_ACCOUNT_ID");
        assert!(c.is_set());
        assert!(!format!("{c:?}").contains("WORKERS_AI_TOKEN"));
        assert!(!WorkersAiConfig::from_lookup(|_| None).is_set());
    }
}
