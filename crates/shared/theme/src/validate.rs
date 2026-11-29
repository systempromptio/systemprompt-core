//! Contrast pairs measured against both schemes of a resolved theme.
//!
//! Each pair is a foreground role measured on a background role with a kind
//! that sets its threshold: body text 4.5:1, large text 3:1, and icons,
//! borders and the focus ring at the 3:1 non-text minimum. A translucent
//! foreground is composited over its background; a translucent background is
//! first composited over the scheme's `surface.app`. Role completeness and
//! reference cycles are settled earlier, by the types and by `resolve`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use crate::color::{AA_LARGE, AA_TEXT, contrast_ratio};
use crate::error::SchemeName;
use crate::pairs::contrast_pairs;
use crate::resolve::{ResolvedColor, ResolvedTheme};
use crate::roles::{Role, Scheme, SurfaceRole};

/// What a contrast pair protects, which sets its threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PairKind {
    Text,
    LargeText,
    Icon,
    Border,
    Focus,
}

impl PairKind {
    #[must_use]
    pub const fn threshold(self) -> f64 {
        match self {
            Self::Text => AA_TEXT,
            Self::LargeText | Self::Icon | Self::Border | Self::Focus => AA_LARGE,
        }
    }
}

/// One row of the contrast table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContrastPair {
    pub fg: Role,
    pub bg: Role,
    pub kind: PairKind,
}

/// A pair that falls short in one scheme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Violation {
    pub scheme: SchemeName,
    pub pair: ContrastPair,
    pub ratio: f64,
    pub threshold: f64,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {} on {} is {:.2}:1, needs {} ({:?})",
            self.scheme, self.pair.fg, self.pair.bg, self.ratio, self.threshold, self.pair.kind
        )
    }
}

#[must_use]
pub fn measure(scheme: &Scheme<ResolvedColor>, pair: ContrastPair) -> f64 {
    let base = scheme.get(Role::Surface(SurfaceRole::App)).srgb;
    let ground = scheme.get(pair.bg).srgb;
    let ground = if ground.is_opaque() {
        ground
    } else {
        ground.over(base)
    };
    contrast_ratio(scheme.get(pair.fg).srgb, ground)
}

#[must_use]
pub fn validate(theme: &ResolvedTheme) -> Vec<Violation> {
    let pairs = contrast_pairs();
    [SchemeName::Light, SchemeName::Dark]
        .into_iter()
        .flat_map(|name| {
            let scheme = theme.scheme(name);
            pairs.iter().filter_map(move |pair| {
                let ratio = measure(scheme, *pair);
                let threshold = pair.kind.threshold();
                (ratio < threshold).then_some(Violation {
                    scheme: name,
                    pair: *pair,
                    ratio,
                    threshold,
                })
            })
        })
        .collect()
}
