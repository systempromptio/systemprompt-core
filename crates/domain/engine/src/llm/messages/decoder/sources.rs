//! The web sources a Messages stream names: search results and citations.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::Value;

use crate::llm::event::WebSource;

// JSON: the `content` of a Messages `web_search_tool_result` block: a list of
// results on success, an error object otherwise.
pub(super) fn web_sources(content: Option<&Value>) -> Vec<WebSource> {
    let Some(Value::Array(results)) = content else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|result| {
            let url = result
                .get("url")
                .and_then(Value::as_str)
                .filter(|url| !url.is_empty())?;
            let title = result
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Some(WebSource {
                title: title.to_owned(),
                url: url.to_owned(),
                cited: false,
            })
        })
        .collect()
}

// JSON: the `citation` of a Messages `citations_delta`; only a web search
// result's location names a page.
pub(super) fn cited_source(citation: Option<&Value>) -> Option<WebSource> {
    let citation = citation?;
    let url = citation
        .get("url")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())?;
    let title = citation
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some(WebSource {
        title: title.to_owned(),
        url: url.to_owned(),
        cited: true,
    })
}
