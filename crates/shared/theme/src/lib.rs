//! `systemprompt-theme`: theme data and the pure functions over it, free of
//! any window toolkit.
//!
//! A brand's theme is one [`ThemeDecl`], read from JSON and authored in
//! OKLCH. [`resolve`] follows its references and converts every colour to
//! sRGB, [`validate`] checks the contrast pair table in both schemes,
//! [`spring_css_linear`] bakes a motion spring into a CSS easing, and
//! [`digest`] names the declaration so every generated artefact can report
//! the same value. [`theme_schema`] is the JSON schema theme files are
//! written against. The crate depends on no other workspace crate and has no
//! features, so a generator links it and nothing else.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod color;
mod decl;
mod digest;
mod error;
mod names;
mod pairs;
mod resolve;
mod roles;
mod spring;
mod validate;

pub use color::{AA_LARGE, AA_TEXT, Oklch, Rgba, contrast_ratio};
pub use decl::{
    ColorValue, ControlScale, ControlSize, Corners, CssTarget, ElevationLevel, ElevationScale,
    FontFamilies, FontRole, GlyphScale, GlyphStep, GlyphsDecl, LeadingScale, LeadingStep, Literal,
    LoopDecl, LoopName, LoopSet, MetricsDecl, Mix, MotionDecl, RadiusScale, RadiusStep, Ramp,
    RampRef, RampStep, RampTarget, RoleRef, Schemes, Shadow, SpaceScale, SpaceStep, SpringDecl,
    SpringName, SpringSet, THEME_SCHEMA_VERSION, ThemeDecl, TypeDecl, TypeScale, TypeStep,
    WeightScale, WeightStep,
};
pub use digest::{canonical_json, digest, theme_schema};
pub use error::{Field, Origin, ResolveError, SchemeName};
pub use names::{CssVar, NameError, RampName, ThemeId};
pub use pairs::contrast_pairs;
pub use resolve::{ResolvedColor, ResolvedShadow, ResolvedTheme, resolve};
pub use roles::{
    AccentRole, AccentRoles, BorderRole, BorderRoles, ControlRole, ControlRoles, DiffRole,
    DiffRoles, IconRole, IconRoles, InteractionRole, InteractionRoles, Role, Scheme, ScrollbarRole,
    ScrollbarRoles, SelectionRole, SelectionRoles, StatusRole, StatusRoles, StatusSet, SurfaceRole,
    SurfaceRoles, SyntaxRole, SyntaxRoles, TextRole, TextRoles, Tone, UnknownRole,
};
pub use spring::{SpringEasing, SpringError, spring_css_linear};
pub use validate::{ContrastPair, PairKind, Violation, measure, validate};
