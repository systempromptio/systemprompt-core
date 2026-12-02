//! The admin console routes: the knowledge figures and a reindex.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::http::StatusCode;
use systemprompt_models::knowledge::exchange::{KnowledgeConsole, KnowledgeReindexQueued};

use super::{KnowledgeHttpError, OpenKnowledge};

pub async fn console(open: OpenKnowledge) -> Result<Json<KnowledgeConsole>, KnowledgeHttpError> {
    Ok(Json(open.backend.console(&open.caller).await?))
}

pub async fn reindex(
    open: OpenKnowledge,
) -> Result<(StatusCode, Json<KnowledgeReindexQueued>), KnowledgeHttpError> {
    let queued = open.backend.reindex(&open.caller).await?;
    Ok((StatusCode::ACCEPTED, Json(queued)))
}
