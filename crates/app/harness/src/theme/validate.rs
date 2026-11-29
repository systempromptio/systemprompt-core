//! The contrast pair table checked against both schemes of a resolved theme.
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

use super::color::{AA_LARGE, AA_TEXT, contrast_ratio};
use super::error::SchemeName;
use super::resolve::{ResolvedColor, ResolvedTheme};
use super::roles::{
    AccentRole, BorderRole, ControlRole, DiffRole, IconRole, Role, Scheme, SelectionRole,
    StatusRole, SurfaceRole, SyntaxRole, TextRole, Tone,
};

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

const TEXT_GROUNDS: [SurfaceRole; 6] = [
    SurfaceRole::App,
    SurfaceRole::Panel,
    SurfaceRole::Raised,
    SurfaceRole::Sunken,
    SurfaceRole::Hover,
    SurfaceRole::Selected,
];
const FRAME_GROUNDS: [SurfaceRole; 4] = [
    SurfaceRole::App,
    SurfaceRole::Panel,
    SurfaceRole::Raised,
    SurfaceRole::Sunken,
];
const BODY_TEXT: [TextRole; 3] = [TextRole::Primary, TextRole::Secondary, TextRole::Muted];
const CODE_GROUNDS: [Role; 4] = [
    Role::Surface(SurfaceRole::Sunken),
    Role::Surface(SurfaceRole::Raised),
    Role::Diff(DiffRole::AddedBg),
    Role::Diff(DiffRole::RemovedBg),
];

#[must_use]
pub fn contrast_pairs() -> Vec<ContrastPair> {
    let mut pairs = Vec::new();
    let mut add = |fg: Role, bg: Role, kind: PairKind| pairs.push(ContrastPair { fg, bg, kind });
    let text_levels = [
        TextRole::Primary,
        TextRole::Secondary,
        TextRole::Muted,
        TextRole::Accent,
    ];
    for ground in TEXT_GROUNDS {
        for level in text_levels {
            add(Role::Text(level), Role::Surface(ground), PairKind::Text);
        }
    }
    for tone in Tone::ALL {
        let status = |role| Role::Status(*tone, role);
        add(
            status(StatusRole::Fg),
            status(StatusRole::Bg),
            PairKind::Text,
        );
        add(
            status(StatusRole::OnSolid),
            status(StatusRole::Solid),
            PairKind::Text,
        );
        for ground in TEXT_GROUNDS {
            add(
                status(StatusRole::Fg),
                Role::Surface(ground),
                PairKind::Text,
            );
        }
    }
    add(
        Role::Text(TextRole::Accent),
        Role::Accent(AccentRole::Subtle),
        PairKind::Text,
    );
    for fill in [AccentRole::Base, AccentRole::Hover, AccentRole::Active] {
        add(
            Role::Text(TextRole::OnAccent),
            Role::Accent(fill),
            PairKind::Text,
        );
    }
    for ground in FRAME_GROUNDS {
        let ground = Role::Surface(ground);
        add(Role::Border(BorderRole::Focus), ground, PairKind::Focus);
        add(Role::Border(BorderRole::Strong), ground, PairKind::Border);
        add(Role::Control(ControlRole::Border), ground, PairKind::Border);
        add(
            Role::Control(ControlRole::Checked),
            ground,
            PairKind::Border,
        );
        for icon in [
            IconRole::Primary,
            IconRole::Secondary,
            IconRole::Muted,
            IconRole::Accent,
        ] {
            add(Role::Icon(icon), ground, PairKind::Icon);
        }
    }
    add(
        Role::Icon(IconRole::OnAccent),
        Role::Accent(AccentRole::Base),
        PairKind::Icon,
    );
    let field = Role::Control(ControlRole::Background);
    add(
        Role::Control(ControlRole::Foreground),
        field,
        PairKind::Text,
    );
    add(
        Role::Control(ControlRole::Placeholder),
        field,
        PairKind::Text,
    );
    add(
        Role::Control(ControlRole::OnChecked),
        Role::Control(ControlRole::Checked),
        PairKind::Icon,
    );
    for syntax in SyntaxRole::ALL {
        for ground in CODE_GROUNDS {
            add(Role::Syntax(*syntax), ground, PairKind::Text);
        }
    }
    for ground in [DiffRole::AddedBg, DiffRole::RemovedBg, DiffRole::HunkBg] {
        for level in BODY_TEXT {
            add(Role::Text(level), Role::Diff(ground), PairKind::Text);
        }
    }
    add(
        Role::Diff(DiffRole::AddedFg),
        Role::Diff(DiffRole::AddedBg),
        PairKind::Text,
    );
    add(
        Role::Diff(DiffRole::RemovedFg),
        Role::Diff(DiffRole::RemovedBg),
        PairKind::Text,
    );
    add(
        Role::Text(TextRole::Primary),
        Role::Selection(SelectionRole::Background),
        PairKind::Text,
    );
    pairs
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
