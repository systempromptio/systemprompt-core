//! The system sheets sign-in opens, implemented by the app: the browser (a
//! custom tab or an authentication session) and the passkey sheet.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::sign_in::state::PasskeyRequest;

/// Opens the instance's sign-in page in the platform's browser sheet. The
/// sheet returns to the app's redirect address, which the app passes to
/// `SignIn::browser_redirect`; closing it without a redirect is
/// `SignIn::back`. Called from a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait BrowserLauncher: Send + Sync {
    fn open(&self, url: String);
}

/// Presents the platform's passkey sheet for a ceremony request. The app
/// passes the sheet's assertion to `SignIn::passkey_answered`, or calls
/// `SignIn::back` when the user dismisses it. Called from a runtime worker
/// thread.
#[uniffi::export(with_foreign)]
pub trait PasskeyProvider: Send + Sync {
    fn present(&self, request: PasskeyRequest);
}
