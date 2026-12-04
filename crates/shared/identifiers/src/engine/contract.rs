//! The keys of the device composition's open contribution points: a
//! destination a notification or link opens, a settings section, the kind of
//! executor a run starts on, a call a client makes to the instance, and the
//! wire protocol a model is served on.
//!
//! Each is 1 to 48 characters of `a-z`, `0-9` and `-`, starting with a
//! letter; a [`ModelProtocolId`] also admits `_`, the separator of the
//! protocol names already stored in settings (`messages`,
//! `chat_completions`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::host::validate_slug;

crate::define_id!(DestinationKey, checked, |value| {
    validate_slug("DestinationKey", value, b"-")
});

crate::define_id!(SettingsSectionId, checked, |value| {
    validate_slug("SettingsSectionId", value, b"-")
});

crate::define_id!(RunExecutorKind, checked, |value| {
    validate_slug("RunExecutorKind", value, b"-")
});

crate::define_id!(ClientCallId, checked, |value| {
    validate_slug("ClientCallId", value, b"-")
});

crate::define_id!(ModelProtocolId, checked, |value| {
    validate_slug("ModelProtocolId", value, b"-_")
});
