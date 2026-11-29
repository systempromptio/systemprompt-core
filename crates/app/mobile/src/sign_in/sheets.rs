//! The system sheet sign-in opens, implemented by the app: the browser (a
//! custom tab or an authentication session).
//!
//! There is no passkey sheet here: the sign-in machine offers the passkey
//! path only with an instance-side passkey ceremony, which no instance
//! serves yet, so `SignInSnapshot::passkey_offered` is false and the app
//! shows no passkey button.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// Opens the instance's sign-in page in the platform's browser sheet. The
/// sheet returns to the app's redirect address, which the app passes to
/// `SignIn::browser_redirect`; closing it without a redirect is
/// `SignIn::back`. Called from a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait BrowserLauncher: Send + Sync {
    fn open(&self, url: String);
}
