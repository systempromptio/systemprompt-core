//! The blocks of a live text document written as Markdown.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Deserialize;

use super::MarkdownRefusal;
use super::inline::render;
use crate::collab::rich::{LiveBlock, LiveBlockKind, LiveDocument, LiveOpaque, LiveTable};

#[derive(Deserialize)]
struct OpaqueKind {
    #[serde(rename = "type")]
    kind: String,
    blob: Option<String>,
    alt: Option<String>,
    caption: Option<String>,
    tone: Option<String>,
    label: Option<String>,
    source: Option<String>,
}

pub fn write(document: &LiveDocument) -> Result<String, MarkdownRefusal> {
    let mut body = String::new();
    let mut previous_list = false;
    for block in &document.blocks {
        let is_list = matches!(block.kind, LiveBlockKind::ListItem { .. });
        if !body.is_empty() {
            body.push_str(if is_list && previous_list {
                "\n"
            } else {
                "\n\n"
            });
        }
        previous_list = is_list;
        write_block(&mut body, block)?;
    }
    if !body.is_empty() {
        body.push('\n');
    }
    Ok(body)
}

fn write_block(out: &mut String, block: &LiveBlock) -> Result<(), MarkdownRefusal> {
    match &block.kind {
        LiveBlockKind::Paragraph => out.push_str(&render(&block.runs)),
        LiveBlockKind::Heading { level } => {
            out.push_str(&"#".repeat(usize::from(*level)));
            out.push(' ');
            out.push_str(&render(&block.runs));
        },
        LiveBlockKind::ListItem {
            level,
            ordered,
            checked,
        } => {
            out.push_str(&"  ".repeat(usize::from(*level)));
            out.push_str(if *ordered { "1. " } else { "- " });
            match checked {
                Some(true) => out.push_str("[x] "),
                Some(false) => out.push_str("[ ] "),
                None => {},
            }
            out.push_str(&render(&block.runs));
        },
        LiveBlockKind::Quote => {
            out.push_str("> ");
            out.push_str(&render(&block.runs).replace('\n', "\n> "));
        },
        LiveBlockKind::Code { language } => {
            out.push_str("```");
            out.push_str(language.as_deref().unwrap_or(""));
            out.push('\n');
            out.push_str(&block.text());
            out.push_str("\n```");
        },
        LiveBlockKind::Divider | LiveBlockKind::PageBreak => out.push_str("---"),
        LiveBlockKind::Table => {
            if let Some(table) = &block.table {
                write_table(out, table);
            }
        },
        LiveBlockKind::Opaque(opaque) => write_opaque(out, block, opaque)?,
    }
    Ok(())
}

fn write_opaque(
    out: &mut String,
    block: &LiveBlock,
    opaque: &LiveOpaque,
) -> Result<(), MarkdownRefusal> {
    let refuse = |what| MarkdownRefusal::Unsupported {
        block: block.id.clone(),
        what,
    };
    let Ok(kind) = serde_json::from_str::<OpaqueKind>(&opaque.kind_json) else {
        return Err(refuse("a block kind it cannot read"));
    };
    match kind.kind.as_str() {
        "image" => {
            let alt = kind.alt.unwrap_or_default();
            let blob = kind.blob.unwrap_or_default();
            match kind.caption {
                Some(caption) => {
                    let title = caption.replace('"', "\\\"");
                    out.push_str(&format!("![{alt}]({blob} \"{title}\")"));
                },
                None => out.push_str(&format!("![{alt}]({blob})")),
            }
        },
        "callout" => {
            let alert = kind
                .tone
                .as_deref()
                .and_then(alert)
                .ok_or_else(|| refuse("a callout tone"))?;
            out.push_str(&format!("> [!{alert}]\n> "));
            out.push_str(&render(&block.runs).replace('\n', "\n> "));
        },
        "footnote" => {
            out.push_str(&format!("[^{}]: ", kind.label.unwrap_or_default()));
            out.push_str(&render(&block.runs));
        },
        "raw" => out.push_str(&kind.source.unwrap_or_default()),
        "section_break" | "toc" => out.push_str("---"),
        _ => return Err(refuse("a block kind Markdown cannot hold")),
    }
    Ok(())
}

fn alert(tone: &str) -> Option<&'static str> {
    match tone {
        "note" => Some("NOTE"),
        "success" => Some("TIP"),
        "info" => Some("IMPORTANT"),
        "warning" => Some("WARNING"),
        "danger" => Some("CAUTION"),
        _ => None,
    }
}

fn write_table(out: &mut String, table: &LiveTable) {
    let width = table
        .rows
        .iter()
        .map(|row| row.cells.len())
        .max()
        .unwrap_or(0);
    for (index, row) in table.rows.iter().enumerate() {
        out.push('|');
        for column in 0..width {
            let cell = row
                .cells
                .get(column)
                .map(|cell| {
                    cell.blocks
                        .iter()
                        .map(|block| render(&block.runs))
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            out.push_str(&format!(" {} |", cell.replace('|', "\\|")));
        }
        if index == 0 {
            out.push_str("\n|");
            out.push_str(&" --- |".repeat(width));
        }
        if index + 1 < table.rows.len() {
            out.push('\n');
        }
    }
}
