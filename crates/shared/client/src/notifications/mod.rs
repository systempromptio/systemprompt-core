//! Notifications: the feed, marking read and seen, and the calling
//! device's push token.
//!
//! The push-token routes act on the device the client names with
//! [`PhoneClient::with_device_fingerprint`]; a device holds one live token,
//! so registering again is how a changed token is refreshed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_models::ApiPaths;
use systemprompt_models::notifications::feed::SeenAnswer;
use systemprompt_models::notifications::{
    FeedQuery, MarkRead, MarkReadOutcome, MarkSeen, NotificationPage, PushTokenRegistration,
    PushTokenRevocation, RegisterPushTokenRequest,
};

use crate::phone::{PhoneClient, PhoneResult};

impl PhoneClient {
    /// One page of the caller's notifications, newest first, with the
    /// unread count.
    pub async fn notification_feed(&self, query: &FeedQuery) -> PhoneResult<NotificationPage> {
        let url = self.url(ApiPaths::NOTIFICATIONS, &[])?;
        self.call(self.request(Method::GET, url).query(query)).await
    }

    /// Marks the named notifications read, or all of them; answers the ids
    /// it changed and the unread count after.
    pub async fn mark_notifications_read(
        &self,
        request: &MarkRead,
    ) -> PhoneResult<MarkReadOutcome> {
        let url = self.url(ApiPaths::BRIDGE_NOTIFICATIONS_READ, &[])?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    /// Records the named notifications as seen; answers how many were
    /// newly recorded.
    pub async fn mark_notifications_seen(&self, request: &MarkSeen) -> PhoneResult<SeenAnswer> {
        let url = self.url(ApiPaths::NOTIFICATIONS_SEEN, &[])?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    /// Registers the calling device's push token, or replaces the one it
    /// held. The reply names the device record; the token is not echoed.
    pub async fn register_push_token(
        &self,
        request: &RegisterPushTokenRequest,
    ) -> PhoneResult<PushTokenRegistration> {
        let url = self.url(ApiPaths::NOTIFICATIONS_PUSH_TOKEN, &[])?;
        self.call(self.device_request(Method::PUT, url).json(request))
            .await
    }

    /// Revokes the calling device's push token; `revoked` is false when it
    /// held none.
    pub async fn revoke_push_token(&self) -> PhoneResult<PushTokenRevocation> {
        let url = self.url(ApiPaths::NOTIFICATIONS_PUSH_TOKEN, &[])?;
        self.call(self.device_request(Method::DELETE, url)).await
    }
}
