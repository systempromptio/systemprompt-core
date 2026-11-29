//! The theme declaration as read from `themes/<brand>/theme.json`.
//!
//! Colours are authored in OKLCH. A role value is a literal, a step of a
//! ramp, another role, or a mix of two values; each may carry an alpha. A mix
//! `{"mix": [a, b], "ratio": r}` is `color-mix(in oklch, a r, b)`: `r` is
//! the share of the first operand. Every other group is a closed set of named
//! values, so a file that omits a key, adds an unknown one, or names a role
//! that does not exist is refused when it is read.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::color::Oklch;
use super::names::{CssVar, RampName, ThemeId, closed_set};
use super::roles::{Role, Scheme};

pub const THEME_SCHEMA_VERSION: u32 = 1;

/// One brand's theme: ramps, two schemes of roles, and every non-colour token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThemeDecl {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema_url: Option<String>,
    pub schema: u32,
    pub id: ThemeId,
    pub name: String,
    pub ramps: BTreeMap<RampName, Ramp>,
    pub schemes: Schemes,
    #[serde(rename = "type")]
    pub ty: TypeDecl,
    pub space: SpaceScale<f64>,
    pub radius: RadiusScale<Corners>,
    pub elevation: ElevationScale<Vec<Shadow>>,
    pub motion: MotionDecl,
    pub glyphs: GlyphsDecl,
    pub metrics: MetricsDecl,
    pub css: BTreeMap<CssVar, CssTarget>,
}

/// The light and dark role sets of a theme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Schemes {
    pub light: Scheme<ColorValue>,
    pub dark: Scheme<ColorValue>,
}

/// A hue and chroma shared by a ramp's steps, each step a lightness that may
/// override the chroma or hue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ramp {
    pub hue: f64,
    pub chroma: f64,
    pub steps: BTreeMap<u16, RampStep>,
}

/// One step of a ramp.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RampStep {
    pub l: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
}

/// The value of one colour role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ColorValue {
    Literal(Literal),
    Ramp(RampRef),
    Role(RoleRef),
    Mix(Mix),
}

/// An OKLCH colour written out, with an optional alpha.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Literal {
    pub oklch: Oklch,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<f64>,
}

/// A step of a named ramp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RampRef {
    pub ramp: RampName,
    pub step: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<f64>,
}

/// Another role of the same scheme; an alpha here replaces the role's own.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleRef {
    pub role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<f64>,
}

/// `color-mix(in oklch, mix[0] ratio, mix[1])` with an optional alpha.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mix {
    #[serde(rename = "mix")]
    pub operands: Box<[ColorValue; 2]>,
    pub ratio: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<f64>,
}

closed_set!(FontFamilies, FontRole { ui => Ui, mono => Mono, display => Display });
closed_set!(TypeScale, TypeStep {
    caption => Caption, small => Small, body => Body, body_large => BodyLarge,
    title => Title, heading => Heading, display => Display, mono => Mono,
});
closed_set!(WeightScale, WeightStep {
    normal => Normal, medium => Medium, semibold => Semibold, bold => Bold,
});
closed_set!(LeadingScale, LeadingStep {
    tight => Tight, snug => Snug, normal => Normal, relaxed => Relaxed,
});

/// Font stacks, sizes in px, weights and line heights.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypeDecl {
    pub families: FontFamilies<Vec<String>>,
    pub sizes: TypeScale<f64>,
    pub weights: WeightScale<u16>,
    pub leading: LeadingScale<f64>,
}

closed_set!(SpaceScale, SpaceStep {
    none => None, xxs => Xxs, xs => Xs, sm => Sm, md => Md, lg => Lg,
    xl => Xl, xxl => Xxl, xxxl => Xxxl,
});
closed_set!(RadiusScale, RadiusStep {
    none => None, xs => Xs, sm => Sm, md => Md, lg => Lg, xl => Xl, full => Full,
});

/// Corner radii in px, `[top-left, top-right, bottom-right, bottom-left]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Corners(pub [f64; 4]);

closed_set!(ElevationScale, ElevationLevel { xs => Xs, sm => Sm, md => Md, lg => Lg, xl => Xl });

/// One shadow of an elevation level, offsets and radii in px.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shadow {
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub spread: f64,
    pub color: Literal,
    #[serde(default)]
    pub inset: bool,
}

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

/// The named springs and loops every transition draws from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MotionDecl {
    pub springs: SpringSet<SpringDecl>,
    pub loops: LoopSet<LoopDecl>,
}

closed_set!(GlyphScale, GlyphStep { sm => Sm, md => Md, lg => Lg });

/// The icon set by name, its sizes in px and stroke width.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GlyphsDecl {
    pub set: String,
    pub sizes: GlyphScale<f64>,
    pub stroke: f64,
}

closed_set!(ControlScale, ControlSize { sm => Sm, md => Md, lg => Lg });

/// Control heights by size, row heights and the minimum hit target, in px.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricsDecl {
    pub control: ControlScale<f64>,
    pub row: f64,
    pub row_tall: f64,
    pub min_hit_target: f64,
}

/// What a `--sp-*` custom property stands for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CssTarget {
    Role(Role),
    Ramp(RampTarget),
    Space(SpaceStep),
    Radius(RadiusStep),
    Shadow(ElevationLevel),
    Spring(SpringName),
    Loop(LoopName),
    Font(FontRole),
    Size(TypeStep),
    Weight(WeightStep),
    Leading(LeadingStep),
    Glyph(GlyphStep),
    Control(ControlSize),
}

/// A ramp step named by a CSS alias.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RampTarget {
    pub ramp: RampName,
    pub step: u16,
}
