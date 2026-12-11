//! Declarative gateway-policy specification.
//!
//! Spec payload of `ai_gateway_policies` rows, shared with the YAML schema in
//! `services/gateway/policies.yaml`. Carries quota windows, request-rate
//! windows and safety configuration.
//!
//! Rate windows are admission throttles, not budgets: a fixed window per user
//! or per API key, counted cluster-wide, that refuses with 429 and
//! `Retry-After` regardless of `quota_mode`.
//!
//! Model exposure lives on the profile's gateway catalog, not here — see
//! `GatewayConfig::is_model_exposed`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod safety;
mod window;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::QuotaSubjectKind;
use systemprompt_manifest::EnforcementMode;

pub use safety::{
    DEFAULT_SCANNER_TIMEOUT_MS, HeuristicConfig, SafetyConfig, SafetyHistoryMode, ScannerFailMode,
    ScannerSettings,
};
pub use window::{CalendarPeriod, LIFETIME_BUCKET_SECONDS, WindowSpan};

/// One quota ceiling set. With `calendar` set the window resets on that UTC
/// calendar boundary (`lifetime`: never) and `window_seconds` is not read.
///
/// `applies_to` scopes the window to some callers ([`WindowScope`]); for
/// everyone else it is neither charged nor checked.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuotaWindow {
    #[serde(default)]
    pub window_seconds: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar: Option<CalendarPeriod>,
    #[serde(default = "default_subject")]
    pub subject: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applies_to: Option<WindowScope>,
    pub max_requests: Option<i64>,
    pub max_input_tokens: Option<i64>,
    pub max_output_tokens: Option<i64>,
    #[serde(default)]
    pub max_cost_microdollars: Option<i64>,
}

/// The callers a quota window applies to: those a subject dimension's provider
/// gives `value`, or any value at all when `value` is not set.
///
/// The provider alone decides it; the request's own attribution is not read,
/// so a caller can neither leave nor join the set. When the window's
/// `subject` is this same dimension its bucket is keyed by `value` (the
/// provider's first value when unset), again without reading the request's
/// attribution.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WindowScope {
    pub dimension: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

impl Default for QuotaWindow {
    fn default() -> Self {
        Self {
            window_seconds: 0,
            calendar: None,
            subject: default_subject(),
            applies_to: None,
            max_requests: None,
            max_input_tokens: None,
            max_output_tokens: None,
            max_cost_microdollars: None,
        }
    }
}

impl QuotaWindow {
    #[must_use]
    pub fn span(&self, now: DateTime<Utc>) -> WindowSpan {
        self.calendar.map_or_else(
            || WindowSpan::fixed(now, self.window_seconds),
            |period| WindowSpan::calendar(now, period),
        )
    }

    pub const fn validate_span(&self) -> Result<(), &'static str> {
        match (self.calendar, self.window_seconds) {
            (None, seconds) if seconds < 1 => {
                Err("window_seconds must be at least 1 unless calendar is set")
            },
            (Some(_), seconds) if seconds != 0 => {
                Err("set either calendar or window_seconds, not both")
            },
            _ => Ok(()),
        }
    }

    #[must_use]
    pub fn label(&self) -> String {
        match self.calendar {
            Some(CalendarPeriod::Day) => "calendar-day".to_owned(),
            Some(CalendarPeriod::Week) => "calendar-week".to_owned(),
            Some(CalendarPeriod::Month) => "calendar-month".to_owned(),
            Some(CalendarPeriod::Lifetime) => "lifetime".to_owned(),
            None => format!("{}s", self.window_seconds),
        }
    }
}

fn default_subject() -> String {
    QuotaSubjectKind::User.to_string()
}

// Why: a request-rate window is counted per principal; a scope dimension has
// no per-request identity to throttle on, so the policy file rejects it here
// rather than silently skipping the window at request time.
fn principal_subject<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<QuotaSubjectKind, D::Error> {
    let kind = QuotaSubjectKind::deserialize(deserializer)?;
    if kind.is_principal() {
        Ok(kind)
    } else {
        Err(serde::de::Error::custom(format!(
            "rate window subject must be `user` or `api_key`, got `{kind}`"
        )))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RateWindow {
    pub window_seconds: u32,
    #[serde(deserialize_with = "principal_subject")]
    pub subject: QuotaSubjectKind,
    pub max_requests: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct GatewayPolicySpec {
    #[serde(default)]
    pub quota_mode: EnforcementMode,
    #[serde(default)]
    pub quota_windows: Vec<QuotaWindow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rate_windows: Vec<RateWindow>,
    #[serde(default)]
    pub safety: SafetyConfig,
}

impl GatewayPolicySpec {
    #[must_use]
    pub fn permissive() -> Self {
        Self::default()
    }
}
