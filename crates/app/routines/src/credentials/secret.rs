//! A secret value, lent to one request and never serialised.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use crate::model::RoutineRun;

pub const REDACTED: &str = "[redacted]";

/// A credential's value; it prints as redacted and has no `Serialize`.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    pub const fn new(value: String) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(REDACTED)
    }
}

pub fn redact_text(text: &str, secrets: &[SecretValue]) -> String {
    let mut redacted = text.to_owned();
    for secret in secrets.iter().filter(|secret| !secret.0.is_empty()) {
        redacted = redacted.replace(&secret.0, REDACTED);
    }
    redacted
}

pub fn redact_run(run: &mut RoutineRun, secrets: &[SecretValue]) {
    run.title = redact_text(&run.title, secrets);
    for field in [&mut run.summary, &mut run.reason].into_iter().flatten() {
        *field = redact_text(field, secrets);
    }
    if let Some(question) = run.question.as_mut() {
        question.text = redact_text(&question.text, secrets);
    }
}
