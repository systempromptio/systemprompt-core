//! The credentials a routine may name: typed references, grant states and
//! redaction.
//!
//! A routine names a credential, never holds it. A secret value lives only in
//! [`SecretValue`], which has no `Serialize`, so it cannot reach a routine,
//! a run or a log; text that may echo one goes through [`redact_text`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod grant;
mod refs;
mod rules;
mod secret;

pub use grant::{CredentialGrant, grant_of, grants_of};
pub use refs::{CredentialRef, CredentialUse, ServerOption, credential_refs};
pub use rules::{
    CredentialField, CredentialName, CredentialProblem, LONGEST, MANAGED_NAME, MANAGED_TYPE,
    SHORTEST, credential_problems, lookup_of,
};
pub use secret::{REDACTED, SecretValue, redact_run, redact_text};
