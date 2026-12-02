//! The `asset://<id>` references of a Markdown body.
//!
//! The stored text names a file by its id and never by a URL; a reader gets
//! short-lived links beside the text, and the indexer replaces each reference
//! by its alternative text, so no URL ever reaches a chunk or an embedding.
//! [`references`] lists the files a body names, each once, in first-seen
//! order; [`index_text`] is the body as the indexer reads it. An id is made of
//! ASCII letters, digits, `-` and `_`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::KnowledgeAssetId as AssetId;

pub const SCHEME: &str = "asset://";

pub fn reference(asset: &AssetId) -> String {
    format!("{SCHEME}{asset}")
}

pub fn references(markdown: &str) -> Vec<AssetId> {
    let mut found = Vec::new();
    for (at, _) in markdown.match_indices(SCHEME) {
        let id: String = markdown[at + SCHEME.len()..]
            .chars()
            .take_while(|&c| is_id_char(c))
            .collect();
        let Ok(id) = AssetId::try_new(id) else {
            continue;
        };
        if !found.contains(&id) {
            found.push(id);
        }
    }
    found
}

const fn is_id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

pub fn index_text(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut rest = markdown;
    let opener = format!("]({SCHEME}");
    while let Some(at) = rest.find(&opener) {
        let before = &rest[..at];
        let after = &rest[at + 2..];
        let Some(close) = after.find(')') else {
            break;
        };
        let Some(open) = before.rfind('[') else {
            out.push_str(before);
            rest = after;
            continue;
        };
        let start = if before[..open].ends_with('!') {
            open - 1
        } else {
            open
        };
        out.push_str(&before[..start]);
        out.push_str(&before[open + 1..]);
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    without_bare(&out)
}

fn without_bare(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(SCHEME) {
        out.push_str(&rest[..at]);
        let tail = &rest[at + SCHEME.len()..];
        let digits = tail.chars().take_while(|&c| is_id_char(c)).count();
        rest = &tail[digits..];
    }
    out.push_str(rest);
    out
}
