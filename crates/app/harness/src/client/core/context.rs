//! [`ClientContext`]: what every feature machine of one signed-in session
//! is built from.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_client::{PhoneClient, PhoneError, StreamPolicy};
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::bridge::manifest::PhoneFeature;
use tokio::sync::watch;

use crate::client::core::admission::{Admission, NotAdmitted};
use crate::client::core::clock::Clock;
use crate::client::core::fault::Fault;
use crate::client::core::lifecycle::Lifecycle;

/// The signed-in client, the admitted features, the clock, the lifecycle,
/// the stream reconnect policy and the instance's attachment limits.
///
/// Cheap
/// to clone. A refused credential seen by any machine is reported here
/// once and observed by the session, which signs out. Once the session
/// ends it revokes the context: every machine built from it refuses its
/// actions with `Fault::CredentialRefused` and every stream it follows ends.
#[derive(Debug, Clone)]
pub struct ClientContext {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    phone: PhoneClient,
    admission: Admission,
    clock: Arc<dyn Clock>,
    lifecycle: Lifecycle,
    stream_policy: StreamPolicy,
    attachment_limits: Option<AttachmentLimits>,
    refused: watch::Sender<bool>,
    revoked: watch::Sender<bool>,
}

impl ClientContext {
    #[must_use]
    #[expect(
        clippy::too_many_arguments,
        reason = "the signed-in client and the five services every machine reads from it are each a distinct input, supplied once by the session"
    )]
    pub fn new(
        phone: PhoneClient,
        admission: Admission,
        clock: Arc<dyn Clock>,
        lifecycle: Lifecycle,
        stream_policy: StreamPolicy,
        attachment_limits: Option<AttachmentLimits>,
    ) -> Self {
        let (refused, _receiver) = watch::channel(false);
        let (revoked, _revocation) = watch::channel(false);
        Self {
            inner: Arc::new(Inner {
                phone,
                admission,
                clock,
                lifecycle,
                stream_policy,
                attachment_limits,
                refused,
                revoked,
            }),
        }
    }

    #[must_use]
    pub fn phone(&self) -> &PhoneClient {
        &self.inner.phone
    }

    #[must_use]
    pub fn admission(&self) -> &Admission {
        &self.inner.admission
    }

    pub fn require(&self, feature: PhoneFeature) -> Result<(), NotAdmitted> {
        self.inner.admission.require(feature)
    }

    #[must_use]
    pub fn now(&self) -> DateTime<Utc> {
        self.inner.clock.now()
    }

    #[must_use]
    pub fn lifecycle(&self) -> &Lifecycle {
        &self.inner.lifecycle
    }

    #[must_use]
    pub fn stream_policy(&self) -> StreamPolicy {
        self.inner.stream_policy
    }

    #[must_use]
    pub fn attachment_limits(&self) -> Option<&AttachmentLimits> {
        self.inner.attachment_limits.as_ref()
    }

    pub fn fault(&self, error: &PhoneError) -> Fault {
        if self.is_revoked() {
            return Fault::CredentialRefused;
        }
        let fault = Fault::from(error);
        if fault == Fault::CredentialRefused {
            self.inner.refused.send_replace(true);
        }
        fault
    }

    #[must_use]
    pub fn refusals(&self) -> watch::Receiver<bool> {
        self.inner.refused.subscribe()
    }

    pub fn revoke(&self) {
        self.inner.revoked.send_replace(true);
    }

    #[must_use]
    pub fn is_revoked(&self) -> bool {
        *self.inner.revoked.borrow()
    }

    #[must_use]
    pub fn revocation(&self) -> watch::Receiver<bool> {
        self.inner.revoked.subscribe()
    }
}
