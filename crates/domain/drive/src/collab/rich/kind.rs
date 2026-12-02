//! A block's `kind` JSON read into a [`LiveBlockKind`] and written back in
//! the spelling core's `BlockKind` serialises.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use super::model::{LiveBlockKind, LiveOpaque, OpaqueLabel};
use crate::collab::LiveModelError;

pub(super) const TABLE_KIND: &str = "{\"type\":\"table\"}";

#[derive(Deserialize)]
struct KindRead {
    #[serde(rename = "type")]
    kind: String,
    level: Option<u8>,
    ordered: Option<bool>,
    checked: Option<bool>,
    language: Option<String>,
    alt: Option<String>,
    blob: Option<String>,
    rows: Option<Vec<IgnoredAny>>,
}

#[derive(Serialize)]
struct KindWrite<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ordered: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    checked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<&'a str>,
}

pub(super) fn read_kind(json: &str) -> LiveBlockKind {
    let Ok(read) = serde_json::from_str::<KindRead>(json) else {
        return opaque(json, OpaqueLabel::Other);
    };
    match read.kind.as_str() {
        "paragraph" => LiveBlockKind::Paragraph,
        "heading" => LiveBlockKind::Heading {
            level: read.level.unwrap_or(1),
        },
        "list_item" => LiveBlockKind::ListItem {
            level: read.level.unwrap_or(1),
            ordered: read.ordered.unwrap_or(false),
            checked: read.checked,
        },
        "quote" => LiveBlockKind::Quote,
        "code" => LiveBlockKind::Code {
            language: read.language,
        },
        "divider" => LiveBlockKind::Divider,
        "page_break" => LiveBlockKind::PageBreak,
        "table" => opaque(
            json,
            OpaqueLabel::Table {
                rows: read.rows.map_or(0, |rows| rows.len()),
            },
        ),
        "image" => opaque(
            json,
            OpaqueLabel::Image {
                alt: read.alt.filter(|alt| !alt.is_empty()),
                blob: read.blob,
            },
        ),
        _ => opaque(json, OpaqueLabel::Other),
    }
}

fn opaque(json: &str, label: OpaqueLabel) -> LiveBlockKind {
    LiveBlockKind::Opaque(LiveOpaque {
        kind_json: json.to_owned(),
        label,
    })
}

pub(super) fn kind_json(kind: &LiveBlockKind) -> Result<String, LiveModelError> {
    let write = |name, level, ordered, checked, language| KindWrite {
        kind: name,
        level,
        ordered,
        checked,
        language,
    };
    let value = match kind {
        LiveBlockKind::Paragraph => write("paragraph", None, None, None, None),
        LiveBlockKind::Heading { level } => write("heading", Some(*level), None, None, None),
        LiveBlockKind::ListItem {
            level,
            ordered,
            checked,
        } => write("list_item", Some(*level), Some(*ordered), *checked, None),
        LiveBlockKind::Quote => write("quote", None, None, None, None),
        LiveBlockKind::Code { language } => write("code", None, None, None, language.as_deref()),
        LiveBlockKind::Divider => write("divider", None, None, None, None),
        LiveBlockKind::PageBreak => write("page_break", None, None, None, None),
        LiveBlockKind::Table => return Ok(TABLE_KIND.to_owned()),
        LiveBlockKind::Opaque(opaque) => return Ok(opaque.kind_json.clone()),
    };
    Ok(serde_json::to_string(&value)?)
}
