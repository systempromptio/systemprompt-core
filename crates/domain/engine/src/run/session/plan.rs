//! Carrying out an accepted plan: the plan is written beside the engine's
//! state, the session goes back to the agent it had before it planned, and the
//! same run continues as that agent.
//!
//! The run takes its agent from the latest user message, so the hand-over is a
//! system message steered into the running turn, the way a finished background
//! job is. The agent is the one the planning prompt named to resume, else the
//! last other agent the session ran, else the configuration's default; one the
//! configuration no longer offers is passed over.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;
use std::sync::Arc;

use super::attachments::slash;
use super::{Admission, admit, meta};
use crate::config::Loaded;
use crate::prompt::{agents, notices};
use crate::run::error::EngineError;
use crate::run::inner::Inner;
use crate::store::SessionId;
use systemprompt_models::session::run::{Delivery, PlanProposal};
use systemprompt_models::session::{MessagePage, MessageWithParts, PartBody, Session};

pub(crate) fn file(inner: &Inner, session: &SessionId) -> PathBuf {
    inner
        .paths
        .state
        .join("plans")
        .join(format!("{session}.md"))
}

pub(crate) async fn accept(
    inner: &Arc<Inner>,
    session_id: &SessionId,
    config: &Loaded,
    proposal: &PlanProposal,
) -> Result<(), EngineError> {
    let session = inner.session(session_id).await?;
    let key = session_id.clone();
    let history = inner
        .db
        .run(move |store| store.messages(&key, &MessagePage::all()))
        .await?;
    let agent = resumed(&session, &history, config).ok_or_else(|| EngineError::UnknownAgent {
        name: agents::DEFAULT_AGENT.to_owned(),
    })?;
    let model = history
        .iter()
        .rev()
        .find_map(|message| message.message.as_user())
        .map(|user| user.model.clone())
        .or_else(|| session.model.clone())
        .ok_or(EngineError::EmptyPrompt)?;
    let kept = keep(inner, session_id, proposal).await;
    let notice = notices::plan_accepted(&proposal.title, kept.as_deref());
    let key = session_id.clone();
    let name = agent.clone();
    inner
        .db
        .run(move |store| {
            store.update_session(&key, |session| {
                session.agent = Some(name);
                meta::set_resume_agent(session, None);
            })
        })
        .await?;
    let admission = Admission {
        agent,
        model,
        parts: vec![PartBody::Text {
            text: notice.clone(),
            synthetic: true,
        }],
        text: notice,
        system: true,
        delivery: Delivery::Steer,
        directory: session.directory,
    };
    admit::admit(inner, session_id, admission).await?;
    Ok(())
}

fn resumed(session: &Session, history: &[MessageWithParts], config: &Loaded) -> Option<String> {
    let before = history
        .iter()
        .rev()
        .filter_map(|message| message.message.as_user())
        .map(|user| user.agent.as_str());
    meta::resume_agent(session)
        .into_iter()
        .chain(before)
        .chain(config.default_agent().map(|agent| agent.name.as_str()))
        .chain([agents::DEFAULT_AGENT])
        .find(|name| {
            *name != agents::PLAN.name && config.agent(name).is_some_and(|agent| !agent.hidden)
        })
        .map(str::to_owned)
}

async fn keep(inner: &Inner, session: &SessionId, proposal: &PlanProposal) -> Option<String> {
    let path = file(inner, session);
    let text = format!("# {}\n\n{}\n", proposal.title, proposal.markdown.trim());
    let written = async {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(&path, text).await
    };
    match written.await {
        Ok(()) => Some(slash(&path)),
        Err(error) => {
            tracing::warn!(session = %session, %error, "the accepted plan was not written to its file");
            None
        },
    }
}
