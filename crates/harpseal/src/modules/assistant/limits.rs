//! What stops the Assistant before it calls the model: the switch, the
//! monthly cost cap (Cloudflare bills by the UTC month) and the
//! questions per Staff member per 24 hours.

use super::{CAP_KEY, DAILY_KEY, ENABLED_KEY, store};
use crate::{Result, Services, SettingValue, Settings};

const DAY_MS: i64 = 86_400_000;

/// Why the Assistant will not take a question now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// `assistant.enabled` is off.
    Off,
    /// The Deployment gave the Module no model.
    NoModel,
    /// This month's cost reached `assistant.monthly_cap_usd`.
    MonthlyCap,
    /// The Staff member asked `assistant.daily_per_staff` questions in the
    /// last 24 hours.
    Daily,
}

impl Stop {
    /// Catalog key of what Staff read.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Stop::Off => "assistant.stop.off",
            Stop::NoModel => "assistant.stop.no_model",
            Stop::MonthlyCap => "assistant.stop.cap",
            Stop::Daily => "assistant.stop.daily",
        }
    }
}

async fn number(settings: &Settings, key: &str) -> Result<i64> {
    Ok(match settings.get(key).await? {
        SettingValue::Number(n) => n,
        _ => 0,
    })
}

/// Whether the switch is on (off when the setting is unreadable).
pub(crate) async fn enabled(settings: &Settings) -> bool {
    matches!(
        settings.get(ENABLED_KEY).await,
        Ok(SettingValue::Bool(true))
    )
}

/// The start of the UTC month of `now_ms`.
pub(crate) fn month_start(now_ms: i64) -> i64 {
    let today = crate::deployment::civil_day(now_ms, 0);
    let day: i64 = today[8..].parse().unwrap_or(1);
    now_ms - now_ms.rem_euclid(DAY_MS) - (day - 1) * DAY_MS
}

/// This month's cost so far, in micro-USD.
pub(crate) async fn month_cost(s: &Services) -> Result<i64> {
    Ok(store::usage_since(s, month_start(s.now_ms())).await?.3)
}

/// Whether a model call may run now (the monthly cap).
pub(crate) async fn may_call(s: &Services, settings: &Settings) -> Result<Option<Stop>> {
    let cap = number(settings, CAP_KEY).await?.saturating_mul(1_000_000);
    Ok((month_cost(s).await? >= cap).then_some(Stop::MonthlyCap))
}

/// Whether `staff` may ask a new question now.
pub(crate) async fn may_ask(
    s: &Services,
    settings: &Settings,
    staff: &str,
    has_model: bool,
) -> Result<Option<Stop>> {
    if !enabled(settings).await {
        return Ok(Some(Stop::Off));
    }
    if !has_model {
        return Ok(Some(Stop::NoModel));
    }
    let daily = number(settings, DAILY_KEY).await?;
    if store::questions_since(s, staff, s.now_ms() - DAY_MS).await? >= daily {
        return Ok(Some(Stop::Daily));
    }
    may_call(s, settings).await
}

#[cfg(test)]
mod tests {
    use super::month_start;

    #[test]
    fn month_start_is_utc_midnight_of_the_first() {
        // 2026-11-05T00:00:00Z → 2026-11-01T00:00:00Z
        let nov5 = 1_793_836_800_000;
        assert_eq!(month_start(nov5), nov5 - 4 * 86_400_000);
        assert_eq!(month_start(nov5 + 1234), nov5 - 4 * 86_400_000);
        assert_eq!(month_start(nov5 - 4 * 86_400_000), nov5 - 4 * 86_400_000);
    }
}
