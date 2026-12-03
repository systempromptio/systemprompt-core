//! The change hint: how another member tells a person's connected desktops
//! that something of theirs changed on the server.
//!
//! A writer calls [`crate::repository::publish_hint`] after its transaction
//! commits. That is a Postgres `NOTIFY` on [`HINT_CHANNEL`], so the writer
//! needs no handle on the relay's process and the hint reaches whichever
//! process holds the desktops' sockets. The listener
//! ([`crate::repository::listen_hints`]) hands each payload to [`deliver`],
//! which writes the control frame `{"t":"<kind>.changed"}` to the person's
//! desktops but the caller's.
//!
//! A hint is advisory. One sent while the listener reconnects, or to a
//! desktop that is offline or whose queue is full, is lost; the desktop
//! polls its feed anyway. The source pushes nothing to phones, so there is
//! no phone wake here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::UserId;

use crate::hub::RelayHub;
use crate::ids::PeerId;

pub const HINT_CHANNEL: &str = "relay_desktop_hints";

/// The `NOTIFY` payload of one change hint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopHint {
    pub user: UserId,
    pub except: Option<PeerId>,
    pub kind: String,
}

pub fn deliver(hub: &RelayHub, payload: &str) -> usize {
    match serde_json::from_str::<DesktopHint>(payload) {
        Ok(hint) => hub.notify_user_desktops(&hint.user, hint.except, &hint.kind),
        Err(error) => {
            tracing::warn!(%error, "relay desktop hint payload is not a hint");
            0
        },
    }
}
