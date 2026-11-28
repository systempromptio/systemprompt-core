//! The server's typed identifiers as they cross the boundary: each is its own
//! type in Rust and travels as its text, validated again when the app hands
//! one back.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{CallId, ContextId, UserId};

uniffi::custom_type!(UserId, String, {
    remote,
    try_lift: |text| Ok(UserId::try_new(text)?),
    lower: |id| id.as_str().to_owned(),
});

uniffi::custom_type!(ContextId, String, {
    remote,
    try_lift: |text| Ok(ContextId::try_new(text)?),
    lower: |id| id.as_str().to_owned(),
});

uniffi::custom_type!(CallId, String, {
    remote,
    try_lift: |text| Ok(CallId::try_new(text)?),
    lower: |id| id.as_str().to_owned(),
});
