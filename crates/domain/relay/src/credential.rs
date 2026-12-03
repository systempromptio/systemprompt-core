//! Bearer secrets the relay issues: device credentials, pairing tokens and
//! the secrets of the mobile sign-in.
//!
//! Each is a prefix plus 32 random bytes in unpadded base64url, and the relay
//! keeps only its SHA-256, so a database dump opens nothing. A device
//! credential (`sprd1_`) opens the device socket; a pairing token
//! (`sprp1_`) is redeemed once for a device credential; a mobile credential
//! (`sprm1_`) opens the device socket and refreshes the phone's token, from
//! a one-time code (`spra1_`) that an approved consent request (`sprq1_`)
//! yields. None carries an identity, a name or an email.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

pub const CREDENTIAL_PREFIX: &str = "sprd1_";
pub const PAIRING_PREFIX: &str = "sprp1_";
pub const MOBILE_PREFIX: &str = "sprm1_";
pub const CODE_PREFIX: &str = "spra1_";
pub const REQUEST_PREFIX: &str = "sprq1_";
const SECRET_LEN: usize = 32;
const ENCODED_LEN: usize = 43;

fn mint(prefix: &str) -> (String, CredentialHash) {
    let secret: [u8; SECRET_LEN] = rand::random();
    let token = format!("{prefix}{}", URL_SAFE_NO_PAD.encode(secret));
    let hash = CredentialHash::of(&token);
    (token, hash)
}

fn presented(prefix: &str, token: &str) -> Option<CredentialHash> {
    let encoded = token.strip_prefix(prefix)?;
    let shaped = encoded.len() == ENCODED_LEN
        && encoded
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    shaped.then(|| CredentialHash::of(token))
}

macro_rules! secret {
    ($(#[$doc:meta])* $name:ident, $prefix:expr) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq)]
        pub struct $name(String);

        impl $name {
            #[must_use]
            pub fn mint() -> (Self, CredentialHash) {
                let (token, hash) = mint($prefix);
                (Self(token), hash)
            }

            #[must_use]
            pub fn expose(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!(stringify!($name), "(<redacted>)"))
            }
        }
    };
}

secret!(
    DeviceCredential,
    CREDENTIAL_PREFIX
);
secret!(
    PairingToken,
    PAIRING_PREFIX
);
secret!(
    MobileCredential,
    MOBILE_PREFIX
);
secret!(
    AuthorizationCode,
    CODE_PREFIX
);
secret!(
    ConsentRequest,
    REQUEST_PREFIX
);

/// The SHA-256 of a relay secret, as lowercase hex.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CredentialHash(String);

impl CredentialHash {
    fn of(token: &str) -> Self {
        Self(hex::encode(Sha256::digest(token.as_bytes())))
    }

    #[must_use]
    pub fn of_presented(token: &str) -> Option<Self> {
        presented(CREDENTIAL_PREFIX, token)
    }

    #[must_use]
    pub fn of_pairing_token(token: &str) -> Option<Self> {
        presented(PAIRING_PREFIX, token)
    }

    #[must_use]
    pub fn of_mobile_credential(token: &str) -> Option<Self> {
        presented(MOBILE_PREFIX, token)
    }

    #[must_use]
    pub fn of_code(token: &str) -> Option<Self> {
        presented(CODE_PREFIX, token)
    }

    #[must_use]
    pub fn of_consent_request(token: &str) -> Option<Self> {
        presented(REQUEST_PREFIX, token)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub const fn from_stored(hex: String) -> Self {
        Self(hex)
    }
}
