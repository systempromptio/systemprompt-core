//! What every client state machine shares.
//!
//! The state cell and its change
//! channel, the domain phases, the typed fault, the injected clock, the
//! foreground and background lifecycle, the context a signed-in machine is
//! built from, the instance access a member's own client is built from,
//! feature admission, and the session-stream follower.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod access;
mod admission;
mod clock;
mod context;
mod fault;
#[cfg(any(feature = "client-chat", feature = "client-runs"))]
mod follow;
mod lifecycle;
mod machine;
mod observed;

pub use access::{InstanceAccess, InstanceAccessError};
pub use admission::{Admission, NotAdmitted, ProductFeature, admit, compiled_features};
pub use clock::{Clock, ManualClock, SystemClock};
pub use context::ClientContext;
pub use fault::Fault;
#[cfg(any(feature = "client-chat", feature = "client-runs"))]
pub use follow::{FollowUpdate, StreamEnd, StreamPhase};
#[cfg(any(feature = "client-chat", feature = "client-runs"))]
pub(crate) use follow::{Follower, follow};
pub use lifecycle::{Lifecycle, Presence};
pub use machine::{Phase, StateCell, Subscription};
pub use observed::ObservedEvent;
pub use systemprompt_models::bridge::manifest::phone_features as features;
