//! A device-link key always carries an expiry: the configured
//! `security.api_keys` ceiling, or the default device lifetime without one.

use systemprompt_identity_entry::http::bridge::device_link::{
    DEFAULT_DEVICE_KEY_DAYS, device_key_expiry,
};

#[test]
fn the_configured_ceiling_sets_the_device_key_expiry() {
    let short = device_key_expiry(Some(1));
    let long = device_key_expiry(Some(30));
    assert_eq!((long - short).num_days(), 29);
}

#[test]
fn no_ceiling_falls_back_to_the_default_device_lifetime() {
    let configured = device_key_expiry(Some(DEFAULT_DEVICE_KEY_DAYS));
    let unset = device_key_expiry(None);
    assert_eq!((unset - configured).num_days(), 0);
    assert!(unset >= configured);
}
