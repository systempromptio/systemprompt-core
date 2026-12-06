//! The proof key of a person's UI session: a verifier kept in memory for one
//! sign-in and its S256 challenge, which the device-link page carries to the
//! instance. Only the holder of the verifier turns the link's `ui_code` into
//! a UI session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::protocol::UiCode;

/// The PKCE pair of one person sign-in: the verifier, kept in memory and
/// zeroised, and the S256 challenge the device-link page carries.
pub struct PersonPkce {
    verifier: Zeroizing<String>,
    challenge: String,
}

pub(crate) struct PersonGrant {
    pub(crate) code: UiCode,
    pub(crate) verifier: Zeroizing<String>,
}

impl PersonPkce {
    #[must_use]
    pub fn generate() -> Self {
        let verifier = Zeroizing::new(format!(
            "{}{}",
            Uuid::new_v4().simple(),
            Uuid::new_v4().simple()
        ));
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        Self {
            verifier,
            challenge,
        }
    }

    #[must_use]
    pub fn challenge(&self) -> &str {
        &self.challenge
    }

    pub(crate) fn grant(self, code: UiCode) -> PersonGrant {
        PersonGrant {
            code,
            verifier: self.verifier,
        }
    }
}

impl fmt::Debug for PersonPkce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersonPkce")
            .field("challenge", &self.challenge)
            .finish_non_exhaustive()
    }
}
