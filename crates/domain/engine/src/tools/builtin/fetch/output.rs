//! What the fetch tool returns for a page: text rendered in the asked format
//! and capped, or an image as an attachment.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use base64::Engine;
use serde_json::json;
use url::Url;

use super::Format;
use super::download::Fetched;
use crate::tools::builtin::html::{Flavor, convert};
use crate::tools::contract::{Attachment, ToolContext, ToolOutput};
use crate::tools::error::ToolError;
use crate::tools::truncate::{Keep, OutputLimits, Spill, truncate_output};

pub(super) async fn text_output(
    limits: OutputLimits,
    fetched: Fetched,
    mime: &str,
    format: Format,
    ctx: &ToolContext,
) -> Result<ToolOutput, ToolError> {
    let texty = mime.is_empty()
        || mime.starts_with("text/")
        || mime.contains("json")
        || mime.contains("xml")
        || mime.contains("javascript");
    let text = match String::from_utf8(fetched.body) {
        Ok(text) => text,
        Err(err) if texty => String::from_utf8_lossy(err.as_bytes()).into_owned(),
        Err(_) => {
            return Err(ToolError::invalid(format!(
                "{} returned {mime}, which is not text",
                fetched.final_url
            )));
        },
    };
    let is_html = mime.contains("html") || (mime.is_empty() && text.trim_start().starts_with('<'));
    let rendered = match (format, is_html) {
        (Format::Markdown, true) => convert(&text, Flavor::Markdown),
        (Format::Text, true) => convert(&text, Flavor::Text),
        _ => text,
    };
    let size = rendered.len();
    let capped = truncate_output(
        &*ctx.environment,
        rendered,
        limits,
        Keep::Head,
        Spill {
            dir: &ctx.data_dir,
            name: ctx.call_id.as_str(),
        },
    )
    .await;
    Ok(
        ToolOutput::new(fetched.final_url.clone(), capped.text).with_metadata(json!({
            "url": fetched.final_url,
            "mime": mime,
            "bytes": size,
            "truncated": capped.truncated,
        })),
    )
}

pub(super) fn image_output(url: &Url, mime: &str, fetched: &Fetched) -> ToolOutput {
    let filename = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    let attachment = Attachment {
        mime: mime.to_owned(),
        filename,
        data: base64::engine::general_purpose::STANDARD.encode(&fetched.body),
    };
    let text = format!(
        "Attached {mime} from {} ({} bytes).",
        fetched.final_url,
        fetched.body.len()
    );
    ToolOutput::new(fetched.final_url.clone(), text)
        .with_metadata(json!({
            "url": fetched.final_url,
            "mime": mime,
            "bytes": fetched.body.len(),
        }))
        .with_attachment(attachment)
}
