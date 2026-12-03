//! One read of a release channel, as the feed's endpoints ask for it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// One read of a release channel: the channel (`None` is the default) and
/// whether a refresh was asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChannelRead<'a> {
    pub channel: Option<&'a str>,
    pub refresh: bool,
}

impl<'a> ChannelRead<'a> {
    pub const fn cached(channel: Option<&'a str>) -> Self {
        Self {
            channel,
            refresh: false,
        }
    }

    pub const fn fresh(channel: Option<&'a str>) -> Self {
        Self {
            channel,
            refresh: true,
        }
    }
}
