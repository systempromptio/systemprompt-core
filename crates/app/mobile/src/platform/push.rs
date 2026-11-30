//! The APNs device token as the instance's push routes take it.
//!
//! iOS hands the app its device token as raw bytes; the instance keeps and
//! sends to it as lowercase hexadecimal, the form Apple's push service
//! addresses a device by. The app passes the bytes here and registers the
//! text with `Inbox::register_push_token`, which refuses an empty or
//! overlong token before anything is sent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[must_use]
#[uniffi::export]
pub fn apns_device_token(token: Vec<u8>) -> String {
    let mut text = String::with_capacity(token.len() * 2);
    for byte in token {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}
