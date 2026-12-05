//! [`NotificationsSlot`]: the notification pipeline's contribution point.
//!
//! A member contributes a router, channel, publish policy or resource
//! visibility with `c.slot::<NotificationsSlot>()` and the matching builder
//! method; each method stores a factory and runs nothing.
//! Admission drops a disabled member's builder before any factory runs, and
//! the kernel then builds the slot once: every factory is called against the
//! resolved state, in composition order, and the result is the
//! [`NotificationSeams`] value the kernel inserts as
//! `Arc<NotificationSeams>`. The `notifications` member always opens the
//! slot, so the built seams are present exactly when that member is admitted.
//!
//! The audience resolvers are not a notifications seam: the build reads the
//! one [`AudienceResolvers`](systemprompt_extension::AudienceResolvers) set
//! the kernel built from every admitted member's
//! `Contributions::audience_resolver` (core user-role resolver last), the
//! same set brain recall reads, and refuses to build without it. After the
//! contributed seams the build appends the core defaults (the default
//! router, the core visibility seams of the built
//! [`VisibilitySeams`](systemprompt_extension::VisibilitySeams), the AG-UI
//! channel and the default publish policy), so a contributed router, channel
//! or policy is consulted first, and binds the service and outbox consumer
//! assembled over the finished seams. A contributed resource visibility
//! answers, after the core visibility seams, for its member's own subject
//! kinds as it reports them at the build: one that names a kind another
//! visibility answers refuses the build. A factory that fails, or reads a
//! value nothing provides, refuses the build: a seam is never silently left
//! out.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_extension::{
    Factory, NotificationAudienceResolver, NotificationChannel, NotificationRouter, PublishPolicy,
    Resolved, ResourceVisibility, Slot, SlotEntry, SlotError, SlotOrder, build_factories,
};

const SLOT: &str = "notifications";

type Factories<T> = Vec<Box<dyn Factory<Arc<T>>>>;

/// The notification pipeline's contribution point, owned by the
/// `notifications` capability.
#[derive(Debug, Clone, Copy)]
pub struct NotificationsSlot;

/// One member's notification seams, stored until the slot is built.
#[derive(Default)]
pub struct NotificationsSlotBuilder {
    routers: Factories<dyn NotificationRouter>,
    channels: Factories<dyn NotificationChannel>,
    publish_policies: Factories<dyn PublishPolicy>,
    visibilities: Factories<dyn ResourceVisibility>,
}

impl NotificationsSlotBuilder {
    pub fn router<F: Factory<Arc<dyn NotificationRouter>>>(&mut self, f: F) -> &mut Self {
        self.routers.push(Box::new(f));
        self
    }

    pub fn channel<F: Factory<Arc<dyn NotificationChannel>>>(&mut self, f: F) -> &mut Self {
        self.channels.push(Box::new(f));
        self
    }

    pub fn publish_policy<F: Factory<Arc<dyn PublishPolicy>>>(&mut self, f: F) -> &mut Self {
        self.publish_policies.push(Box::new(f));
        self
    }

    pub fn resource_visibility<F: Factory<Arc<dyn ResourceVisibility>>>(
        &mut self,
        f: F,
    ) -> &mut Self {
        self.visibilities.push(Box::new(f));
        self
    }
}

impl fmt::Debug for NotificationsSlotBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NotificationsSlotBuilder")
            .field("routers", &self.routers.len())
            .field("channels", &self.channels.len())
            .field("publish_policies", &self.publish_policies.len())
            .field("visibilities", &self.visibilities.len())
            .finish()
    }
}

/// The built notification seams, in composition order.
#[derive(Clone, Default)]
pub struct NotificationSeams {
    pub routers: Vec<Arc<dyn NotificationRouter>>,
    pub channels: Vec<Arc<dyn NotificationChannel>>,
    pub audiences: Vec<Arc<dyn NotificationAudienceResolver>>,
    pub publish_policies: Vec<Arc<dyn PublishPolicy>>,
    pub visibilities: Vec<Arc<dyn ResourceVisibility>>,
}

impl fmt::Debug for NotificationSeams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NotificationSeams")
            .field("routers", &self.routers.len())
            .field("channels", &self.channels.len())
            .field("audiences", &self.audiences.len())
            .field("publish_policies", &self.publish_policies.len())
            .field("visibilities", &self.visibilities.len())
            .finish()
    }
}

impl Slot for NotificationsSlot {
    type Builder = NotificationsSlotBuilder;
    type Built = crate::service::NotificationsServiceSlot;
    const ORDER: SlotOrder = SlotOrder::Composition;

    fn build(
        entries: Vec<SlotEntry<Self::Builder>>,
        r: &Resolved<'_>,
    ) -> Result<Self::Built, SlotError> {
        let mut seams = NotificationSeams::default();
        let mut visibilities = Vec::new();
        for entry in entries {
            let scope = entry.scope();
            let builder = entry.builder;
            seams
                .routers
                .extend(build_factories(SLOT, &scope, &builder.routers, r)?);
            seams
                .channels
                .extend(build_factories(SLOT, &scope, &builder.channels, r)?);
            seams.publish_policies.extend(build_factories(
                SLOT,
                &scope,
                &builder.publish_policies,
                r,
            )?);
            visibilities.extend(
                build_factories(SLOT, &scope, &builder.visibilities, r)?
                    .into_iter()
                    .map(|seam| (entry.owner.clone(), seam)),
            );
        }
        crate::assembly::append_core_defaults(&mut seams, visibilities, r)?;
        crate::assembly::bind_service(seams, r)
    }
}
