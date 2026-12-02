//! A JSON number that may also be one of JavaScript's non-finite spellings.

use serde::{Deserialize, Serialize};

/// A number as Effect's schema writes it: finite, or `Infinity`, `-Infinity` or `NaN` as a string.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsNumber {
    Finite(serde_json::Number),
    NonFinite(NonFinite),
}

/// The spellings of a non-finite JavaScript number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NonFinite {
    #[serde(rename = "Infinity")]
    Infinity,
    #[serde(rename = "-Infinity")]
    NegativeInfinity,
    #[serde(rename = "NaN")]
    NotANumber,
}

impl JsNumber {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Finite(number) => number.as_f64(),
            Self::NonFinite(_) => None,
        }
    }
}
