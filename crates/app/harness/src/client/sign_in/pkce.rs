//! The proof key of a browser sign-in: a verifier kept in memory and its
//! S256 challenge, and the state value a redirect must carry back.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

pub(crate) struct Pkce {
    verifier: String,
    pub(crate) state: String,
}

impl Pkce {
    pub(crate) fn generate() -> Self {
        let verifier = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        Self {
            verifier,
            state: uuid::Uuid::new_v4().simple().to_string(),
        }
    }

    pub(crate) fn challenge(&self) -> String {
        URL_SAFE_NO_PAD.encode(Sha256::digest(self.verifier.as_bytes()))
    }
}
