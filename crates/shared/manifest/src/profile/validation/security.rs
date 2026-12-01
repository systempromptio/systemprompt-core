//! Security, database-pool, governance and external-URL profile checks.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::super::Profile;
use super::super::governance::{AuditConfig, AuthzMode, QuotaConfig, UNRESTRICTED_ACKNOWLEDGEMENT};
use super::super::security::{GATEWAY_REQUIRED_RESOURCE_AUDIENCES, UiSessionConfig};
use systemprompt_models::auth::{JwtAudience, PurposePattern};

const UI_SESSION_ACCESS_TTL_SECS: std::ops::RangeInclusive<i64> = 60..=3600;
const UI_SESSION_ABSOLUTE_SECS: std::ops::RangeInclusive<i64> = 300..=2_592_000;
const UI_SESSION_STEP_UP_MIN_AGE_SECS: i64 = 60;

fn validate_ui_session(ui_session: &UiSessionConfig, errors: &mut Vec<String>) {
    let UiSessionConfig {
        access_ttl_secs,
        absolute_secs,
        step_up_max_age_secs,
    } = *ui_session;

    if !UI_SESSION_ACCESS_TTL_SECS.contains(&access_ttl_secs) {
        errors.push(format!(
            "security.ui_session.access_ttl_secs must be between {} and {} (got {access_ttl_secs})",
            UI_SESSION_ACCESS_TTL_SECS.start(),
            UI_SESSION_ACCESS_TTL_SECS.end()
        ));
    }
    if !UI_SESSION_ABSOLUTE_SECS.contains(&absolute_secs) {
        errors.push(format!(
            "security.ui_session.absolute_secs must be between {} and {} (got {absolute_secs})",
            UI_SESSION_ABSOLUTE_SECS.start(),
            UI_SESSION_ABSOLUTE_SECS.end()
        ));
    }
    if access_ttl_secs > absolute_secs {
        errors.push(format!(
            "security.ui_session.access_ttl_secs ({access_ttl_secs}) must not exceed \
             security.ui_session.absolute_secs ({absolute_secs}) — an access token never outlives \
             the session"
        ));
    }
    if !(UI_SESSION_STEP_UP_MIN_AGE_SECS..=absolute_secs).contains(&step_up_max_age_secs) {
        errors.push(format!(
            "security.ui_session.step_up_max_age_secs must be between \
             {UI_SESSION_STEP_UP_MIN_AGE_SECS} and security.ui_session.absolute_secs \
             ({absolute_secs}) (got {step_up_max_age_secs})"
        ));
    }
}

impl Profile {
    pub(crate) fn validate_security_settings(&self, errors: &mut Vec<String>) {
        if self.security.access_token_expiration <= 0 {
            errors.push("Security access_token_expiration must be positive".to_owned());
        }

        if self.security.refresh_token_expiration <= 0 {
            errors.push("Security refresh_token_expiration must be positive".to_owned());
        }

        if self.security.api_keys.max_lifetime_days == Some(0) {
            errors.push(
                "security.api_keys.max_lifetime_days must be greater than 0, or omitted for no \
                 ceiling"
                    .to_owned(),
            );
        }

        for pattern in &self.security.api_keys.issuable_purposes {
            if let Err(error) = PurposePattern::parse(pattern) {
                errors.push(format!(
                    "security.api_keys.issuable_purposes entry {pattern:?} is not a purpose \
                     pattern: {error}"
                ));
            }
        }

        validate_ui_session(&self.security.ui_session, errors);

        if !self
            .security
            .audiences
            .iter()
            .any(|aud| JwtAudience::FIRST_PARTY.contains(aud))
        {
            errors.push(
                "security.jwt_audiences must include at least one first-party surface \
                 (web, api, a2a, mcp) — session-context token validation pins the `aud` \
                 claim to that set, so tokens minted without one would be rejected on \
                 every request. Add the standard audiences to the profile YAML and restart."
                    .to_owned(),
            );
        }

        if self.security.audiences.contains(&JwtAudience::Ui) {
            errors.push(
                "security.jwt_audiences must not include `ui` — it is the audience of a person's \
                 UI session, which only the documents routes admit; listing it would mint every \
                 token for that surface and widen what it accepts. Remove it from the profile \
                 YAML and restart."
                    .to_owned(),
            );
        }

        if self
            .security
            .allowed_resource_audiences
            .iter()
            .any(|aud| aud == JwtAudience::Ui.as_str())
        {
            errors.push(
                "security.allowed_resource_audiences must not include `ui` — a resource token \
                 must never carry the UI-session audience. Remove it from the profile YAML and \
                 restart."
                    .to_owned(),
            );
        }

        for required in GATEWAY_REQUIRED_RESOURCE_AUDIENCES {
            if !self
                .security
                .allowed_resource_audiences
                .iter()
                .any(|allowed| allowed == required)
            {
                errors.push(format!(
                    "security.allowed_resource_audiences must include \"{required}\" — the \
                     gateway issues tokens bound to audience=\"{required}\" for internal protocol \
                     scopes (hook:govern, hook:track). Add it to the profile YAML and restart."
                ));
            }
        }
    }

    pub(crate) fn validate_database_pool(&self, errors: &mut Vec<String>) {
        if let Some(budget) = self.database.connection_budget
            && !(1..=10_000).contains(&budget)
        {
            errors.push(format!(
                "database.connection_budget must be between 1 and 10000 (got {budget})"
            ));
        }
        let Some(pool) = self.database.pool.as_ref() else {
            return;
        };
        if let Some(max) = pool.max_connections
            && !(1..=500).contains(&max)
        {
            errors.push(format!(
                "database.pool.max_connections must be between 1 and 500 (got {max})"
            ));
        }
        if let Some(by_role) = pool.max_connections_by_role.as_ref() {
            for (role, max) in by_role.entries() {
                if let Some(max) = max
                    && !(1..=500).contains(&max)
                {
                    errors.push(format!(
                        "database.pool.max_connections_by_role.{role} must be between 1 and 500 \
                         (got {max})"
                    ));
                }
            }
        }
        if let Some(max) = pool.session_max_connections
            && !(1..=500).contains(&max)
        {
            errors.push(format!(
                "database.pool.session_max_connections must be between 1 and 500 (got {max})"
            ));
        }
        if pool.acquire_timeout_secs == Some(0) {
            errors.push("database.pool.acquire_timeout_secs must be greater than 0".to_owned());
        }
        if let Some(capacity) = pool.statement_cache_capacity
            && capacity > 1000
        {
            errors.push(format!(
                "database.pool.statement_cache_capacity must be between 0 and 1000 (got {capacity})"
            ));
        }
    }

    pub(crate) fn validate_governance(&self, errors: &mut Vec<String>, is_cloud: bool) {
        let cap = self.payload_cap_bytes();
        if cap < AuditConfig::MIN_PAYLOAD_CAP_BYTES {
            errors.push(format!(
                "governance.audit.payload_cap_bytes must be at least {} (got {cap}) — below \
                 that every ordinary request is stored as digest + excerpt only.",
                AuditConfig::MIN_PAYLOAD_CAP_BYTES
            ));
        }
        let quota = self.quota_config();
        for (field, shards) in [
            ("shared_subject_shards", quota.shared_subject_shards),
            ("principal_subject_shards", quota.principal_subject_shards),
        ] {
            if !(1..=QuotaConfig::MAX_SHARDS).contains(&shards) {
                errors.push(format!(
                    "governance.quota.{field} must be between 1 and {} (got {shards})",
                    QuotaConfig::MAX_SHARDS
                ));
            }
        }
        if !is_cloud {
            return;
        }

        let Some(authz) = self.governance.as_ref().and_then(|g| g.authz.as_ref()) else {
            errors.push(
                "governance.authz is required for cloud profiles — without it the gateway boots \
                 with DenyAllHook and denies every request. Add a governance.authz.hook block \
                 (mode: webhook for production) to the profile YAML."
                    .to_owned(),
            );
            return;
        };

        match authz.hook.mode {
            AuthzMode::Webhook if authz.hook.url.as_deref().unwrap_or_default().is_empty() => {
                errors.push(
                    "governance.authz.hook.url is required when mode is webhook — the gateway \
                     POSTs every request to it."
                        .to_owned(),
                );
            },
            AuthzMode::Unrestricted
                if authz.hook.acknowledgement.as_deref() != Some(UNRESTRICTED_ACKNOWLEDGEMENT) =>
            {
                errors.push(format!(
                    "governance.authz.hook.mode=unrestricted requires acknowledgement to equal \
                     \"{UNRESTRICTED_ACKNOWLEDGEMENT}\" — it disables all authorization."
                ));
            },
            _ => {},
        }
    }

    pub(crate) fn validate_external_url_is_reachable(
        &self,
        errors: &mut Vec<String>,
        is_cloud: bool,
    ) {
        if !is_cloud {
            return;
        }
        let Ok(url) = url::Url::parse(&self.server.api_external_url) else {
            return;
        };
        let Some(host) = url.host_str() else {
            return;
        };
        if Self::is_loopback_host(host) {
            errors.push(format!(
                "server.api_external_url must be the address clients dial, not loopback (got: \
                 {}) — a cloud deployment advertises this URL in OAuth token endpoints, MCP \
                 server URLs, and agent cards, so every remote client would resolve it to \
                 itself.",
                self.server.api_external_url
            ));
        }
    }

    fn is_loopback_host(host: &str) -> bool {
        let bare = host.trim_start_matches('[').trim_end_matches(']');
        bare.eq_ignore_ascii_case("localhost")
            || bare
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
    }
}
