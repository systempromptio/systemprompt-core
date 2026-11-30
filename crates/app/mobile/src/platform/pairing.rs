//! What a camera scan of a pairing code hands the app, read into the code
//! the sign-in redeems.
//!
//! The web admin and the desktop harness show the device-link exchange code
//! as a QR code holding the bare code. A QR code holding an instance address
//! with the code in its `code` query parameter is read too, and also names
//! the instance. Anything else the camera sees (another QR code, a partial
//! read) is no pairing code: the scanner keeps scanning, and nothing is
//! sent. The app hands the code to `SignIn::pairing_code`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use url::Url;

const SHORTEST: usize = 8;
const LONGEST: usize = 256;

/// A pairing code read from a scan, and the instance origin the scan named,
/// if it named one.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PairingScan {
    pub code: String,
    pub instance: Option<String>,
}

fn is_code(text: &str) -> bool {
    (SHORTEST..=LONGEST).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn from_address(url: &Url) -> Option<PairingScan> {
    if !matches!(url.scheme(), "https" | "http") || url.host_str().is_none() {
        return None;
    }
    let mut codes = url
        .query_pairs()
        .filter(|(name, _)| name == "code")
        .map(|(_, value)| value.into_owned());
    let code = codes.next().filter(|code| is_code(code))?;
    if codes.next().is_some() {
        return None;
    }
    Some(PairingScan {
        code,
        instance: Some(url.origin().ascii_serialization()),
    })
}

#[must_use]
#[uniffi::export]
pub fn read_pairing_scan(scanned: &str) -> Option<PairingScan> {
    let scanned = scanned.trim();
    if is_code(scanned) {
        return Some(PairingScan {
            code: scanned.to_owned(),
            instance: None,
        });
    }
    Url::parse(scanned).ok().as_ref().and_then(from_address)
}
