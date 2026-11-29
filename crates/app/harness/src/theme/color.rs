//! OKLCH to sRGB, gamut fit, `color-mix` in OKLCH, compositing and contrast.
//!
//! The conversion uses the OKLab matrices and reduces chroma by bisection,
//! lightness and hue kept, until every linear channel lies within 0.0005 of
//! the unit range; channels are then clamped, gamma encoded and rounded to
//! bytes half to even. A mix interpolates lightness, chroma and the shorter
//! hue arc, taking the other operand's hue when one is achromatic. A
//! translucent colour is composited over its ground per gamma-encoded byte.
//! These are the rules the site's palette script used, so the bytes match it.
//! Contrast is the WCAG 2 ratio of relative luminances.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const AA_TEXT: f64 = 4.5;
pub const AA_LARGE: f64 = 3.0;

const GAMUT_LOW: f64 = -0.0005;
const GAMUT_HIGH: f64 = 1.0005;
const FIT_ROUNDS: usize = 40;

/// An OKLCH colour: `[lightness 0..1, chroma >= 0, hue in degrees]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Oklch(pub f64, pub f64, pub f64);

impl Oklch {
    #[must_use]
    pub const fn lightness(self) -> f64 {
        self.0
    }

    #[must_use]
    pub const fn chroma(self) -> f64 {
        self.1
    }

    #[must_use]
    pub const fn hue(self) -> f64 {
        self.2
    }

    #[must_use]
    pub fn linear_srgb(self) -> [f64; 3] {
        let Self(lightness, chroma, hue) = self;
        let a = chroma * hue.to_radians().cos();
        let b = chroma * hue.to_radians().sin();
        let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powf(3.0);
        let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powf(3.0);
        let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548 * b).powf(3.0);
        [
            4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
            -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
            -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s,
        ]
    }

    #[must_use]
    pub fn in_gamut(self) -> bool {
        self.linear_srgb()
            .iter()
            .all(|channel| (GAMUT_LOW..=GAMUT_HIGH).contains(channel))
    }

    #[must_use]
    pub fn fit_gamut(self) -> Self {
        if self.in_gamut() {
            return self;
        }
        let (mut low, mut high) = (0.0, self.1);
        for _ in 0..FIT_ROUNDS {
            let middle = (low + high) / 2.0;
            if Self(self.0, middle, self.2).in_gamut() {
                low = middle;
            } else {
                high = middle;
            }
        }
        Self(self.0, low, self.2)
    }

    #[must_use]
    pub fn to_bytes(self) -> [u8; 3] {
        self.fit_gamut()
            .linear_srgb()
            .map(|channel| to_byte(encode(channel)))
    }

    #[must_use]
    pub fn mix(self, share: f64, other: Self) -> Self {
        let mut hue_a = self.2;
        let mut hue_b = other.2;
        if self.1 == 0.0 {
            hue_a = hue_b;
        }
        if other.1 == 0.0 {
            hue_b = hue_a;
        }
        let delta = (hue_b - hue_a + 180.0).rem_euclid(360.0) - 180.0;
        let rest = 1.0 - share;
        Self(
            self.0 * share + other.0 * rest,
            self.1 * share + other.1 * rest,
            (hue_a + delta * rest).rem_euclid(360.0),
        )
    }
}

fn encode(channel: f64) -> f64 {
    let channel = channel.clamp(0.0, 1.0);
    if channel <= 0.003_130_8 {
        12.92 * channel
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    }
}

fn to_byte(unit: f64) -> u8 {
    round_byte(unit * 255.0)
}

fn round_byte(value: f64) -> u8 {
    let rounded = value.round_ties_even();
    (0..=u8::MAX)
        .find(|byte| f64::from(*byte) >= rounded)
        .unwrap_or(u8::MAX)
}

/// An 8-bit sRGB colour with straight alpha.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub alpha: f64,
}

impl Rgba {
    #[must_use]
    pub const fn opaque([r, g, b]: [u8; 3]) -> Self {
        Self {
            r,
            g,
            b,
            alpha: 1.0,
        }
    }

    #[must_use]
    pub fn from_oklch(color: Oklch, alpha: f64) -> Self {
        Self {
            alpha,
            ..Self::opaque(color.to_bytes())
        }
    }

    #[must_use]
    pub const fn bytes(self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }

    #[must_use]
    pub fn is_opaque(self) -> bool {
        self.alpha >= 1.0
    }

    #[must_use]
    pub fn over(self, ground: Self) -> Self {
        let alpha = self.alpha.clamp(0.0, 1.0);
        let top = self.bytes();
        let bottom = ground.bytes();
        let blend = |index: usize| {
            round_byte(f64::from(top[index]) * alpha + f64::from(bottom[index]) * (1.0 - alpha))
        };
        Self::opaque([blend(0), blend(1), blend(2)])
    }

    #[must_use]
    pub fn relative_luminance(self) -> f64 {
        let [r, g, b] = self.bytes().map(|byte| {
            let value = f64::from(byte) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    #[must_use]
    pub fn hex(self) -> String {
        let [r, g, b] = self.bytes();
        if self.is_opaque() {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            let a = to_byte(self.alpha.clamp(0.0, 1.0));
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }
}

#[must_use]
pub fn contrast_ratio(foreground: Rgba, background: Rgba) -> f64 {
    let backdrop = Rgba {
        alpha: 1.0,
        ..background
    };
    let painted = if foreground.is_opaque() {
        foreground
    } else {
        foreground.over(backdrop)
    };
    let a = painted.relative_luminance();
    let b = backdrop.relative_luminance();
    let (light, dark) = if a >= b { (a, b) } else { (b, a) };
    (light + 0.05) / (dark + 0.05)
}
