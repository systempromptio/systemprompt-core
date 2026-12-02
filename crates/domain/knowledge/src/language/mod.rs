//! Language codes and the text-search configuration each one indexes with.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub use systemprompt_models::knowledge::is_language_code;

#[must_use]
pub fn fts_config(code: &str) -> &'static str {
    let base = code.split(['_', '-']).next().unwrap_or_default();
    match base.to_ascii_lowercase().as_str() {
        "es" => "spanish",
        "en" => "english",
        "nl" => "dutch",
        "fr" => "french",
        "de" => "german",
        "pt" => "portuguese",
        "it" => "italian",
        _ => "simple",
    }
}
