//! Analytics vocabularies persisted on `user_sessions`, the pure bot
//! user-agent and IP-range matchers both the request edge and session
//! analytics classify with, and the [`TimeBucket`] report series width.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod behavioral_bot;
pub mod bot_keywords;
pub mod session_bot_reason;
pub mod time_bucket;
pub mod traffic_class;

pub use behavioral_bot::BehavioralBotReason;
pub use session_bot_reason::{
    BotReasonSlug, MemberBotReason, MemberBotReasonError, SessionBotReason,
};
pub use time_bucket::TimeBucket;
pub use traffic_class::TrafficClass;
