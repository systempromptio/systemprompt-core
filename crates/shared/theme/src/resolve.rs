//! Resolves a theme declaration: references followed, colours converted.
//!
//! A role reference is followed through the same scheme; a reference that
//! reaches a role already on the path is a cycle and is reported with the
//! whole path. Ramp names are open, so a missing ramp or step is reported
//! where it is named. A mix operand must be opaque: `color-mix` of a
//! translucent colour is not part of the declaration. Every number is range
//! checked before it is used.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use super::color::{Oklch, Rgba};
use super::decl::{
    ColorValue, Corners, CssTarget, ElevationScale, GlyphsDecl, Literal, MetricsDecl, MotionDecl,
    RadiusScale, Ramp, SpaceScale, THEME_SCHEMA_VERSION, ThemeDecl, TypeDecl,
};
use super::digest::digest;
use super::error::{Field, Origin, ResolveError, SchemeName};
use super::names::{CssVar, RampName, ThemeId};
use super::roles::{Role, Scheme};

/// A role's colour: OKLCH as declared or mixed, and its sRGB bytes after gamut
/// fit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedColor {
    pub oklch: Oklch,
    pub srgb: Rgba,
}

/// A shadow with its colour converted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedShadow {
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub spread: f64,
    pub color: Rgba,
    pub inset: bool,
}

/// A theme with every reference followed and every colour in sRGB.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedTheme {
    pub id: ThemeId,
    pub name: String,
    pub digest: String,
    pub light: Scheme<ResolvedColor>,
    pub dark: Scheme<ResolvedColor>,
    pub ty: TypeDecl,
    pub space: SpaceScale<f64>,
    pub radius: RadiusScale<Corners>,
    pub elevation: ElevationScale<Vec<ResolvedShadow>>,
    pub motion: MotionDecl,
    pub glyphs: GlyphsDecl,
    pub metrics: MetricsDecl,
    pub css: BTreeMap<CssVar, CssTarget>,
}

impl ResolvedTheme {
    #[must_use]
    pub const fn scheme(&self, name: SchemeName) -> &Scheme<ResolvedColor> {
        match name {
            SchemeName::Light => &self.light,
            SchemeName::Dark => &self.dark,
        }
    }
}

pub fn resolve(decl: &ThemeDecl) -> Result<ResolvedTheme, ResolveError> {
    if decl.schema != THEME_SCHEMA_VERSION {
        return Err(ResolveError::UnsupportedSchema {
            found: decl.schema,
            supported: THEME_SCHEMA_VERSION,
        });
    }
    let light = resolve_scheme(SchemeName::Light, &decl.schemes.light, &decl.ramps)?;
    let dark = resolve_scheme(SchemeName::Dark, &decl.schemes.dark, &decl.ramps)?;
    for (name, target) in &decl.css {
        if let CssTarget::Ramp(target) = target {
            ramp_step(
                &decl.ramps,
                &Origin::Css(name.clone()),
                &target.ramp,
                target.step,
            )?;
        }
    }
    let springs = &decl.motion.springs;
    springs.try_map(|name, spring| {
        let at = Origin::Spring(name);
        check(&at, Field::Duration, spring.duration, |d| {
            d > 0.0 && d < 1e4
        })?;
        check(&at, Field::Bounce, spring.bounce, |b| b > -1.0 && b < 1.0)
    })?;
    let elevation = decl.elevation.try_map(|level, shadows| {
        shadows
            .iter()
            .map(|shadow| {
                let paint = literal(&Origin::Elevation(level), shadow.color)?;
                Ok(ResolvedShadow {
                    x: shadow.x,
                    y: shadow.y,
                    blur: shadow.blur,
                    spread: shadow.spread,
                    color: paint.finish().srgb,
                    inset: shadow.inset,
                })
            })
            .collect::<Result<Vec<_>, ResolveError>>()
    })?;
    Ok(ResolvedTheme {
        id: decl.id.clone(),
        name: decl.name.clone(),
        digest: digest(decl),
        light,
        dark,
        ty: decl.ty.clone(),
        space: decl.space.clone(),
        radius: decl.radius.clone(),
        elevation,
        motion: decl.motion.clone(),
        glyphs: decl.glyphs.clone(),
        metrics: decl.metrics.clone(),
        css: decl.css.clone(),
    })
}

#[derive(Debug, Clone, Copy)]
struct Paint {
    oklch: Oklch,
    alpha: f64,
}

impl Paint {
    fn finish(self) -> ResolvedColor {
        ResolvedColor {
            oklch: self.oklch,
            srgb: Rgba::from_oklch(self.oklch, self.alpha),
        }
    }
}

fn check(
    at: &Origin,
    field: Field,
    value: f64,
    ok: impl Fn(f64) -> bool,
) -> Result<(), ResolveError> {
    if value.is_finite() && ok(value) {
        Ok(())
    } else {
        Err(ResolveError::OutOfRange {
            at: at.clone(),
            field,
            value,
        })
    }
}

fn alpha(at: &Origin, value: Option<f64>) -> Result<f64, ResolveError> {
    let value = value.unwrap_or(1.0);
    check(at, Field::Alpha, value, |a| (0.0..=1.0).contains(&a))?;
    Ok(value)
}

fn color(at: &Origin, oklch: Oklch) -> Result<Oklch, ResolveError> {
    check(at, Field::Lightness, oklch.0, |l| (0.0..=1.0).contains(&l))?;
    check(at, Field::Chroma, oklch.1, |c| c >= 0.0)?;
    check(at, Field::Hue, oklch.2, |_| true)?;
    Ok(oklch)
}

fn literal(at: &Origin, value: Literal) -> Result<Paint, ResolveError> {
    Ok(Paint {
        oklch: color(at, value.oklch)?,
        alpha: alpha(at, value.alpha)?,
    })
}

fn ramp_step(
    ramps: &BTreeMap<RampName, Ramp>,
    at: &Origin,
    name: &RampName,
    step: u16,
) -> Result<Oklch, ResolveError> {
    let ramp = ramps.get(name).ok_or_else(|| ResolveError::UnknownRamp {
        at: at.clone(),
        ramp: name.clone(),
    })?;
    let entry = ramp
        .steps
        .get(&step)
        .ok_or_else(|| ResolveError::UnknownStep {
            at: at.clone(),
            ramp: name.clone(),
            step,
        })?;
    color(
        at,
        Oklch(
            entry.l,
            entry.c.unwrap_or(ramp.chroma),
            entry.h.unwrap_or(ramp.hue),
        ),
    )
}

struct Resolver<'a> {
    scheme: SchemeName,
    roles: &'a Scheme<ColorValue>,
    ramps: &'a BTreeMap<RampName, Ramp>,
    done: BTreeMap<Role, Paint>,
    path: Vec<Role>,
}

fn resolve_scheme(
    scheme: SchemeName,
    roles: &Scheme<ColorValue>,
    ramps: &BTreeMap<RampName, Ramp>,
) -> Result<Scheme<ResolvedColor>, ResolveError> {
    let mut resolver = Resolver {
        scheme,
        roles,
        ramps,
        done: BTreeMap::new(),
        path: Vec::new(),
    };
    roles.try_map(|role, _| resolver.role(role).map(Paint::finish))
}

impl Resolver<'_> {
    fn role(&mut self, role: Role) -> Result<Paint, ResolveError> {
        if let Some(paint) = self.done.get(&role) {
            return Ok(*paint);
        }
        if let Some(start) = self.path.iter().position(|seen| *seen == role) {
            let mut path = self.path[start..].to_vec();
            path.push(role);
            return Err(ResolveError::Cycle {
                scheme: self.scheme,
                path,
            });
        }
        self.path.push(role);
        let paint = self.value(role, self.roles.get(role));
        self.path.pop();
        let paint = paint?;
        self.done.insert(role, paint);
        Ok(paint)
    }

    fn value(&mut self, role: Role, value: &ColorValue) -> Result<Paint, ResolveError> {
        let at = Origin::Role(self.scheme, role);
        match value {
            ColorValue::Literal(value) => literal(&at, *value),
            ColorValue::Ramp(value) => Ok(Paint {
                oklch: ramp_step(self.ramps, &at, &value.ramp, value.step)?,
                alpha: alpha(&at, value.alpha)?,
            }),
            ColorValue::Role(value) => {
                let target = self.role(value.role)?;
                let alpha = match value.alpha {
                    Some(_) => alpha(&at, value.alpha)?,
                    None => target.alpha,
                };
                Ok(Paint {
                    oklch: target.oklch,
                    alpha,
                })
            },
            ColorValue::Mix(value) => {
                let [first, second] = value.operands.as_ref();
                let first = self.value(role, first)?;
                let second = self.value(role, second)?;
                if first.alpha < 1.0 || second.alpha < 1.0 {
                    return Err(ResolveError::TranslucentMix { at });
                }
                check(&at, Field::Ratio, value.ratio, |r| (0.0..=1.0).contains(&r))?;
                Ok(Paint {
                    oklch: first.oklch.mix(value.ratio, second.oklch),
                    alpha: alpha(&at, value.alpha)?,
                })
            },
        }
    }
}
