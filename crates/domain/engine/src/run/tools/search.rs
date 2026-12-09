//! The `web_search` tool: one model call with the provider's own web search
//! switched on, returned as what the pages say and a numbered list of them.
//!
//! The call is a model call like any other the engine makes: the Governor
//! authorises it, the instance's gateway carries and records it, and its
//! usage is counted. The search itself is asked about here, by query, before
//! anything is sent, so a rule or a person can hold or refuse it. The tool is
//! offered only when the step's model speaks the Messages protocol
//! (`super::registry`), whose provider runs the search.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use systemprompt_identifiers::ModelId;
use systemprompt_models::session::permission::PermissionRequest;
use systemprompt_models::session::run::ModelSpec;

use crate::llm::{Message, Request, WebSource};
use crate::prompt::tool_names::{ALL, WEB_SEARCH};
use crate::run::governor::{ModelCall, Purpose};
use crate::run::inner::Inner;
use crate::run::session::model_call;
use crate::tools::{Tool, ToolContext, ToolError, ToolOutput};

const DEFAULT_RESULTS: u32 = 5;
const MOST_RESULTS: u32 = 10;
const MOST_SEARCHES: u32 = 3;
const ANSWER_MAX_OUTPUT: u32 = 2048;
const QUERY_MAX_CHARS: usize = 400;

const DESCRIPTION: &str = "Search the web and return what the result pages say, followed by a numbered list of \
     those pages (title and URL). Use it for anything recent, or anything you would otherwise answer from memory \
     and cannot check. One focused query per call; search again with other words rather than widening one query. \
     The answer is a summary: open a source with `fetch` before you quote it or rely on a detail. `max_results` \
     is how many sources to list (5 by default, at most 10).";

const SEARCH_PROMPT: &str = "You are the web search step inside another agent's work. Search the web for the \
     query you are given and report what the result pages say: the facts, figures and dates that answer it, each \
     attributed by name to the page it came from. Report only what the pages say. Where they disagree, say so. \
     Where they do not answer the query, say that. No preamble, no advice.";

pub(crate) struct WebSearchTool {
    inner: Arc<Inner>,
    model: ModelSpec,
}

impl WebSearchTool {
    pub(crate) const fn new(inner: Arc<Inner>, model: ModelSpec) -> Self {
        Self { inner, model }
    }
}

#[derive(Debug, Deserialize)]
struct Input {
    query: String,
    max_results: Option<u32>,
}

#[async_trait]
impl Tool for WebSearchTool {
    fn name(&self) -> &str {
        WEB_SEARCH
    }

    fn description(&self) -> String {
        DESCRIPTION.to_owned()
    }

    // JSON: the tool's input schema is JSON Schema, sent to the model as it is.
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": {"type": "string", "description": "What to search the web for."},
                "max_results": {"type": "integer", "minimum": 1, "maximum": MOST_RESULTS, "description": "How many sources to list. Defaults to 5."}
            },
            "required": ["query"]
        })
    }

    // JSON: the object the model wrote, read into this tool's input.
    async fn run(&self, input: Value, ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        let input: Input =
            serde_json::from_value(input).map_err(|error| ToolError::malformed("", error))?;
        let query = input.query.trim().to_owned();
        if query.is_empty() {
            return Err(ToolError::invalid("the query is empty"));
        }
        if query.chars().count() > QUERY_MAX_CHARS {
            return Err(ToolError::invalid(format!(
                "the query is longer than {QUERY_MAX_CHARS} characters"
            )));
        }
        let most = input
            .max_results
            .unwrap_or(DEFAULT_RESULTS)
            .clamp(1, MOST_RESULTS);
        ctx.ask(PermissionRequest {
            permission: WEB_SEARCH.to_owned(),
            patterns: vec![query.clone()],
            always: vec![ALL.to_owned()],
            title: format!("Search the web for {query}"),
            metadata: json!({ "query": query }),
        })
        .await?;
        let mut request = Request::new(self.model.clone());
        request.system = vec![SEARCH_PROMPT.to_owned()];
        request.messages = vec![Message::user_text(query.clone())];
        request.params.max_output = Some(ANSWER_MAX_OUTPUT);
        request.web_search = Some(MOST_SEARCHES);
        let call = ModelCall {
            session_id: ctx.session_id.clone(),
            model_id: ModelId::new(self.model.id.clone()),
            purpose: Purpose::Search,
            directory: ctx.cwd.clone(),
        };
        let found = match model_call::collect_text(&self.inner, &call, &request, &ctx.cancel).await
        {
            Ok(found) => found,
            Err(_cancelled) if ctx.cancel.is_cancelled() => return Err(ToolError::Aborted),
            Err(error) => {
                return Err(ToolError::failed(format!(
                    "the search did not complete: {}",
                    error.describe()
                )));
            },
        };
        let sources = distinct(found.sources, most);
        let answer = found.text.trim();
        let cited = sources.iter().filter(|source| source.cited).count();
        if answer.is_empty() && sources.is_empty() {
            return Err(ToolError::failed(
                "the search returned no answer and no sources",
            ));
        }
        let metadata = json!({ "query": query, "model": self.model.id, "sources": sources });
        Ok(ToolOutput::new(query, render(answer, &sources, cited)).with_metadata(metadata))
    }
}

// Why: the pages the answer cites come first, in the order it cites them;
// the other results fill what is left of the list.
fn distinct(found: Vec<WebSource>, most: u32) -> Vec<WebSource> {
    let (cited, listed): (Vec<WebSource>, Vec<WebSource>) =
        found.into_iter().partition(|source| source.cited);
    let mut kept: Vec<WebSource> = Vec::new();
    for source in cited.into_iter().chain(listed) {
        if kept.iter().all(|seen| seen.url != source.url) {
            kept.push(source);
        }
    }
    kept.truncate(usize::try_from(most).unwrap_or(usize::MAX));
    kept
}

fn render(answer: &str, sources: &[WebSource], cited: usize) -> String {
    if sources.is_empty() {
        return format!("{answer}\n\nThe search listed no sources: treat this as unverified.");
    }
    let listed: Vec<String> = sources
        .iter()
        .enumerate()
        .map(|(at, source)| {
            if source.title.is_empty() {
                format!("{}. {}", at + 1, source.url)
            } else {
                format!("{}. {} ({})", at + 1, source.title, source.url)
            }
        })
        .collect();
    let list = listed.join("\n");
    let heading = if cited == 0 {
        "Sources (results of the search; the answer cited none of them by address):".to_owned()
    } else if cited >= sources.len() {
        "Sources (each cited by the answer):".to_owned()
    } else {
        format!("Sources (the first {cited} cited by the answer, the rest other results):")
    };
    if answer.is_empty() {
        format!("{heading}\n{list}")
    } else {
        format!("{answer}\n\n{heading}\n{list}")
    }
}
