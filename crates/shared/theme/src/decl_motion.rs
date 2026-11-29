//! Motion in the declaration: springs, loops, and the plain durations,
//! cubic-bezier easings and composite transitions the web names.
//!
//! Springs are the motion every surface shares. The web also names plain
//! durations and curves that are not springs; they are data here so the
//! generated CSS needs no hand-typed value, and a transition is a duration
//! name and an easing name, so it cannot drift from either.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::names::{TokenName, closed_set};

closed_set!(SpringSet, SpringName {
    control => Control, hover => Hover, press => Press, overlay => Overlay,
    disclosure => Disclosure, reflow => Reflow, morph => Morph,
});
closed_set!(LoopSet, LoopName { pulse => Pulse });

/// A spring by perceptual duration in seconds and bounce in (-1, 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpringDecl {
    pub duration: f64,
    pub bounce: f64,
}

/// A repeating motion with its period in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoopDecl {
    pub period: f64,
}

/// The named springs and loops, and the web's plain timing names: durations
/// in milliseconds, easings, and transitions built from the two.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MotionDecl {
    pub springs: SpringSet<SpringDecl>,
    pub loops: LoopSet<LoopDecl>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub durations: BTreeMap<TokenName, f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub easings: BTreeMap<TokenName, Easing>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub transitions: BTreeMap<TokenName, Transition>,
}

/// A CSS easing that is not a spring.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
#[expect(
    variant_size_differences,
    reason = "a one-byte keyword beside a four-number curve; boxing the curve still leaves the keyword under a third of the pointer"
)]
pub enum Easing {
    Keyword(EasingKeyword),
    CubicBezier(CubicBezier),
}

/// The CSS easing keywords.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EasingKeyword {
    Linear,
    Ease,
    EaseIn,
    EaseOut,
    EaseInOut,
}

impl EasingKeyword {
    #[must_use]
    pub const fn css(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Ease => "ease",
            Self::EaseIn => "ease-in",
            Self::EaseOut => "ease-out",
            Self::EaseInOut => "ease-in-out",
        }
    }
}

/// `cubic-bezier(x1, y1, x2, y2)`; both x values lie in [0, 1].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CubicBezier {
    pub cubic_bezier: [f64; 4],
}

/// A transition as a named duration and a named easing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub duration: TokenName,
    pub easing: TokenName,
}
