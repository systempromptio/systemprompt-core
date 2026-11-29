//! What a theme declaration can fail on when it is resolved, and where.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use crate::decl::{ElevationLevel, SpringName};
use crate::names::{CssVar, RampName};
use crate::roles::Role;

/// Which scheme of a theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SchemeName {
    Light,
    Dark,
}

impl fmt::Display for SchemeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Light => "light",
            Self::Dark => "dark",
        })
    }
}

/// Where in a declaration a resolve error was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Role(SchemeName, Role),
    Css(CssVar),
    Elevation(ElevationLevel),
    Spring(SpringName),
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Role(scheme, role) => write!(f, "{scheme} {role}"),
            Self::Css(name) => write!(f, "css {name}"),
            Self::Elevation(level) => write!(f, "elevation {level}"),
            Self::Spring(name) => write!(f, "motion spring {name}"),
        }
    }
}

/// The number a range check refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Lightness,
    Chroma,
    Hue,
    Alpha,
    Ratio,
    Duration,
    Bounce,
}

/// Why a declaration does not resolve.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ResolveError {
    #[error("theme schema {found} is not supported; this build reads {supported}")]
    UnsupportedSchema { found: u32, supported: u32 },
    #[error("{scheme}: role reference cycle {}", join(.path))]
    Cycle { scheme: SchemeName, path: Vec<Role> },
    #[error("{at}: no ramp named {ramp}")]
    UnknownRamp { at: Origin, ramp: RampName },
    #[error("{at}: ramp {ramp} has no step {step}")]
    UnknownStep {
        at: Origin,
        ramp: RampName,
        step: u16,
    },
    #[error("{at}: a mix operand is translucent")]
    TranslucentMix { at: Origin },
    #[error("{at}: {field:?} {value} is out of range")]
    OutOfRange {
        at: Origin,
        field: Field,
        value: f64,
    },
}

fn join(path: &[Role]) -> String {
    path.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" -> ")
}
