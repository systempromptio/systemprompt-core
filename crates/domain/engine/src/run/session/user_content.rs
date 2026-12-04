//! Mapping a stored user message to the model's content blocks: text, marked
//! as a steer when it arrived mid-run, a submitted form as one line per value,
//! and attached files as images, inline text or documents.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::llm::Content;
use crate::prompt::notices;
use systemprompt_models::session::{ArtifactId, Cell, FormValue, MessageWithParts, PartBody};

use super::attachments::{decode, parse_data_url};

pub(super) fn user_content(message: &MessageWithParts, steered: bool) -> Vec<Content> {
    let mut content = Vec::new();
    for part in &message.parts {
        match &part.body {
            PartBody::Text { text, synthetic } if !text.trim().is_empty() => {
                let text = if steered && !synthetic {
                    notices::steering(text)
                } else {
                    text.clone()
                };
                content.push(Content::Text { text });
            },
            PartBody::FormSubmission {
                artifact_id,
                version,
                values,
            } => content.push(Content::Text {
                text: form_text(artifact_id, *version, values),
            }),
            PartBody::File { mime, name, url } => {
                if let Some(block) = file_content(mime, name.as_deref(), url) {
                    content.push(block);
                }
            },
            _ => {},
        }
    }
    content
}

fn form_text(artifact_id: &ArtifactId, version: u32, values: &[FormValue]) -> String {
    let id = artifact_id.as_str();
    let mut text = format!("Form {id} (version {version}) submitted:");
    for value in values {
        text.push('\n');
        text.push_str(&value.key);
        text.push_str(": ");
        text.push_str(&cell_text(&value.value));
    }
    text
}

fn cell_text(cell: &Cell) -> String {
    match cell {
        Cell::Text(text) => text.clone(),
        Cell::Number(number) => number.to_string(),
        Cell::Bool(flag) => flag.to_string(),
        Cell::Empty => String::new(),
    }
}

fn file_content(mime: &str, name: Option<&str>, url: &str) -> Option<Content> {
    let (declared, data) = parse_data_url(url)?;
    let mime = if mime.is_empty() {
        declared
    } else {
        mime.to_owned()
    };
    if mime.starts_with("image/") {
        return Some(Content::Image { mime, data });
    }
    if mime.starts_with("text/") {
        let text = String::from_utf8(decode(&data)?).ok()?;
        let label = name.unwrap_or("attachment");
        return Some(Content::Text {
            text: format!("Attached file {label}:\n\n{text}"),
        });
    }
    Some(Content::Document {
        mime,
        data,
        name: name.map(str::to_owned),
    })
}
